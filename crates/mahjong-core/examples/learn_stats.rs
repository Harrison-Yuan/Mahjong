//! 概率统计工具：采样 N 局四人 Bot 自对弈，输出和牌率 / 牌型分布 / 起手向听分布。
//!
//! 运行：`cargo run --release -p mahjong-core --example learn_stats -- 100000 expert`
//! 第二参数为口径：`expert`（默认，高手）/ `speed`（纯速度启发式）。
//! 多线程按 seed 区间并行，热路径使用 `apply_trusted`（Bot 动作来自 `legal_actions`）。

use std::collections::BTreeMap;
use std::time::Instant;

use mahjong_core::bot::{Bot, ExpertBot, ShantenBot};
use mahjong_core::fan::ScoreLineKind;
use mahjong_core::rules::default_ruleset;
use mahjong_core::settle::Outcome;
use mahjong_core::shanten;
use mahjong_core::state::{apply_trusted, start_hand, Phase};
use mahjong_core::tile::{Tile, TileCounts};

#[derive(Default)]
struct Stats {
    hands: u64,
    wins: u64,
    draws: u64,
    self_draw: u64,
    discard_win: u64,
    rob: u64,
    fan_counts: BTreeMap<String, u64>,
    additive_counts: BTreeMap<String, u64>,
    total_fan_sum: u64,
    main_fan_sum: u64,
    ting_sum: u64,
    discards_sum: u64,
}

fn run_chunk(
    seed_start: u64,
    seed_end: u64,
    rules: &'static mahjong_core::rules::RuleConfig,
    expert: bool,
) -> Stats {
    let bot: Box<dyn Bot> = if expert {
        Box::new(ExpertBot::default())
    } else {
        Box::new(ShantenBot)
    };
    let mut s = Stats::default();
    for seed in seed_start..seed_end {
        let mut st = start_hand(rules.id.as_str(), seed, None, 0);
        let mut steps = 0;
        while st.phase != Phase::Settled && steps < 800 {
            let seat = st.acting_seat().unwrap();
            let a = bot.choose(&st, rules, seat);
            apply_trusted(&mut st, rules, seat, a).unwrap();
            steps += 1;
        }
        let settlement = st.settlement.as_ref().expect("settled");
        s.hands += 1;
        s.ting_sum += settlement.ting.iter().filter(|&&t| t).count() as u64;
        s.discards_sum += st.discards_total as u64;
        match &settlement.outcome {
            Outcome::Win {
                self_draw,
                rob_kong,
                ..
            } => {
                s.wins += 1;
                if *rob_kong {
                    s.rob += 1;
                } else if *self_draw {
                    s.self_draw += 1;
                } else {
                    s.discard_win += 1;
                }
                if let Some(sheet) = &settlement.fan_sheet {
                    s.total_fan_sum += sheet.fan_total as u64;
                    s.main_fan_sum += sheet.main_fan_total as u64;
                    for l in &sheet.lines {
                        match l.kind {
                            ScoreLineKind::MainFan => {
                                *s.fan_counts.entry(l.id.clone()).or_default() += 1;
                            }
                            ScoreLineKind::Additive => {
                                *s.additive_counts.entry(l.id.clone()).or_default() += 1;
                            }
                        }
                    }
                }
            }
            Outcome::Draw => s.draws += 1,
        }
    }
    s
}

fn merge(a: &mut Stats, b: Stats) {
    a.hands += b.hands;
    a.wins += b.wins;
    a.draws += b.draws;
    a.self_draw += b.self_draw;
    a.discard_win += b.discard_win;
    a.rob += b.rob;
    for (k, v) in b.fan_counts {
        *a.fan_counts.entry(k).or_default() += v;
    }
    for (k, v) in b.additive_counts {
        *a.additive_counts.entry(k).or_default() += v;
    }
    a.total_fan_sum += b.total_fan_sum;
    a.main_fan_sum += b.main_fan_sum;
    a.ting_sum += b.ting_sum;
    a.discards_sum += b.discards_sum;
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1000);
    let expert = args.get(2).map(|s| s.as_str()) != Some("speed");
    let rules: &'static mahjong_core::rules::RuleConfig = default_ruleset();
    let threads = std::thread::available_parallelism()
        .map(|p| p.get())
        .unwrap_or(1)
        .min(16);

    let t0 = Instant::now();
    let mut total = Stats::default();
    let chunk = (n + threads as u64 - 1) / threads as u64;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let start = t as u64 * chunk;
                let end = ((t as u64 + 1) * chunk).min(n);
                scope.spawn(move || run_chunk(start, end, rules, expert))
            })
            .collect();
        for h in handles {
            merge(&mut total, h.join().expect("thread panicked"));
        }
    });
    let elapsed = t0.elapsed();
    println!(
        "bot={} sample_hands={} threads={} elapsed={:.2}s ({:.1} hands/s)",
        if expert { "expert" } else { "speed" },
        n,
        threads,
        elapsed.as_secs_f64(),
        n as f64 / elapsed.as_secs_f64()
    );
    let hands = total.hands as f64;
    let wins = total.wins as f64;
    println!(
        "wins={} draws={} win_rate={:.2}% draw_rate={:.2}%",
        total.wins,
        total.draws,
        wins / hands * 100.0,
        total.draws as f64 / hands * 100.0
    );
    println!(
        "self_draw={:.2}% discard_win={:.2}% rob={:.2}%",
        total.self_draw as f64 / wins * 100.0,
        total.discard_win as f64 / wins * 100.0,
        total.rob as f64 / wins * 100.0
    );
    println!(
        "avg_total_fan={:.3} avg_main_fan={:.3} avg_ting_players={:.3} avg_discards_per_hand={:.2}",
        total.total_fan_sum as f64 / wins,
        total.main_fan_sum as f64 / wins,
        total.ting_sum as f64 / hands,
        total.discards_sum as f64 / hands
    );
    let mut fc: Vec<_> = total.fan_counts.iter().collect();
    fc.sort_by(|a, b| b.1.cmp(a.1));
    for (id, c) in fc {
        println!(
            "fan {id}: count={c} share_of_wins={:.3}% share_of_hands={:.3}%",
            *c as f64 / wins * 100.0,
            *c as f64 / hands * 100.0
        );
    }
    let mut ac: Vec<_> = total.additive_counts.iter().collect();
    ac.sort_by(|a, b| b.1.cmp(a.1));
    for (id, c) in ac {
        println!(
            "additive {id}: count={c} share_of_wins={:.2}%",
            *c as f64 / wins * 100.0
        );
    }

    // 起手向听分布（并行抽取 n 局发牌 × 4 家）
    let t1 = Instant::now();
    let mut dist = [0u64; 5];
    let start_chunk = (n + threads as u64 - 1) / threads as u64;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let start = t as u64 * start_chunk;
                let end = ((t as u64 + 1) * start_chunk).min(n);
                scope.spawn(move || {
                    let mut local = [0u64; 5];
                    for seed in start..end {
                        let dealt = mahjong_core::deal(seed);
                        for seat in 0..4 {
                            let mut counts = TileCounts::default();
                            for &t in &dealt.hands[seat] {
                                counts.add(t);
                            }
                            let sh = if counts.total() == 14 {
                                (0..34u8)
                                    .map(Tile)
                                    .filter(|&t| counts.count(t) > 0)
                                    .map(|t| {
                                        let mut c = counts;
                                        c.remove(t);
                                        shanten::shanten(&c, 0)
                                    })
                                    .min()
                                    .unwrap_or(8)
                            } else {
                                shanten::shanten(&counts, 0)
                            };
                            let bucket = sh.clamp(0, 4) as usize;
                            local[bucket] += 1;
                        }
                    }
                    local
                })
            })
            .collect();
        for h in handles {
            let local = h.join().expect("thread panicked");
            for i in 0..5 {
                dist[i] += local[i];
            }
        }
    });
    let stotal: f64 = dist.iter().sum::<u64>() as f64;
    println!(
        "start_shanten samples={} (elapsed {:.2}s) 0={:.2}% 1={:.2}% 2={:.2}% 3={:.2}% 4+={:.2}%",
        stotal as u64,
        t1.elapsed().as_secs_f64(),
        dist[0] as f64 / stotal * 100.0,
        dist[1] as f64 / stotal * 100.0,
        dist[2] as f64 / stotal * 100.0,
        dist[3] as f64 / stotal * 100.0,
        dist[4] as f64 / stotal * 100.0
    );
}
