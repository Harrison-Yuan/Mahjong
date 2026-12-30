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
    match name {
        "expert" => Box::new(ExpertBot::default()),
        // 从不放过点胡的对照版本（用于归因过牌决策）
        "expert_nopass" => Box::new(ExpertBot {
            pass_margin: f64::MAX,
        }),
        // 更保守的过牌边际
        "expert_m3" => Box::new(ExpertBot { pass_margin: 3.0 }),
        "expert_m5" => Box::new(ExpertBot { pass_margin: 5.0 }),
        "expert_m8" => Box::new(ExpertBot { pass_margin: 8.0 }),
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
    let mut net_sum = 0i64;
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
                    let (mut net, mut plus) = (0i64, 0u64);
                    for seed in start..end {
                        let d = play_pair(rules, seed, hero.as_ref(), base.as_ref());
                        net += d;
                        if d > 0 {
                            plus += 1;
                        }
                    }
                    (net, plus)
                })
            })
            .collect();
        for h in handles {
            let (net, plus) = h.join().expect("thread panicked");
            net_sum += net;
            hero_plus += plus;
        }
    });
    println!(
        "hero={hero_name} base={base_name} pairs={n} elapsed={:.1}s | hero avg_net/pair={:.3} | hero_win_pairs={:.2}%",
        t0.elapsed().as_secs_f64(),
        net_sum as f64 / n as f64,
        hero_plus as f64 / n as f64 * 100.0
    );
}
