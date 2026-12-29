//! 抖音麻将口诀验证统计工具。
//!
//! 运行：`cargo run --release -p mahjong-core --example mnemonic_stats -- 100000`
//!
//! 验证维度：
//! 1. 拆刻子 vs 拆搭子：随机 14 张手牌中，拆刻子 / 拆搭子哪种结果更优；
//! 2. 先打孤张：最优弃牌中孤张 / 搭子 / 对子 / 刻子占比；
//! 3. 生张与中张危险度：10 万局自对弈中，不同阶段、牌类、生熟张的实际点炮率；
//! 4. 搭子价值：12 边张 vs 23 两面、孤张中张 vs 边张的进张对比。

use std::collections::BTreeMap;
use std::time::Instant;

use mahjong_core::bot::{Bot, ShantenBot};
use mahjong_core::decompose::decompose_all;
use mahjong_core::hand::{HandView, MeldKind};
use mahjong_core::rules::default_ruleset;
use mahjong_core::settle::Outcome;
use mahjong_core::shanten;
use mahjong_core::state::{apply_trusted, start_hand, Action, GameEvent, GangKind, Phase, Seat};
use mahjong_core::tile::{Tile, TileCounts, KIND_COUNT};
use mahjong_core::ukeire;
use mahjong_core::wall::shuffled_wall;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TileClass {
    Triplet,
    Pair,
    Taatsu,
    Isolated,
    Other,
}

fn has_neighbor(counts: &TileCounts, tile: Tile) -> bool {
    if !tile.is_suited() {
        return false;
    }
    let rank = tile.rank() as i32;
    let suit_base = tile.suit_index() as i32 * 9;
    for delta in [-2i32, -1, 1, 2] {
        let r = rank + delta;
        if (1..=9).contains(&r) {
            let other = Tile((suit_base + (r - 1)) as u8);
            if counts.count(other) > 0 {
                return true;
            }
        }
    }
    false
}

fn classify(counts: &TileCounts, tile: Tile) -> TileClass {
    let c = counts.count(tile);
    if c == 3 {
        TileClass::Triplet
    } else if c == 2 {
        TileClass::Pair
    } else if c == 1 {
        if has_neighbor(counts, tile) {
            TileClass::Taatsu
        } else {
            TileClass::Isolated
        }
    } else {
        TileClass::Other
    }
}

#[derive(Clone, Default)]
struct ShapeStats {
    hands: u64,
    // 最优弃牌中包含某类别的次数（按手牌计）
    opt_has_isolated: u64,
    opt_has_taatsu: u64,
    opt_has_pair: u64,
    opt_has_triplet: u64,
    // 最优弃牌张数按类别
    opt_tiles_isolated: u64,
    opt_tiles_taatsu: u64,
    opt_tiles_pair: u64,
    opt_tiles_triplet: u64,
    opt_tiles_total: u64,
    // 拆刻子 vs 拆搭子（同时存在两种弃牌时）
    both_hands: u64,
    triplet_better: u64,
    equal: u64,
    taatsu_better: u64,
    sum_sh_triplet: i64,
    sum_sh_taatsu: i64,
    sum_uk_triplet: i64,
    sum_uk_taatsu: i64,
}

fn merge_shape(a: &mut ShapeStats, b: ShapeStats) {
    a.hands += b.hands;
    a.opt_has_isolated += b.opt_has_isolated;
    a.opt_has_taatsu += b.opt_has_taatsu;
    a.opt_has_pair += b.opt_has_pair;
    a.opt_has_triplet += b.opt_has_triplet;
    a.opt_tiles_isolated += b.opt_tiles_isolated;
    a.opt_tiles_taatsu += b.opt_tiles_taatsu;
    a.opt_tiles_pair += b.opt_tiles_pair;
    a.opt_tiles_triplet += b.opt_tiles_triplet;
    a.opt_tiles_total += b.opt_tiles_total;
    a.both_hands += b.both_hands;
    a.triplet_better += b.triplet_better;
    a.equal += b.equal;
    a.taatsu_better += b.taatsu_better;
    a.sum_sh_triplet += b.sum_sh_triplet;
    a.sum_sh_taatsu += b.sum_sh_taatsu;
    a.sum_uk_triplet += b.sum_uk_triplet;
    a.sum_uk_taatsu += b.sum_uk_taatsu;
}

fn shape_chunk(seed_start: u64, seed_end: u64) -> ShapeStats {
    let mut s = ShapeStats::default();
    for seed in seed_start..seed_end {
        let wall = shuffled_wall(seed);
        let mut tiles: Vec<Tile> = wall[..14].to_vec();
        tiles.sort_unstable();
        let counts = TileCounts::of(&tiles);
        if !decompose_all(&HandView::from_concealed(counts)).is_empty() {
            continue; // 已和牌不适合做弃牌取舍题
        }
        // 收集所有可打牌
        let mut options: Vec<(Tile, i8, u16, TileClass)> = Vec::new();
        for kind in 0..KIND_COUNT as u8 {
            let tile = Tile(kind);
            if counts.count(tile) == 0 {
                continue;
            }
            let mut after = counts;
            after.remove(tile);
            let after_hand = HandView::from_concealed(after);
            let sh = shanten::shanten(&after, 0);
            let uk = ukeire::ukeire(&after_hand, &counts).total;
            options.push((tile, sh, uk, classify(&counts, tile)));
        }
        if options.is_empty() {
            continue;
        }
        s.hands += 1;
        let min_sh = options.iter().map(|x| x.1).min().unwrap();
        let best_uk = options
            .iter()
            .filter(|x| x.1 == min_sh)
            .map(|x| x.2)
            .max()
            .unwrap();
        let optimal: Vec<&(Tile, i8, u16, TileClass)> = options
            .iter()
            .filter(|x| x.1 == min_sh && x.2 == best_uk)
            .collect();

        let mut has = (false, false, false, false); // iso, taatsu, pair, triplet
        for x in &optimal {
            s.opt_tiles_total += 1;
            match x.3 {
                TileClass::Isolated => {
                    s.opt_tiles_isolated += 1;
                    has.0 = true;
                }
                TileClass::Taatsu => {
                    s.opt_tiles_taatsu += 1;
                    has.1 = true;
                }
                TileClass::Pair => {
                    s.opt_tiles_pair += 1;
                    has.2 = true;
                }
                TileClass::Triplet => {
                    s.opt_tiles_triplet += 1;
                    has.3 = true;
                }
                TileClass::Other => {}
            }
        }
        if has.0 {
            s.opt_has_isolated += 1;
        }
        if has.1 {
            s.opt_has_taatsu += 1;
        }
        if has.2 {
            s.opt_has_pair += 1;
        }
        if has.3 {
            s.opt_has_triplet += 1;
        }

        // 拆刻子 vs 拆搭子：比较两类弃牌各自能达到的最好结果
        let best_triplet = options
            .iter()
            .filter(|x| x.3 == TileClass::Triplet)
            .min_by_key(|x| (x.1, std::cmp::Reverse(x.2)));
        let best_taatsu = options
            .iter()
            .filter(|x| x.3 == TileClass::Taatsu)
            .min_by_key(|x| (x.1, std::cmp::Reverse(x.2)));
        if let (Some(t), Some(a)) = (best_triplet, best_taatsu) {
            s.both_hands += 1;
            s.sum_sh_triplet += t.1 as i64;
            s.sum_sh_taatsu += a.1 as i64;
            s.sum_uk_triplet += t.2 as i64;
            s.sum_uk_taatsu += a.2 as i64;
            let t_key = (t.1, -(t.2 as i32));
            let a_key = (a.1, -(a.2 as i32));
            if t_key < a_key {
                s.triplet_better += 1;
            } else if t_key > a_key {
                s.taatsu_better += 1;
            } else {
                s.equal += 1;
            }
        }
    }
    s
}

#[derive(Clone, Default)]
struct DealInStats {
    /// [阶段 0早/1中/2晚][牌类 0幺九/1二八/2中张][0熟张/1生张]
    totals: [[[u64; 2]; 3]; 3],
    wins: [[[u64; 2]; 3]; 3],
}

fn merge_deal_in(a: &mut DealInStats, b: DealInStats) {
    for s in 0..3 {
        for c in 0..3 {
            for f in 0..2 {
                a.totals[s][c][f] += b.totals[s][c][f];
                a.wins[s][c][f] += b.wins[s][c][f];
            }
        }
    }
}

fn deal_chunk(seed_start: u64, seed_end: u64) -> DealInStats {
    let rules = default_ruleset();
    let bot = ShantenBot;
    let mut stats = DealInStats::default();
    for seed in seed_start..seed_end {
        let mut st = start_hand(rules.id.as_str(), seed, None, 0);
        let mut seen = TileCounts::default(); // 牌桌可见牌（弃牌 + 副露）
        let mut last_discard: Option<(Seat, Tile, usize, usize, usize)> = None;
        let mut steps = 0;
        while st.phase != Phase::Settled && steps < 800 {
            let seat = st.acting_seat().unwrap();
            let action = bot.choose(&st, rules, seat);
            if let Action::Discard { tile } = &action {
                let stage = if st.discards_total <= 8 {
                    0
                } else if st.discards_total <= 20 {
                    1
                } else {
                    2
                };
                let class = match tile.rank() {
                    1 | 9 => 0,
                    2 | 8 => 1,
                    _ => 2,
                };
                let fresh = usize::from(seen.count(*tile) == 0);
                stats.totals[stage][class][fresh] += 1;
                last_discard = Some((seat, *tile, stage, class, fresh));
            }
            let events = apply_trusted(&mut st, rules, seat, action).expect("bot action legal");
            for ev in &events {
                match ev {
                    GameEvent::Discarded { tile, .. } => seen.add(*tile),
                    GameEvent::Called { kind, tile, .. } => match kind {
                        MeldKind::Peng => {
                            seen.add(*tile);
                            seen.add(*tile);
                        }
                        MeldKind::GangMing => {
                            for _ in 0..3 {
                                seen.add(*tile);
                            }
                        }
                        _ => {}
                    },
                    GameEvent::Gang { kind, tile, .. } => match kind {
                        GangKind::An => {
                            for _ in 0..4 {
                                seen.add(*tile);
                            }
                        }
                        GangKind::Bu => seen.add(*tile),
                        GangKind::Ming => {}
                    },
                    _ => {}
                }
            }
            // 点炮可能在下一次 apply（点胡确认）才结算，需要回溯到上一张弃牌
            if let (Some((discarder, discarded, stage, class, fresh)), Some(settle)) =
                (last_discard, &st.settlement)
            {
                if let Outcome::Win {
                    self_draw: false,
                    rob_kong: false,
                    from: Some(from),
                    win_tile,
                    ..
                } = &settle.outcome
                {
                    if *from == discarder && *win_tile == discarded {
                        stats.wins[stage][class][fresh] += 1;
                    }
                }
            }
            steps += 1;
        }
    }
    stats
}

fn pct(a: u64, b: u64) -> f64 {
    if b == 0 {
        0.0
    } else {
        a as f64 / b as f64 * 100.0
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10000);
    let threads = std::thread::available_parallelism()
        .map(|p| p.get())
        .unwrap_or(1)
        .min(16);
    let rules = default_ruleset();

    // ── 1&2. 随机 14 张手牌：牌型分类与拆刻子/拆搭子 ─────────────────
    let t0 = Instant::now();
    let mut shape = ShapeStats::default();
    let chunk = (n + threads as u64 - 1) / threads as u64;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let start = t as u64 * chunk;
                let end = ((t as u64 + 1) * chunk).min(n);
                scope.spawn(move || shape_chunk(start, end))
            })
            .collect();
        for h in handles {
            merge_shape(&mut shape, h.join().expect("thread panicked"));
        }
    });
    println!(
        "[shape] sample_hands={} elapsed={:.2}s",
        shape.hands,
        t0.elapsed().as_secs_f64()
    );
    let total_opt = shape.opt_tiles_total.max(1) as f64;
    println!(
        "  optimal-discard tiles by class: isolated={:.1}% taatsu={:.1}% pair={:.1}% triplet={:.1}%",
        shape.opt_tiles_isolated as f64 / total_opt * 100.0,
        shape.opt_tiles_taatsu as f64 / total_opt * 100.0,
        shape.opt_tiles_pair as f64 / total_opt * 100.0,
        shape.opt_tiles_triplet as f64 / total_opt * 100.0
    );
    let hands = shape.hands.max(1) as f64;
    println!(
        "  hands whose optimal set includes: isolated={:.1}% taatsu={:.1}% pair={:.1}% triplet={:.1}%",
        shape.opt_has_isolated as f64 / hands * 100.0,
        shape.opt_has_taatsu as f64 / hands * 100.0,
        shape.opt_has_pair as f64 / hands * 100.0,
        shape.opt_has_triplet as f64 / hands * 100.0
    );
    if shape.both_hands > 0 {
        let b = shape.both_hands as f64;
        println!(
            "  [break triplet vs taatsu] hands={} triplet_better={:.2}% equal={:.2}% taatsu_better={:.2}%",
            shape.both_hands,
            shape.triplet_better as f64 / b * 100.0,
            shape.equal as f64 / b * 100.0,
            shape.taatsu_better as f64 / b * 100.0
        );
        println!(
            "  avg after best triplet-break: shanten={:.2} ukeire={:.2} | best taatsu-break: shanten={:.2} ukeire={:.2}",
            shape.sum_sh_triplet as f64 / b,
            shape.sum_uk_triplet as f64 / b,
            shape.sum_sh_taatsu as f64 / b,
            shape.sum_uk_taatsu as f64 / b,
        );
    }

    // ── 3. 10 万局自对弈：生张/牌类/阶段 点炮率 ─────────────────────
    let t1 = Instant::now();
    let mut deal = DealInStats::default();
    let chunk = (n + threads as u64 - 1) / threads as u64;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let start = t as u64 * chunk;
                let end = ((t as u64 + 1) * chunk).min(n);
                scope.spawn(move || deal_chunk(start, end))
            })
            .collect();
        for h in handles {
            merge_deal_in(&mut deal, h.join().expect("thread panicked"));
        }
    });
    println!(
        "\n[deal-in] sample_hands={} elapsed={:.2}s",
        n,
        t1.elapsed().as_secs_f64()
    );
    let stage_labels = ["前期(≤8张弃牌)", "中期(9-20)", "后期(21+)"];
    let class_labels = ["幺九(1/9)", "二八(2/8)", "中张(3-7)"];
    let fresh_labels = ["熟张", "生张"];
    let mut fresh_tot = [[0u64; 2]; 3]; // [class][fresh]
    let mut fresh_win = [[0u64; 2]; 3];
    for s in 0..3 {
        for c in 0..3 {
            for f in 0..2 {
                let t = deal.totals[s][c][f];
                let w = deal.wins[s][c][f];
                fresh_tot[c][f] += t;
                fresh_win[c][f] += w;
                println!(
                    "  {} {} {}: discards={} deal_in={} rate={:.3}%",
                    stage_labels[s],
                    class_labels[c],
                    fresh_labels[f],
                    t,
                    w,
                    pct(w, t)
                );
            }
        }
    }
    println!("\n  summary by class x fresh (all stages):");
    for c in 0..3 {
        for f in 0..2 {
            println!(
                "    {} {}: discards={} deal_in={} rate={:.3}%",
                class_labels[c],
                fresh_labels[f],
                fresh_tot[c][f],
                fresh_win[c][f],
                pct(fresh_win[c][f], fresh_tot[c][f])
            );
        }
    }
    let fresh_all: u64 = (0..3).map(|c| fresh_tot[c][1]).sum();
    let fresh_wins: u64 = (0..3).map(|c| fresh_win[c][1]).sum();
    let safe_all: u64 = (0..3).map(|c| fresh_tot[c][0]).sum();
    let safe_wins: u64 = (0..3).map(|c| fresh_win[c][0]).sum();
    println!(
        "    all 生张 deal_in rate={:.3}% | all 熟张 rate={:.3}% (lift={:.2}x)",
        pct(fresh_wins, fresh_all),
        pct(safe_wins, safe_all),
        if safe_wins == 0 {
            0.0
        } else {
            (fresh_wins as f64 / fresh_all as f64) / (safe_wins as f64 / safe_all as f64)
        }
    );

    // ── 4. 典型搭子进张对比（引擎计算） ───────────────────────────────
    println!("\n[shapes] 典型形状进张对比（3 面子 + 将 + 形状）");
    let templates: Vec<(&str, Vec<u8>)> = vec![
        ("边张 12 条（听 3 条）", vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 13, 18, 19]),
        ("两面 23 条（听 1/4 条）", vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 13, 19, 20]),
        ("嵌张 13 条（听 2 条）", vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 13, 18, 20]),
    ];
    for (label, indices) in &templates {
        let mut counts = TileCounts::default();
        for &i in indices {
            counts.add(Tile(i));
        }
        let hand = HandView::from_concealed(counts);
        let visible = hand.visible_counts();
        let uk = ukeire::ukeire(&hand, &visible);
        println!(
            "  {}: shanten={} ukeire_total={} tiles={:?}",
            label,
            shanten::shanten(&counts, 0),
            uk.total,
            uk.tiles
                .iter()
                .map(|x| (x.tile.label(), x.remaining))
                .collect::<Vec<_>>()
        );
    }
    // 将牌扩展面：同花色距离 ≤2 的邻牌种数（用 4 张/种估算）
    let mut flex: BTreeMap<u8, (u8, u8)> = BTreeMap::new();
    for rank in 1..=9u8 {
        let mut kinds = 0u8;
        for delta in [-2i8, -1, 1, 2] {
            let r = rank as i8 + delta;
            if (1..=9).contains(&r) {
                kinds += 1;
            }
        }
        flex.insert(rank, (kinds, kinds * 4));
    }
    let flex_text: Vec<String> = flex
        .iter()
        .map(|(rank, (k, t))| format!("{rank}:{k}种/{t}张"))
        .collect();
    println!(
        "\n[pair flex] 对子作将的扩展邻牌面（同花色 ±2）：{}",
        flex_text.join(" ")
    );
    let _ = rules;
}
