//! 下叫策略统计：采样 N 局四人 Bot 自对弈，统计"如何下叫赢的更多"。
//!
//! 运行：`cargo run --release -p mahjong-core --example tenpai_stats -- 100000 expert`
//! 第二参数为口径：`expert`（默认，高手：全牌池进张 + 防守 + 报听）/ `speed`（纯速度启发式）。
//!
//! 统计维度：
//! - 起手向听 → 下叫率 / 和牌率 / 平均净分；
//! - 首次下叫的听牌张数、听牌种类、巡目 → 和牌率 / 平均净分；
//! - 有豆 vs 无豆下叫 → 和牌率 / 点胡率；
//! - 和牌 / 听牌未和 / 未听 三类的净分构成（牌型 / 豆 / 鸡 / 查叫）；
//! - 和牌方式、各牌型平均净收益、鸡牌相关流水频率。

use std::collections::BTreeMap;
use std::time::Instant;

use mahjong_core::bot::{Bot, ExpertBot, ShantenBot};
use mahjong_core::fan::{ScoreLineKind, WinFlags};
use mahjong_core::rules::default_ruleset;
use mahjong_core::settle::Outcome;
use mahjong_core::shanten;
use mahjong_core::state::{apply_trusted, start_hand, Action, Phase, Seat, TableState};
use mahjong_core::tenpai;
use mahjong_core::tile::Tile;
use mahjong_core::KIND_COUNT;

#[derive(Clone, Copy, Default)]
struct TenpaiRec {
    turn: u32,
    wait_kinds: u8,
    wait_remaining: u16,
    has_pass: bool,
}

#[derive(Clone, Default)]
struct StartBucket {
    n: u64,
    tenpai: u64,
    wins: u64,
    net: i64,
}

#[derive(Clone, Default)]
struct ResultBucket {
    n: u64,
    wins: u64,
    net: i64,
}

#[derive(Clone, Default)]
struct PassBucket {
    n: u64,
    wins: u64,
    point_wins: u64,
    net: i64,
}

#[derive(Clone, Default)]
struct CatStats {
    n: u64,
    net: i64,
    fan: i64,
    gang: i64,
    chicken: i64,
    chajiao: i64,
    penalty: i64,
}

#[derive(Clone, Default)]
struct Stats {
    hands: u64,
    wins: u64,
    draws: u64,
    /// 起手 0/1/2/3/4+ 向听
    start: [StartBucket; 5],
    /// 首次下叫听牌剩余张数：≤3 / 4 / 5-6 / 7-8 / ≥9
    wait_remaining: [ResultBucket; 5],
    /// 听牌种类：1 / 2 / 3+
    wait_kinds: [ResultBucket; 3],
    /// 首次下叫巡目（累计弃牌数）：≤8 / 9-14 / 15-20 / 21-26 / 27+
    tenpai_turn: [ResultBucket; 5],
    /// 首次下叫时无豆 / 有豆
    pass: [PassBucket; 2],
    /// 和牌者主番：次数 / 净分合计
    winner_fan: BTreeMap<String, (u64, i64)>,
    /// 和牌方式：0=点胡 1=自摸
    win_method: [ResultBucket; 2],
    /// 鸡/豆/罚流水：id -> (笔数, 金额合计)
    line_stats: BTreeMap<String, (u64, i64)>,
    /// 0=和牌 1=听牌未和 2=未听牌
    cat: [CatStats; 3],
}

fn merge_result(a: &mut ResultBucket, b: &ResultBucket) {
    a.n += b.n;
    a.wins += b.wins;
    a.net += b.net;
}

fn merge_stats(a: &mut Stats, b: Stats) {
    a.hands += b.hands;
    a.wins += b.wins;
    a.draws += b.draws;
    for i in 0..5 {
        a.start[i].n += b.start[i].n;
        a.start[i].tenpai += b.start[i].tenpai;
        a.start[i].wins += b.start[i].wins;
        a.start[i].net += b.start[i].net;
        merge_result(&mut a.wait_remaining[i], &b.wait_remaining[i]);
        merge_result(&mut a.tenpai_turn[i], &b.tenpai_turn[i]);
    }
    for i in 0..3 {
        merge_result(&mut a.wait_kinds[i], &b.wait_kinds[i]);
    }
    for i in 0..2 {
        a.pass[i].n += b.pass[i].n;
        a.pass[i].wins += b.pass[i].wins;
        a.pass[i].point_wins += b.pass[i].point_wins;
        a.pass[i].net += b.pass[i].net;
        merge_result(&mut a.win_method[i], &b.win_method[i]);
    }
    for (k, (n, v)) in b.winner_fan {
        let e = a.winner_fan.entry(k).or_default();
        e.0 += n;
        e.1 += v;
    }
    for (k, (n, v)) in b.line_stats {
        let e = a.line_stats.entry(k).or_default();
        e.0 += n;
        e.1 += v;
    }
    for i in 0..3 {
        a.cat[i].n += b.cat[i].n;
        a.cat[i].net += b.cat[i].net;
        a.cat[i].fan += b.cat[i].fan;
        a.cat[i].gang += b.cat[i].gang;
        a.cat[i].chicken += b.cat[i].chicken;
        a.cat[i].chajiao += b.cat[i].chajiao;
        a.cat[i].penalty += b.cat[i].penalty;
    }
}

fn start_shanten(p: &mahjong_core::state::PlayerState) -> i8 {
    let open = p.meld_count();
    if p.hand_view().structural_tiles() == 14 {
        let mut best = 8i8;
        for k in 0..KIND_COUNT as u8 {
            let t = Tile(k);
            if p.hand.count(t) == 0 {
                continue;
            }
            let mut c = p.hand;
            c.remove(t);
            best = best.min(shanten::shanten(&c, open));
        }
        best
    } else {
        shanten::shanten(&p.hand, open)
    }
}

fn wait_info(
    state: &TableState,
    seat: Seat,
    rules: &'static mahjong_core::rules::RuleConfig,
) -> Option<(u8, u16)> {
    let p = state.player(seat);
    let hand = p.hand_view();
    if hand.structural_tiles() != 13 || shanten::shanten(&p.hand, p.meld_count()) != 0 {
        return None;
    }
    let flags = WinFlags {
        has_pass: p.has_pass,
        declared_ting: p.declared_ting,
        ..Default::default()
    };
    let visible = hand.visible_counts();
    let ws = tenpai::waits(&hand, &visible, flags, rules);
    if ws.is_empty() {
        return None;
    }
    let remaining: u16 = ws.iter().map(|w| w.remaining as u16).sum();
    Some((ws.len() as u8, remaining))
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
        let starts: [i8; 4] = std::array::from_fn(|i| start_shanten(st.player(Seat(i as u8))));
        let mut recs: [Option<TenpaiRec>; 4] = [None; 4];
        let record_tenpai = |st: &TableState, seat: Seat, recs: &mut [Option<TenpaiRec>; 4]| {
            if recs[seat.index()].is_some() {
                return;
            }
            if let Some((kinds, remaining)) = wait_info(st, seat, rules) {
                let p = st.player(seat);
                recs[seat.index()] = Some(TenpaiRec {
                    turn: st.discards_total,
                    wait_kinds: kinds,
                    wait_remaining: remaining,
                    has_pass: p.has_pass,
                });
            }
        };

        // 起手 13 张即听牌（闲家）
        for i in 0..4 {
            record_tenpai(&st, Seat(i as u8), &mut recs);
        }

        let mut steps = 0;
        while st.phase != Phase::Settled && steps < 800 {
            let seat = st.acting_seat().unwrap();
            let action = bot.choose(&st, rules, seat);
            apply_trusted(&mut st, rules, seat, action.clone()).expect("bot action must be legal");
            // 弃牌 / 报听后，若 13 张手牌听牌，记录首次下叫
            if matches!(action, Action::Discard { .. } | Action::DeclareTing { .. }) {
                record_tenpai(&st, seat, &mut recs);
            }
            steps += 1;
        }
        let settlement = st.settlement.as_ref().expect("settled");
        s.hands += 1;
        match &settlement.outcome {
            Outcome::Win { .. } => s.wins += 1,
            Outcome::Draw => s.draws += 1,
        }
        let winner = settlement.winner;
        let winner_self_draw = matches!(
            settlement.outcome,
            Outcome::Win {
                self_draw: true,
                rob_kong: false,
                ..
            }
        );

        // 每座位的分类净分构成
        for i in 0..4 {
            let seat = Seat(i as u8);
            let ting = settlement.ting[i];
            let won = winner == Some(seat);
            let cat_idx = if won {
                0
            } else if ting {
                1
            } else {
                2
            };
            let mut fan = 0i64;
            let mut gang = 0i64;
            let mut chicken = 0i64;
            let mut chajiao = 0i64;
            let mut penalty = 0i64;
            for l in &settlement.lines {
                let delta = if l.to == seat {
                    l.amount
                } else if l.from == Some(seat) {
                    -l.amount
                } else {
                    0
                };
                if delta == 0 {
                    continue;
                }
                match l.kind.as_str() {
                    "fan" => fan += delta,
                    "gang" => gang += delta,
                    "chicken" => chicken += delta,
                    "chajiao" => chajiao += delta,
                    _ => penalty += delta,
                }
            }
            let c = &mut s.cat[cat_idx];
            c.n += 1;
            c.net += settlement.net[i];
            c.fan += fan;
            c.gang += gang;
            c.chicken += chicken;
            c.chajiao += chajiao;
            c.penalty += penalty;

            // 起手向听 → 下叫 / 和牌 / 净分
            let sb = starts[i].clamp(0, 4) as usize;
            let b = &mut s.start[sb];
            b.n += 1;
            if recs[i].is_some() || ting {
                b.tenpai += 1;
            }
            if won {
                b.wins += 1;
            }
            b.net += settlement.net[i];

            // 首次下叫记录
            if let Some(r) = recs[i] {
                let rem_bucket = if r.wait_remaining <= 3 {
                    0
                } else if r.wait_remaining == 4 {
                    1
                } else if r.wait_remaining <= 6 {
                    2
                } else if r.wait_remaining <= 8 {
                    3
                } else {
                    4
                };
                let wb = &mut s.wait_remaining[rem_bucket];
                wb.n += 1;
                if won {
                    wb.wins += 1;
                }
                wb.net += settlement.net[i];

                let kinds_bucket = (r.wait_kinds.saturating_sub(1)).min(2) as usize;
                let kb = &mut s.wait_kinds[kinds_bucket];
                kb.n += 1;
                if won {
                    kb.wins += 1;
                }
                kb.net += settlement.net[i];

                let turn_bucket = if r.turn <= 8 {
                    0
                } else if r.turn <= 14 {
                    1
                } else if r.turn <= 20 {
                    2
                } else if r.turn <= 26 {
                    3
                } else {
                    4
                };
                let tb = &mut s.tenpai_turn[turn_bucket];
                tb.n += 1;
                if won {
                    tb.wins += 1;
                }
                tb.net += settlement.net[i];

                let p = &mut s.pass[usize::from(r.has_pass)];
                p.n += 1;
                if won {
                    p.wins += 1;
                    if !winner_self_draw {
                        p.point_wins += 1;
                    }
                }
                p.net += settlement.net[i];
            }
        }

        // 和牌者：牌型收益 / 和牌方式
        if let Some(w) = winner {
            let net = settlement.net[w.index()];
            if let Some(sheet) = &settlement.fan_sheet {
                for l in &sheet.lines {
                    if l.kind == ScoreLineKind::MainFan {
                        let e = s.winner_fan.entry(l.id.clone()).or_default();
                        e.0 += 1;
                        e.1 += net;
                    }
                }
            }
            let m = if winner_self_draw { 1 } else { 0 };
            let mb = &mut s.win_method[m];
            mb.n += 1;
            mb.wins += 1;
            mb.net += net;
        }

        // 鸡/豆/罚流水
        for l in &settlement.lines {
            if matches!(l.kind.as_str(), "chicken" | "gang" | "penalty") {
                let e = s.line_stats.entry(l.id.clone()).or_default();
                e.0 += 1;
                e.1 += l.amount;
            }
        }
    }
    s
}

fn pct(a: u64, b: u64) -> f64 {
    if b == 0 {
        0.0
    } else {
        a as f64 / b as f64 * 100.0
    }
}

fn avg(a: i64, b: u64) -> f64 {
    if b == 0 {
        0.0
    } else {
        a as f64 / b as f64
    }
}

fn print_result_bucket(label: &str, b: &ResultBucket) {
    println!(
        "  {label}: n={} wins={} win_rate={:.2}% avg_net={:.2}",
        b.n,
        b.wins,
        pct(b.wins, b.n),
        avg(b.net, b.n)
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10000);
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
            merge_stats(&mut total, h.join().expect("thread panicked"));
        }
    });
    println!(
        "bot={} sample_hands={} threads={} elapsed={:.2}s ({:.1} hands/s)",
        if expert { "expert" } else { "speed" },
        n,
        threads,
        t0.elapsed().as_secs_f64(),
        n as f64 / t0.elapsed().as_secs_f64()
    );
    let seat_hands = total.hands * 4;
    println!(
        "hands={} wins={} draws={} win_rate={:.2}% draw_rate={:.2}% seat_hands={}",
        total.hands,
        total.wins,
        total.draws,
        pct(total.wins, total.hands),
        pct(total.draws, total.hands),
        seat_hands
    );

    println!("\n[start shanten] 起手向听 → 下叫率 / 和牌率 / 平均净分");
    let labels = ["0向听", "1向听", "2向听", "3向听", "4+向听"];
    for (i, b) in total.start.iter().enumerate() {
        println!(
            "  {}: n={} tenpai_rate={:.2}% win_rate={:.2}% avg_net={:.2}",
            labels[i],
            b.n,
            pct(b.tenpai, b.n),
            pct(b.wins, b.n),
            avg(b.net, b.n)
        );
    }

    println!("\n[wait remaining] 首次下叫听牌剩余张数 → 和牌率 / 平均净分");
    let rem_labels = ["≤3张", "4张", "5-6张", "7-8张", "≥9张"];
    for (i, b) in total.wait_remaining.iter().enumerate() {
        print_result_bucket(rem_labels[i], b);
    }

    println!("\n[wait kinds] 首次下叫听牌种类 → 和牌率 / 平均净分");
    let kind_labels = ["1种", "2种", "3种+"];
    for (i, b) in total.wait_kinds.iter().enumerate() {
        print_result_bucket(kind_labels[i], b);
    }

    println!("\n[tenpai turn] 首次下叫巡目（累计弃牌数） → 和牌率 / 平均净分");
    let turn_labels = ["≤8", "9-14", "15-20", "21-26", "27+"];
    for (i, b) in total.tenpai_turn.iter().enumerate() {
        print_result_bucket(turn_labels[i], b);
    }

    println!("\n[pass] 首次下叫时无豆 / 有豆 → 和牌率 / 点胡率 / 平均净分");
    let pass_labels = ["无豆(无通行证)", "有豆(通行证)"];
    for (i, b) in total.pass.iter().enumerate() {
        println!(
            "  {}: n={} win_rate={:.2}% point_win_rate={:.2}% avg_net={:.2}",
            pass_labels[i],
            b.n,
            pct(b.wins, b.n),
            pct(b.point_wins, b.n),
            avg(b.net, b.n)
        );
    }

    println!("\n[category] 和牌 / 听牌未和 / 未听牌：场均净分与构成");
    let cat_labels = ["和牌", "听牌未和", "未听牌"];
    for (i, c) in total.cat.iter().enumerate() {
        println!(
            "  {}: n={} avg_net={:.2} | 牌型={:.2} 豆={:.2} 鸡={:.2} 查叫={:.2} 罚={:.2}",
            cat_labels[i],
            c.n,
            avg(c.net, c.n),
            avg(c.fan, c.n),
            avg(c.gang, c.n),
            avg(c.chicken, c.n),
            avg(c.chajiao, c.n),
            avg(c.penalty, c.n)
        );
    }

    println!("\n[win method] 点胡 vs 自摸");
    let wm_labels = ["点胡", "自摸"];
    for (i, b) in total.win_method.iter().enumerate() {
        println!(
            "  {}: n={} avg_net={:.2}",
            wm_labels[i],
            b.n,
            avg(b.net, b.n)
        );
    }

    println!("\n[winner fan] 各主番和牌次数 / 和牌者场均净分");
    let mut vf: Vec<_> = total.winner_fan.iter().collect();
    vf.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (id, (cnt, net)) in vf {
        println!(
            "  {}: count={} avg_winner_net={:.2}",
            id,
            cnt,
            avg(*net, *cnt)
        );
    }

    println!("\n[line stats] 鸡 / 豆 / 罚流水频率与金额");
    let mut ls: Vec<_> = total.line_stats.iter().collect();
    ls.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (id, (cnt, amt)) in ls {
        println!(
            "  {}: lines={} total_amount={} avg_amount={:.2}",
            id,
            cnt,
            amt,
            avg(*amt, *cnt)
        );
    }
}
