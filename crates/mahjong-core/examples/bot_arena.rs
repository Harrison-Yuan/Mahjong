//! Bot 实力竞技场：同种子配对赛（英雄座 0/2 互换）测「一个座位换策略」的净分差。
//!
//! 运行：`cargo run --release -p mahjong-core --example bot_arena -- 20000 expert speed`
//! 含义：其余三家为基线（第二参数），英雄座位用挑战者（第一参数）。
//! 输出 > 0 说明挑战者策略在真实对抗环境中更强。
//!
//! 口径：`speed` = 纯速度启发式；`expert` = 全牌池进张 + 防守 + 首巡报听 + 提速碰。

use std::time::Instant;

use mahjong_core::bot::{Bot, ExpertBot, ShantenBot};
use mahjong_core::rules::default_ruleset;
use mahjong_core::state::{apply_trusted, start_hand, Phase, Seat};

fn mk(name: &str) -> Box<dyn Bot> {
    let d = ExpertBot::default();
    match name {
        "expert" => Box::new(d),
        // 从不放过点胡的对照版本（用于归因过牌决策）
        "expert_nopass" => Box::new(ExpertBot {
            pass_margin: f64::MAX,
            ..d
        }),
        // 更保守 / 更激进的过牌边际
        "expert_m3" => Box::new(ExpertBot { pass_margin: 3.0, ..d }),
        "expert_m5" => Box::new(ExpertBot { pass_margin: 5.0, ..d }),
        "expert_m8" => Box::new(ExpertBot { pass_margin: 8.0, ..d }),
        // 座位差异标定：0 = 三家同权重，2 = 下家 1.30 / 上家 0.80
        "expert_noseat" => Box::new(ExpertBot { seat_scale: 0.0, ..d }),
        "expert_seat15" => Box::new(ExpertBot { seat_scale: 1.5, ..d }),
        "expert_seat20" => Box::new(ExpertBot { seat_scale: 2.0, ..d }),
        // 现物折扣标定：0 = 旧口径（现物＝绝对安全），0.4 = 实测口径
        "expert_gen0" => Box::new(ExpertBot { gen_discount: 0.0, ..d }),
        "expert_gen055" => Box::new(ExpertBot { gen_discount: 0.55, ..d }),
        // 防守消融：完全不看危险度、也不收手，但保留专家的碰 / 报听 / 过牌口径。
        // 用来回答「防守值多少分、放铳率能不能当段位判据」这个问题。
        "expert_nodefense" => Box::new(ExpertBot { defense_scale: 0.0, ..d }),
        // 半防守：危险度权重砍半
        "expert_halndef" => Box::new(ExpertBot { defense_scale: 0.5, ..d }),
        // 只在有人报听时才防守
        "expert_tingdef" => Box::new(ExpertBot { defense_ting_only: true, ..d }),
        // 任意防守权重：`expert_d25` = defense_scale 0.25（扫最优档用）
        other if other.starts_with("expert_d") => {
            let pct: f32 = other[8..]
                .parse()
                .unwrap_or_else(|_| panic!("expert_dNN 里的 NN 要能当数字解析：{other}"));
            Box::new(ExpertBot {
                defense_scale: (pct / 100.0).clamp(0.0, 2.0),
                ..d
            })
        }
        "speed" => Box::new(ShantenBot),
        other => panic!("unknown bot: {other}"),
    }
}

fn play_pair(
    rules: &mahjong_core::rules::RuleConfig,
    seed: u64,
    hero: &dyn Bot,
    base: &dyn Bot,
) -> i64 {
    let mut total = 0i64;
    // 同一副牌打两局，英雄分别坐 0 / 2，抵消座位与抓牌顺序偏差
    for hero_seat in [0u8, 2u8] {
        let mut st = start_hand(rules.id.as_str(), seed, None, 0);
        let mut steps = 0;
        while st.phase != Phase::Settled && steps < 800 {
            let seat = st.acting_seat().unwrap();
            let bot = if seat == Seat(hero_seat) { hero } else { base };
            let a = bot.choose(&st, rules, seat);
            apply_trusted(&mut st, rules, seat, a).expect("legal");
            steps += 1;
        }
        total += st.settlement.as_ref().unwrap().net[hero_seat as usize];
    }
    total
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1000);
    let hero_name = args.get(2).map(String::as_str).unwrap_or("expert");
    let base_name = args.get(3).map(String::as_str).unwrap_or("speed");
    let rules = default_ruleset();
    let threads = std::thread::available_parallelism()
        .map(|p| p.get())
        .unwrap_or(1)
        .min(16);

    let t0 = Instant::now();
    let chunk = (n + threads as u64 - 1) / threads as u64;
    let mut samples: Vec<i64> = Vec::new();
    let mut hero_plus = 0u64;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let start = t as u64 * chunk;
                let end = ((t as u64 + 1) * chunk).min(n);
                let hero_name = hero_name.to_string();
                let base_name = base_name.to_string();
                scope.spawn(move || {
                    let hero = mk(&hero_name);
                    let base = mk(&base_name);
                    let mut local: Vec<i64> = Vec::with_capacity((end - start) as usize);
                    let mut plus = 0u64;
                    for seed in start..end {
                        let d = play_pair(rules, seed, hero.as_ref(), base.as_ref());
                        local.push(d);
                        if d > 0 {
                            plus += 1;
                        }
                    }
                    (local, plus)
                })
            })
            .collect();
        for h in handles {
            let (local, plus) = h.join().expect("thread panicked");
            samples.extend(local);
            hero_plus += plus;
        }
    });
    let m = samples.len() as f64;
    let mean = samples.iter().map(|&v| v as f64).sum::<f64>() / m;
    // 配对差值的样本标准差 → 均值标准误 → t 值。没有 t 值就无法判断「差异」还是「噪声」
    let var = samples.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / (m - 1.0).max(1.0);
    let sd = var.sqrt();
    let se = sd / m.sqrt();
    let t = if se > 0.0 { mean / se } else { 0.0 };
    println!(
        "hero={hero_name} base={base_name} pairs={n} elapsed={:.1}s | hero avg_net/pair={:.3} ± {:.3}(SE) | t={:.2} | SD={:.1} | hero_win_pairs={:.2}%",
        t0.elapsed().as_secs_f64(),
        mean,
        se,
        t,
        sd,
        hero_plus as f64 / m * 100.0
    );
    println!(
        "  判读：|t| ≥ 2 才算显著（约 95% 置信）；avg_net/pair 是「同一副牌换座两局」的合计差，除以 2 才是每局分差。"
    );
}
