//! 做牌路线标定与对战工装：让 Bot 真的按目标路线行牌，测出「承诺做牌的达成率与得失」。
//!
//! `route.rs` 里的三张标定表（`COMMIT_RATE` / `NATURAL_RATE` / `COMMIT_EDGE`）全部由本工装产出；
//! 番值表、点胡门槛或行牌逻辑变更后，重跑本工装即可重新标定。
//! 底座为专家口径（`ExpertBot`：全牌池进张 + 防守 + 报听）：速度臂与三家对手都是 ExpertBot，
//! 承诺臂在同样的防守与报听逻辑上只替换弃牌评分为路线口径。
//! - 承诺达成率 = 明确以该路线为目标打牌时做成该牌型的比例；
//! - 自然达成率 = 按最快向听打（不锁死牌型）时该牌型偶然出现的比例；
//! - 承诺溢价 = 同桶下「承诺臂场均净分 − 纯速度臂场均净分」（分/局）。
//!
//! A/B 用「同种子双局互换座位」消除座位偏差：同一副牌打两局，
//! 第一局 A 坐 0/1、B 坐 2/3，第二局互换，比较双方总净分。
//! 自检模式 `ping` 验证承诺平胡与纯速度等价（Δ 必须为 0），用于确认工装本身无偏。
//!
//! 运行：
//! - `cargo run --release -p mahjong-core --example route_commit_stats 200000 probe` — 标定四条路线
//! - `... route_commit_stats 100000 newspeed` — 新逻辑 vs 纯速度
//! - `... route_commit_stats 100000 newold` — 新逻辑 vs 历史番值优先口径
//! - `... route_commit_stats 40000 ping` — 工装自检

use std::collections::BTreeMap;
use std::time::Instant;

use mahjong_core::advisor;
use mahjong_core::bot::{self, Bot, ExpertBot};
use mahjong_core::fan::{ScoreLineKind, WinFlags};
use mahjong_core::hand::HandView;
use mahjong_core::route::{self, RouteKind};
use mahjong_core::rules::{default_ruleset, RuleConfig};
use mahjong_core::settle::Outcome;
use mahjong_core::shanten;
use mahjong_core::state::{self, start_hand, Action, Phase, Seat, TableState};
use mahjong_core::tile::{Tile, TileCounts, KIND_COUNT};
use mahjong_core::ukeire;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Policy {
    /// 纯速度（专家口径底座：ExpertBot）
    Speed,
    /// 承诺按该路线做牌
    Commit(RouteKind),
}

impl Policy {
    fn route(self) -> Option<RouteKind> {
        match self {
            Policy::Speed => None,
            Policy::Commit(r) => Some(r),
        }
    }
}

// ---------------------------------------------------------------- 路线口径的行牌

/// 清一色目标花色：副露必须同色，暗手取该色张数最多者。
fn qing_suit(h: &HandView) -> Option<u8> {
    let mut best: Option<(u8, u16)> = None;
    for suit in 0..3u8 {
        if !h.melds
            .iter()
            .all(|m| m.tile.is_suited() && m.tile.suit_index() == suit)
        {
            continue;
        }
        let c: u16 = (0..9u8)
            .map(|r| h.concealed.count(Tile(suit * 9 + r)) as u16)
            .sum();
        if best.map(|(_, b)| c > b).unwrap_or(true) {
            best = Some((suit, c));
        }
    }
    best.map(|(s, _)| s)
}

/// 该路线专用向听（越大越远；8 = 基本不可行）。
fn route_distance(h: &HandView, target: RouteKind) -> i8 {
    let open = h.meld_count();
    match target {
        RouteKind::PingHu => shanten::shanten(&h.concealed, open),
        RouteKind::QiDui => {
            if open > 0 {
                8
            } else {
                shanten::shanten_seven_pairs(&h.concealed, 0).unwrap_or(8)
            }
        }
        RouteKind::DaDuiZi => shanten::shanten_all_triplets(&h.concealed, open),
        RouteKind::QingYiSe => {
            let Some(suit) = qing_suit(h) else {
                return 8;
            };
            let mut restricted = TileCounts::default();
            let mut off = 0i8;
            for kind in 0..KIND_COUNT as u8 {
                let t = Tile(kind);
                let c = h.concealed.count(t);
                if c == 0 {
                    continue;
                }
                if t.is_suited() && t.suit_index() == suit {
                    for _ in 0..c {
                        restricted.add(t);
                    }
                } else {
                    off += c as i8;
                }
            }
            shanten::shanten_standard(&restricted, open).max(0) + off
        }
    }
}

fn route_ukeire(h: &HandView, target: RouteKind, visible: &TileCounts) -> u16 {
    match target {
        RouteKind::PingHu => ukeire::ukeire(h, visible).total,
        other => advisor::route_ukeire(h, other.rule_id(), visible).total,
    }
}

/// 14 张待打：按路线口径挑弃牌（含防守折价），返回（牌，弃后距离，弃后路线进张）。
fn commit_discard(
    h: &HandView,
    target: RouteKind,
    visible: &TileCounts,
    th: &[bot::OppThreat],
    stage: u8,
    lambda: f32,
) -> Option<(Tile, i8, u16)> {
    let mut min_d = i8::MAX;
    let mut cands: Vec<Tile> = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        if h.concealed.count(t) == 0 {
            continue;
        }
        let mut c = h.concealed;
        c.remove(t);
        let d = route_distance(&HandView::new(c, h.melds.clone()), target);
        if d < min_d {
            min_d = d;
            cands.clear();
            cands.push(t);
        } else if d == min_d {
            cands.push(t);
        }
    }
    let mut best: Option<(Tile, i8, u16)> = None;
    let mut best_score = f32::MIN;
    for t in cands {
        let mut c = h.concealed;
        c.remove(t);
        let after = HandView::new(c, h.melds.clone());
        let uk = route_ukeire(&after, target, visible);
        // 与 ExpertBot 相同的防守折价；路线已听（min_d==0）时进攻优先
        let score = if min_d == 0 {
            uk as f32
        } else {
            uk as f32 - lambda * bot::danger_of(t, th, stage) as f32
        };
        if score > best_score {
            best_score = score;
            best = Some((t, min_d, uk));
        }
    }
    best
}

fn commit_best_shanten(state: &TableState, seat: Seat, target: RouteKind) -> i8 {
    let p = state.player(seat);
    let h = p.hand_view();
    if h.structural_tiles() == 14 {
        commit_discard(&h, target, &h.visible_counts(), &[], 0, 0.0)
            .map(|(_, d, _)| d)
            .unwrap_or(8)
    } else {
        route_distance(&h, target)
    }
}

/// 动作后路线距离的变化（负 = 变近）；无法评估返回 None
fn commit_delta(
    state: &TableState,
    rules: &RuleConfig,
    seat: Seat,
    action: Action,
    target: RouteKind,
) -> Option<i8> {
    let before = commit_best_shanten(state, seat, target);
    let mut sim = state.clone();
    if state::apply_trusted(&mut sim, rules, seat, action).is_err() {
        return None;
    }
    match &sim.phase {
        Phase::Settled => Some(i8::MIN),
        // 补杠引出抢杠窗口：保守放弃
        Phase::Claim(_) => None,
        _ => Some(commit_best_shanten(&sim, seat, target) - before),
    }
}

struct CommitBot {
    target: RouteKind,
}

impl Bot for CommitBot {
    fn choose(&self, state: &TableState, rules: &RuleConfig, seat: Seat) -> Action {
        let legal = state::legal_actions(state, rules, seat);
        if legal.is_empty() {
            return Action::Pass;
        }
        if legal.contains(&Action::Win) {
            return Action::Win;
        }
        match &state.phase {
            Phase::Discard => {
                if state.current != seat {
                    return Action::Pass;
                }
                for a in &legal {
                    // 暗杠 / 补杠：不劣化路线就做（杠同时带来豆与通行证）
                    if matches!(a, Action::GangAn { .. } | Action::GangBu { .. })
                        && commit_delta(state, rules, seat, a.clone(), self.target).map(|d| d <= 0) == Some(true)
                    {
                        return a.clone();
                    }
                }
                let discards: Vec<&Action> = legal
                    .iter()
                    .filter(|a| matches!(a, Action::Discard { .. }))
                    .collect();
                if discards.len() == 1 {
                    return discards[0].clone();
                }
                let p = state.player(seat);
                let h = p.hand_view();
                let visible = bot::table_visible(state, seat);
                // 与 ExpertBot 一致：首巡能报听即报（+10 番与点胡豁免；legal 内已限定首巡）
                if let Some(a) = bot::best_declare(state, rules, seat, &visible, &legal) {
                    return a;
                }
                let stage = bot::stage_of(state);
                let (th, any_ting) = bot::threats(state, seat);
                let lambda = bot::defense_lambda(stage, any_ting);
                if let Some((t, _, _)) = commit_discard(&h, self.target, &visible, &th, stage, lambda) {
                    let act = Action::Discard { tile: t };
                    if legal.contains(&act) {
                        return act;
                    }
                }
                discards.first().map(|a| (*a).clone()).unwrap_or(Action::Pass)
            }
            Phase::Claim(_) => {
                // 七对承诺后不碰（碰即破形）
                if self.target == RouteKind::QiDui {
                    return Action::Pass;
                }
                for a in &legal {
                    let delta = commit_delta(state, rules, seat, a.clone(), self.target);
                    let ok = match a {
                        Action::GangMing { .. } => delta.map(|d| d <= 0) == Some(true),
                        Action::Peng { .. } => delta.map(|d| d < 0) == Some(true),
                        _ => false,
                    };
                    if ok {
                        return a.clone();
                    }
                }
                Action::Pass
            }
            Phase::Settled => Action::Pass,
        }
    }
}

// ---------------------------------------------------------------- 统计

/// (路线, 起手专用向听) → 承诺后的达成情况
#[derive(Default, Clone)]
struct Calib {
    n: u64,
    achieved: u64,
    wins: u64,
    net: i64,
}

impl Calib {
    fn merge(&mut self, o: &Calib) {
        self.n += o.n;
        self.achieved += o.achieved;
        self.wins += o.wins;
        self.net += o.net;
    }
}

/// 对战单边（A/B）累计
#[derive(Default)]
struct Side {
    n: u64,
    wins: u64,
    net: i64,
    /// 承诺大牌的目标数与真做成数
    big: u64,
    big_hits: u64,
}

impl Side {
    fn merge(&mut self, o: &Side) {
        self.n += o.n;
        self.wins += o.wins;
        self.net += o.net;
        self.big += o.big;
        self.big_hits += o.big_hits;
    }
}

#[derive(Default)]
struct Duel {
    name: &'static str,
    a: Side,
    b: Side,
    /// 承诺做牌：(路线, 该路线专用向听, 比最快慢几步) → 结果
    calib: BTreeMap<(&'static str, i8, i8), Calib>,
    /// 同桶的纯速度对照
    calib_speed: BTreeMap<(&'static str, i8, i8), Calib>,
    games: u64,
}

fn achieved_route(sheet: &mahjong_core::fan::ScoreSheet) -> RouteKind {
    sheet
        .lines
        .iter()
        .filter(|l| l.kind == ScoreLineKind::MainFan)
        .max_by_key(|l| l.value)
        .map(|l| match l.id.as_str() {
            "qi_dui" | "long_qi_dui" | "qing_qi_dui" => RouteKind::QiDui,
            "da_dui_zi" | "qing_da_dui" => RouteKind::DaDuiZi,
            "qing_yi_se" => RouteKind::QingYiSe,
            _ => RouteKind::PingHu,
        })
        .unwrap_or(RouteKind::PingHu)
}

fn starting_thirteen(state: &TableState, seat: Seat) -> Vec<Tile> {
    let mut counts = state.player(seat).hand;
    let mut out: Vec<Tile> = Vec::with_capacity(13);
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        while counts.count(t) > 0 && out.len() < 13 {
            counts.remove(t);
            out.push(t);
        }
    }
    out
}

/// 历史基线复刻（仅用于 A/B 对照，产品代码里已删除该实现）：
/// 只要大牌路线不慢于最快向听，就按番值最大优先。
fn old_recommend(options: &[route::RouteOption], best_shanten: i8) -> RouteKind {
    let mut eligible: Vec<&route::RouteOption> = options
        .iter()
        .filter(|o| {
            o.route != RouteKind::PingHu && o.available && o.distance <= best_shanten && o.value > 1
        })
        .collect();
    eligible.sort_by(|a, b| b.value.cmp(&a.value).then(a.distance.cmp(&b.distance)));
    eligible
        .first()
        .map(|o| o.route)
        .unwrap_or(RouteKind::PingHu)
}

/// 打满一局，返回结束后的状态（未结算返回 None）
fn play_out_ref(st: &mut TableState, rules: &RuleConfig, policies: &[Policy; 4]) -> Option<TableState> {
    let speed = ExpertBot::default();
    let bots: Vec<CommitBot> = policies
        .iter()
        .filter_map(|p| p.route())
        .map(|r| CommitBot { target: r })
        .collect();
    let mut guard = 0;
    while st.phase != Phase::Settled && guard < 400 {
        let Some(seat) = st.acting_seat() else { break };
        let idx = policies[..seat.index()]
            .iter()
            .filter(|p| p.route().is_some())
            .count();
        let action = match policies[seat.index()] {
            Policy::Speed => speed.choose(st, rules, seat),
            _ => bots.get(idx).map(|b| b.choose(st, rules, seat)).unwrap_or(Action::Pass),
        };
        if state::apply_trusted(st, rules, seat, action).is_err() {
            break;
        }
        guard += 1;
    }
    if st.settlement.is_some() {
        Some(st.clone())
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    NewOld,
    NewSpeed,
    Probe,
    /// 工装自检：A = 承诺平胡（应与纯速度等价，Δ 接近 0）
    PingPing,
}

/// 起手评估结果
#[derive(Clone, Copy)]
struct Rec {
    new: RouteKind,
    old: RouteKind,
    /// 探针目标：本种子轮到的路线，仅在该座位可行（≤ 最快 + 2 步）时才有值
    probe: Option<RouteKind>,
    probe_dist: i8,
    lag: i8,
}

/// 探针路线：本种子轮到 `want`，若该座位可行（available 且慢 2 步以内）则作为承诺目标
fn probe_route(
    options: &[route::RouteOption],
    best_shanten: i8,
    want: RouteKind,
) -> Option<(RouteKind, i8, i8)> {
    let o = options.iter().find(|o| o.route == want && o.available)?;
    if o.distance > best_shanten + 2 {
        return None;
    }
    Some((want, o.distance, (o.distance - best_shanten).clamp(-2, 2)))
}

fn run(from: u64, to: u64, rules: &'static RuleConfig, mode: Mode) -> Duel {
    let ctx = route::RouteContext {
        has_pass: false,
        wall_remaining: 55,
    };
    let mut d = Duel {
        name: match mode {
            Mode::NewOld => "新 EV vs 旧番值（均按推荐承诺行牌）",
            Mode::NewSpeed => "新 EV 承诺 vs 纯速度",
            Mode::Probe => "激进承诺（番值最高可行路线）vs 纯速度",
            Mode::PingPing => "自检：承诺平胡 vs 纯速度（应接近 0）",
        },
        ..Default::default()
    };
    for seed in from..to {
        // 同一副牌只发一次，供起手评估与后续对局复用
        let deal = start_hand(&rules.id, seed, None, 0);
        let mut recs: Vec<Rec> = Vec::new();
        for i in 0..4usize {
            let seat = Seat(i as u8);
            let hand = HandView::from_concealed(TileCounts::of(&starting_thirteen(&deal, seat)));
            let visible = hand.visible_counts();
            let analysis = advisor::analyze(&hand, WinFlags::default(), rules);
            let options = route::evaluate(
                &hand,
                &visible,
                analysis.shanten.best,
                analysis.ukeire.total,
                &analysis.fan_potential,
                rules,
                &ctx,
            );
            let old = old_recommend(&options, analysis.shanten.best);
            let new = route::recommend(&options).action;
            let want = RouteKind::ALL[(seed % 4) as usize];
            let probe = probe_route(&options, analysis.shanten.best, want);
            recs.push(Rec {
                new,
                old,
                probe: probe.map(|(r, _, _)| r),
                probe_dist: probe.map(|(_, d, _)| d).unwrap_or(8),
                lag: probe.map(|(_, _, l)| l).unwrap_or(0),
            });
        }
        // 双局互换座位
        for swap in 0..2usize {
            let mut st = deal.clone();
            let policies: [Policy; 4] = std::array::from_fn(|i| {
                let r = recs[i];
                let is_a = (i < 2) != (swap == 1);
                if !is_a {
                    return match mode {
                        Mode::NewOld => Policy::Commit(r.old),
                        _ => Policy::Speed,
                    };
                }
                match mode {
                    Mode::NewOld | Mode::NewSpeed => Policy::Commit(r.new),
                    Mode::Probe => match r.probe {
                        Some(x) => Policy::Commit(x),
                        None => Policy::Speed,
                    },
                    Mode::PingPing => Policy::Commit(RouteKind::PingHu),
                }
            });
            let Some(st_final) = play_out_ref(&mut st, rules, &policies) else {
                continue;
            };
            d.games += 1;
            let s = st_final.settlement.as_ref().unwrap();
            let win: Option<(usize, RouteKind)> = match (&s.outcome, s.fan_sheet.as_ref()) {
                (Outcome::Win { winner, .. }, Some(sheet)) => Some((winner.index(), achieved_route(sheet))),
                _ => None,
            };
            for i in 0..4usize {
                let is_a = (i < 2) != (swap == 1);
                let side = if is_a { &mut d.a } else { &mut d.b };
                side.n += 1;
                side.net += s.net[i];
                let got = win.filter(|(w, _)| *w == i).map(|(_, r)| r);
                if got.is_some() {
                    side.wins += 1;
                }
                let target = policies[i].route();
                if let Some(r) = target {
                    if r != RouteKind::PingHu {
                        side.big += 1;
                        if got == Some(r) {
                            side.big_hits += 1;
                        }
                    }
                }
                // 标定桶：探针路线 × 专用向听 × 慢几步；A 臂承诺、B 臂纯速度，同键对照
                let r = recs[i];
                if mode == Mode::Probe {
                    if let Some(kr) = r.probe {
                        let key = (kr.label(), r.probe_dist.min(6), r.lag);
                        let c = if is_a {
                            d.calib.entry(key).or_default()
                        } else {
                            d.calib_speed.entry(key).or_default()
                        };
                        c.n += 1;
                        c.net += s.net[i];
                        if got == Some(kr) {
                            c.achieved += 1;
                        }
                        if got.is_some() {
                            c.wins += 1;
                        }
                    }
                }
            }
        }
    }
    d
}

fn pct(x: u64, n: u64) -> f64 {
    if n == 0 {
        0.0
    } else {
        x as f64 * 100.0 / n as f64
    }
}

fn report(d: &Duel) {
    let per_game_a = d.a.net as f64 / d.games.max(1) as f64;
    let per_game_b = d.b.net as f64 / d.games.max(1) as f64;
    println!("\n=== {} ===", d.name);
    println!("  结算局数（双局互换）：{}", d.games);
    println!(
        "  A：样本 {} 和牌率 {:.2}% 大牌承诺 {} 次做成 {} 次（{:.2}%）场均净分 {:.3}",
        d.a.n,
        pct(d.a.wins, d.a.n),
        d.a.big,
        d.a.big_hits,
        pct(d.a.big_hits, d.a.big),
        per_game_a
    );
    println!(
        "  B：样本 {} 和牌率 {:.2}% 大牌承诺 {} 次做成 {} 次（{:.2}%）场均净分 {:.3}",
        d.b.n,
        pct(d.b.wins, d.b.n),
        d.b.big,
        d.b.big_hits,
        pct(d.b.big_hits, d.b.big),
        per_game_b
    );
    println!("  A 相对 B 场均净分优势：{:+.3}", per_game_a - per_game_b);
    println!("\n  [承诺 vs 纯速度] 按（承诺路线 × 专用向听 × 慢几步）同桶对照：");
    println!(
        "    {:<9}{:>4}{:>5} | {:>7}{:>8}{:>8} | {:>7}{:>8}{:>8} | {:>8}{:>8}",
        "路线", "向听", "慢", "承诺n", "达成", "净分", "速度n", "达成", "净分", "Δ净分", "Δ达成"
    );
    let mut rows: Vec<&(&'static str, i8, i8)> = d.calib.keys().collect();
    rows.sort();
    for key in rows {
        let Some(c) = d.calib.get(key) else { continue };
        if c.n < 40 {
            continue;
        }
        let cr = pct(c.achieved, c.n);
        let cv = c.net as f64 / c.n as f64;
        match d.calib_speed.get(key) {
            Some(x) if x.n >= 40 => {
                let sr = pct(x.achieved, x.n);
                let sv = x.net as f64 / x.n as f64;
                println!(
                    "    {:<9}{:>4}{:>5} | {:>7}{:>7.2}%{:>8.3} | {:>7}{:>7.2}%{:>8.3} | {:>+8.3}{:>7.2}%",
                    key.0, key.1, key.2, c.n, cr, cv, x.n, sr, sv, cv - sv, cr - sr
                );
            }
            _ => println!(
                "    {:<9}{:>4}{:>5} | {:>7}{:>7.2}%{:>8.3} | 无对照",
                key.0, key.1, key.2, c.n, cr, cv
            ),
        }
    }
}

fn main() {
    let rules = default_ruleset();
    let total_hands: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2_000);
    let mode_arg = std::env::args().nth(2).unwrap_or_else(|| "newold".into());
    let mode = match mode_arg.as_str() {
        "newspeed" => Mode::NewSpeed,
        "probe" => Mode::Probe,
        "ping" => Mode::PingPing,
        _ => Mode::NewOld,
    };
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8);
    let chunk = (total_hands + threads as u64 - 1) / threads as u64;
    let t0 = Instant::now();
    let mut total = Duel::default();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads as u64)
            .map(|i| {
                let start = i * chunk;
                let end = (start + chunk).min(total_hands);
                scope.spawn(move || run(start, end, rules, mode))
            })
            .collect();
        for h in handles {
            let mut d = h.join().expect("thread panicked");
            d.name = total.name;
            total.a.merge(&d.a);
            total.b.merge(&d.b);
            total.games += d.games;
            for (k, v) in d.calib {
                total.calib.entry(k).or_default().merge(&v);
            }
            for (k, v) in d.calib_speed {
                total.calib_speed.entry(k).or_default().merge(&v);
            }
        }
    });
    // 名称在合并时丢失，这里重建
    total.name = match mode {
        Mode::NewOld => "新 EV vs 旧番值（均按推荐承诺行牌）",
        Mode::NewSpeed => "新 EV 承诺 vs 纯速度",
        Mode::Probe => "激进承诺（番值最高可行路线）vs 纯速度",
        Mode::PingPing => "自检：承诺平胡 vs 纯速度（应接近 0）",
    };
    println!(
        "样本：{} 起手种子 × 2 局（互换座位），用时 {:.1}s",
        total_hands,
        t0.elapsed().as_secs_f64()
    );
    if total.games == 0 {
        println!("无结算样本，请增大数据量");
        return;
    }
    report(&total);
}
