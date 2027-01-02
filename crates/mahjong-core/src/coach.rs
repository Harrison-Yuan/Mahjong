//! 对局实时教练：只读当前牌桌状态，给出可解释的行动建议与和牌率参考。
//!
//! 设计原则：
//! - 先用 `read::read_table` 依据公开牌面（牌河 / 副露 / 报听 / 巡目）推断对手牌型与每张牌危险度；
//! - 决策逻辑复用 `advisor::analyze_with_risk`（向听严格优先，同向听比进张 / 复合形 / 番型 / 鸡牌 / 危险度）；
//! - 和牌率使用 10 万局实测数据校准的透明估算，并明确标注为“参考”；
//! - 不修改状态、不参与规则判定。

use crate::advisor::{self, danger_level};
use crate::fan::WinFlags;
use crate::read::{self, TableRead};
use crate::route::{self, RouteKind};
use crate::rules::RuleConfig;
use crate::shanten;
use crate::shape;
use crate::state::{apply, legal_actions, Action, ClaimKind, Phase, Seat, TableState};
use crate::tenpai;
use crate::tile::{Tile, TileCounts, KIND_COUNT};
use crate::variant;

#[derive(Clone, Debug)]
pub struct CoachMove {
    pub tile: Tile,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    pub is_best: bool,
    pub win_chance_pct: u8,
    pub reasons: Vec<String>,
    pub tenpai_waits: Vec<(Tile, u8)>,
    /// 放铳危险度 0..=100（依据牌桌公开信息动态计算）
    pub danger_score: u8,
    pub danger_label: &'static str,
    /// 约束采样放铳概率 0..=100（打这张牌被任意一家和牌的概率）
    pub deal_in_pct: u8,
}

#[derive(Clone, Debug)]
pub struct WinChance {
    pub pct: u8,
    pub label: &'static str,
    pub basis: String,
}

/// 一个有效进张的推断结果。
#[derive(Clone, Debug)]
pub struct CoachDraw {
    pub tile: Tile,
    /// 牌墙理论剩余枚数
    pub remaining: u8,
    /// 下一次自己摸到它的概率（remaining / 牌墙）
    pub hit_pct: u8,
    /// 到本局还能摸到至少一张的概率
    pub arrive_pct: u8,
    /// 等什么 / 摸到后进化成什么
    pub why: String,
    /// 是否是和牌张（已听牌时）
    pub is_win: bool,
}

/// 一条做牌路线的完成概率推断。
#[derive(Clone, Debug)]
pub struct CoachRouteChance {
    pub route_id: String,
    pub label: String,
    pub fan: u32,
    /// 该路线专用向听（还差几步）
    pub distance: i8,
    pub ukeire_total: u16,
    /// 承诺按该路线做的成功概率（标定值）
    pub arrive_pct: u8,
    /// 不改动打法、顺其自然时该牌型的出现率
    pub natural_pct: u8,
    /// 相对按最快向听打的期望净分差（分/局，实测标定）
    pub edge: f32,
    pub basis: String,
}

#[derive(Clone, Debug)]
pub struct CoachAdvice {
    /// "win" | "discard" | "gang" | "peng" | "pass"
    pub action: &'static str,
    pub headline: String,
    pub reasons: Vec<String>,
    pub recommended_tiles: Vec<Tile>,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    pub tenpai_waits: Vec<(Tile, u8)>,
    pub win_chance_pct: u8,
    pub win_chance_label: &'static str,
    pub win_chance_basis: String,
    pub moves: Vec<CoachMove>,
    pub gate_hint: Option<String>,
    pub chicken_hint: Option<String>,
    pub route_hint: Option<String>,
    /// 防守提示：谁最危险、在做什么、为什么推荐这张牌
    pub defense_hint: Option<String>,
    /// 当前手上的复合形与保留建议
    pub shape_notes: Vec<String>,
    /// 推荐打牌后应等的进张（按还能摸到的概率排序）
    pub effective_draws: Vec<CoachDraw>,
    /// 改良牌：摸到后不降向听、但能把形状/进张变好（一层前瞻）
    pub improvement_draws: Vec<CoachDraw>,
    /// 各做牌路线的完成概率与依据
    pub route_chances: Vec<CoachRouteChance>,
    /// 本局最该记忆的牌桌信息（低负担清单）
    pub memory: Vec<crate::read::MemoryItem>,
    pub memory_summary: String,
}

/// 到本局自己还能摸的牌数（四人轮流，牌墙剩余按 1/4 折算，保守取整）。
fn own_draws_left(wall_remaining: usize) -> usize {
    (wall_remaining / 4).max(1)
}

/// 在 D 次自己摸牌内、从 W 张牌墙中至少摸到 1 张 R 张目标牌的概率（不放回精确式）。
fn arrive_probability(remaining: u8, wall_remaining: usize, draws: usize) -> f32 {
    let r = remaining as f32;
    let w = wall_remaining as f32;
    if r <= 0.0 || w <= 0.0 || draws == 0 {
        return 0.0;
    }
    // 目标牌数 ≥ 牌墙：接下来必然摸到
    if r >= w {
        return 1.0;
    }
    // P = 1 - C(W-R, D) / C(W, D)，逐因子累乘避免大数
    let d = draws.min(wall_remaining);
    let mut miss = 1.0f32;
    for i in 0..d {
        let num = w - r - i as f32;
        let den = w - i as f32;
        if den <= 0.0 {
            break;
        }
        miss *= (num / den).max(0.0);
    }
    (1.0 - miss).clamp(0.0, 1.0)
}

/// 由推荐打法后的进张集合生成“该等什么进张”的推断列表。
fn effective_draws(
    after: &crate::hand::HandView,
    ukeire: &crate::ukeire::Ukeire,
    tenpai: &[crate::tenpai::Wait],
    wall_remaining: usize,
) -> Vec<CoachDraw> {
    let dec = shanten::standard_decomposition(&after.concealed, after.meld_count());
    let draws = own_draws_left(wall_remaining);
    let is_tenpai = !tenpai.is_empty();
    let mut out: Vec<CoachDraw> = ukeire
        .tiles
        .iter()
        .map(|u| {
            let hit = (u.remaining as f32 * 100.0 / wall_remaining.max(1) as f32).round() as u8;
            let arrive = (arrive_probability(u.remaining, wall_remaining, draws) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
            let why = if is_tenpai {
                match tenpai.iter().find(|w| w.tile == u.tile) {
                    Some(w) => format!(
                        "和牌张：点胡 {} 番 / 自摸 {} 番",
                        w.by_discard.fan_total, w.by_self_draw.fan_total
                    ),
                    None => "和牌张".to_string(),
                }
            } else if let Some(group) = dec
                .taatsu
                .iter()
                .find(|g| shanten::group_waits(g).contains(&u.tile))
            {
                let kind = shanten::taatsu_label(group);
                let txt: String = group
                    .iter()
                    .map(|t| t.label())
                    .collect::<Vec<_>>()
                    .join("");
                format!("补 {}（{}）成面子", txt, kind)
            } else if let Some(pair) = &dec.pair {
                if shanten::group_waits(pair).contains(&u.tile) {
                    format!("摸成 {} 刻子", pair[0].label())
                } else {
                    "新靠张：增加搭子或换更好进张".to_string()
                }
            } else {
                "新靠张：增加搭子或换更好进张".to_string()
            };
            CoachDraw {
                tile: u.tile,
                remaining: u.remaining,
                hit_pct: hit,
                arrive_pct: arrive,
                why,
                is_win: is_tenpai,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.is_win
            .cmp(&a.is_win)
            .then(b.arrive_pct.cmp(&a.arrive_pct))
            .then(purpose_rank(&b.why).cmp(&purpose_rank(&a.why)))
            .then(b.remaining.cmp(&a.remaining))
            .then(a.tile.cmp(&b.tile))
    });
    out.truncate(6);
    out
}

/// 把一层前瞻得到的改良牌转成教练展示项（按还能摸到的概率折算）。
fn improvement_draws_from(
    improvements: &[crate::lookahead::ImprovementTile],
    wall_remaining: usize,
) -> Vec<CoachDraw> {
    let draws = own_draws_left(wall_remaining);
    improvements
        .iter()
        .take(4)
        .map(|im| {
            let hit =
                (im.remaining as f32 * 100.0 / wall_remaining.max(1) as f32).round() as u8;
            let arrive = (arrive_probability(im.remaining, wall_remaining, draws) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
            CoachDraw {
                tile: im.tile,
                remaining: im.remaining,
                hit_pct: hit,
                arrive_pct: arrive,
                why: format!(
                    "改良牌：摸到后不降向听，换打一张可把进张提到 {} 张",
                    im.ukeire_after
                ),
                is_win: false,
            }
        })
        .collect()
}

/// 同为可等进张时，优先展示“能把手上现成搭子 / 对子补成面子”的牌，其次才是新靠张。
fn purpose_rank(why: &str) -> u8 {
    if why.starts_with("和牌张") {
        3
    } else if why.starts_with("补 ") {
        2
    } else if why.starts_with("摸成") {
        1
    } else {
        0
    }
}

/// 做牌路线视图：统一调用 `route` 模块（唯一实现），产出「路线一句话结论 + 各路线概率」。
///
/// 关键区分：`target` 是这手牌该瞄准的牌型，`action` 是要不要为它牺牲速度/防守。
/// 两者的差值来自自对弈实测的承诺溢价，而不是番值大小。
fn route_view(
    hand: &crate::hand::HandView,
    visible: &TileCounts,
    best_shanten: i8,
    fastest_ukeire: u16,
    potentials: &[advisor::FanPotential],
    rules: &RuleConfig,
    ctx: &route::RouteContext,
) -> (Option<String>, Vec<CoachRouteChance>) {
    let options = route::evaluate(
        hand,
        visible,
        best_shanten,
        fastest_ukeire,
        potentials,
        rules,
        ctx,
    );
    let advice = route::recommend(&options);
    let of = |r: RouteKind| options.iter().find(|o| o.route == r);

    let hint = match (advice.target, advice.action) {
        (RouteKind::PingHu, RouteKind::PingHu) => Some(format!(
            "默认平胡速攻：最快 {} 向听，没有实测值得改做的大牌路线",
            best_shanten
        )),
        (target, action) if target == action => {
            let o = of(action).expect("route option exists");
            Some(format!(
                "建议改做{}：概率与溢价见下方路线表",
                o.route.label()
            ))
        }
        (target, _) => {
            let o = of(target).expect("route option exists");
            Some(format!(
                "目标{}，但不要为它锁死牌型：仍按最快向听打（依据见下方路线表）",
                o.route.label()
            ))
        }
    };

    let mut out: Vec<CoachRouteChance> = options
        .iter()
        .filter(|o| o.available)
        .map(|o| {
            let basis = if o.route == RouteKind::PingHu {
                format!(
                    "最快 {} 向听、进张 {} 张、牌墙剩 {} 张 → 和牌率约 {}%；{}",
                    o.distance, o.ukeire_total, ctx.wall_remaining, o.arrive_pct, o.note
                )
            } else if o.edge >= route::COMMIT_MARGIN {
                format!(
                    "承诺做约 {}%，顺其自然只有 {}% → 每局多赚 {:.1} 分，值得改做；{}",
                    o.arrive_pct, o.natural_pct, o.edge, o.note
                )
            } else {
                format!(
                    "承诺做约 {}%，但顺其自然已有 {}% → 锁死它每局要亏 {:.1} 分，不值得改做；{}",
                    o.arrive_pct, o.natural_pct, o.edge.abs(), o.note
                )
            };
            CoachRouteChance {
                route_id: o.route.rule_id().to_string(),
                label: o.route.label().to_string(),
                fan: o.value,
                distance: o.distance,
                ukeire_total: o.ukeire_total,
                arrive_pct: o.arrive_pct,
                natural_pct: o.natural_pct,
                edge: o.edge,
                basis,
            }
        })
        .collect();
    // 排序：建议打法 → 目标牌型 → 其余按概率
    let rank = |c: &CoachRouteChance| {
        if c.route_id == advice.action.rule_id() {
            0
        } else if c.route_id == advice.target.rule_id() {
            1
        } else {
            2
        }
    };
    out.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then(b.arrive_pct.cmp(&a.arrive_pct))
            .then(b.fan.cmp(&a.fan))
    });
    out.truncate(4);
    (hint, out)
}

/// 和牌率参考估算（基于 10 万局首次下叫 / 起手向听实测数据）。
pub fn estimate_win_chance(
    shanten_after: i8,
    ukeire_total: u16,
    wait_remaining: Option<u16>,
    discards_total: u32,
    wall_remaining: usize,
) -> WinChance {
    if shanten_after <= 0 {
        let rem = wait_remaining.unwrap_or(4);
        let (base, band): (f32, &str) = if rem <= 4 {
            (31.5, "≤4 张")
        } else if rem <= 8 {
            (37.4, "5–8 张")
        } else {
            (50.4, "≥9 张")
        };
        let (turn_factor, turn_label): (f32, &str) = if discards_total <= 8 {
            (1.44, "前期")
        } else if discards_total <= 14 {
            (1.29, "早中盘")
        } else if discards_total <= 20 {
            (1.13, "中盘")
        } else if discards_total <= 26 {
            (0.97, "中后盘")
        } else {
            (0.74, "后期")
        };
        let pct = (base * turn_factor).clamp(5.0, 75.0);
        let label = if pct >= 45.0 {
            "较高"
        } else if pct >= 28.0 {
            "中等"
        } else {
            "偏低"
        };
        WinChance {
            pct: pct.round() as u8,
            label,
            basis: format!(
                "参考 10 万局首次下叫实测：听 {} 张约 {}%（{}），按{}校正后约 {:.0}%",
                rem, base, band, turn_label, pct
            ),
        }
    } else {
        let base = match shanten_after {
            1 => 37.6,
            2 => 27.1,
            3 => 20.0,
            _ => 15.8,
        };
        let wall_factor = (wall_remaining as f32 / 56.0).clamp(0.35, 1.0);
        let uk_factor = if ukeire_total > 0 {
            ((ukeire_total as f32) / 32.0).clamp(0.8, 1.2)
        } else {
            1.0
        };
        let pct = (base * wall_factor * uk_factor).clamp(3.0, 70.0);
        let label = if pct >= 28.0 {
            "中等"
        } else if pct >= 15.0 {
            "偏低"
        } else {
            "很低"
        };
        WinChance {
            pct: pct.round() as u8,
            label,
            basis: format!(
                "参考 10 万局起手同向听平均和牌率 {:.1}%，按剩余牌墙 {} 张、进张 {} 张折算约 {:.0}%",
                base, wall_remaining, ukeire_total, pct
            ),
        }
    }
}

/// 牌桌可见牌：己方暗手 + 全部牌河 + 全部副露（扣除牌河与副露重复计算的被认领弃牌）。
fn table_visible(state: &TableState, viewer: Seat) -> TileCounts {
    read::table_visible(state, viewer)
}

fn human_flags(state: &TableState, seat: Seat) -> WinFlags {
    let p = state.player(seat);
    WinFlags {
        has_pass: p.has_pass,
        declared_ting: p.declared_ting,
        lian_zhuang: state.lian_zhuang,
        ..Default::default()
    }
}

/// 当前暗手里的复合形与保留建议。
fn hand_shape_notes(state: &TableState) -> Vec<String> {
    let seat = state.acting_seat().unwrap_or(state.current);
    let mut tiles: Vec<Tile> = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        for _ in 0..state.player(seat).hand.count(t) {
            tiles.push(t);
        }
    }
    shape::detect_hand_shapes(&tiles)
        .into_iter()
        .map(|g| g.note)
        .collect()
}

/// 防守提示：现在什么阶段、谁最危险（含座位权重）、推荐打牌的危险度与更保守的选择。
fn defense_hint(read: &TableRead, best_tile: Option<Tile>, candidates: &[Tile]) -> Option<String> {
    // 座位压力参与排序：同样 60 分，下家比上家更该先防
    let top = read
        .opponents
        .iter()
        .max_by_key(|o| (o.tenpai_score as f32 * o.pressure) as i64)?;
    let big_route = top
        .routes
        .iter()
        .find(|r| r.route_id != "ping_hu" && r.confidence >= 55);
    if top.tenpai_score < 55 && big_route.is_none() {
        return None;
    }
    let seat_note = match top.name.as_str() {
        "下家" => "下家紧接着摸你打出的下一张，给他的生张代价最高（防守权重 1.15）",
        "上家" => "上家要等一整圈才摸牌（权重 0.9），不必为他放弃自己的好形",
        _ => "对家权重居中（1.0）",
    };
    let mut parts = vec![
        format!("{}（{}）：{}{}", read.stage_label, crate::phase::Stage::of_progress(read.stage).wall_note(), top.name, top.tenpai_label),
        seat_note.to_string(),
    ];
    if let Some(r) = top.routes.first() {
        if r.route_id != "ping_hu" && r.confidence >= 55 {
            parts.push(format!("疑似{}（{}%）", r.label, r.confidence));
        }
    }
    if let Some(t) = best_tile {
        let d = read.danger_of(t);
        parts.push(format!(
            "推荐打的 {} 危险度 {}/100（{}）",
            t.label(),
            d.score,
            d.label
        ));
        if let Some(safe) = candidates.iter().min_by_key(|&&c| read.danger_of(c).score) {
            let sd = read.danger_of(*safe);
            if sd.score + 15 <= d.score {
                parts.push(format!(
                    "想更保守可改打 {}（危险度 {}，熟张优先）",
                    safe.label(),
                    sd.score
                ));
            }
        }
    }
    Some(parts.join("；"))
}

fn win_advice(state: &TableState, rules: &RuleConfig, seat: Seat, read: &TableRead) -> CoachAdvice {
    let decision = crate::decision::decide_win(state, rules, seat);
    let mem = read::memory_focus(read);
    if !decision.take {
        // 拿分不如继续：给出「过」的建议与完整期望对比
        let p = state.player(seat);
        let hand = p.hand_view();
        let visible = hand.visible_counts();
        let flags = WinFlags {
            has_pass: p.has_pass,
            declared_ting: p.declared_ting,
            ..Default::default()
        };
        let waits: Vec<(Tile, u8)> = tenpai::waits(&hand, &visible, flags, rules)
            .into_iter()
            .map(|w| (w.tile, w.remaining))
            .collect();
        return CoachAdvice {
            action: "pass",
            headline: format!(
                "建议放过这口：现在胡 ≈ {:+.1} 分 < 继续打 ≈ {:+.1} 分",
                decision.win_ev, decision.hold_ev
            ),
            reasons: decision.reasons.clone(),
            recommended_tiles: Vec::new(),
            shanten_after: 0,
            ukeire_total: waits.iter().map(|w| w.1 as u16).sum(),
            tenpai_waits: waits,
            win_chance_pct: (decision.p_self_draw * 100.0).round() as u8,
            win_chance_label: "过牌后自摸概率",
            win_chance_basis: "放过点胡后仅剩自摸一条路，期望已含流局查叫与对手先和风险".to_string(),
            moves: Vec::new(),
            gate_hint: None,
            chicken_hint: None,
            route_hint: None,
            defense_hint: defense_hint(read, None, &[]),
            shape_notes: hand_shape_notes(state),
            effective_draws: Vec::new(),
            improvement_draws: Vec::new(),
            route_chances: Vec::new(),
            memory: mem.items,
            memory_summary: mem.summary,
        };
    }
    let (label, mut reasons) = match &state.phase {
        Phase::Claim(w) => {
            if w.kind == ClaimKind::RobKong {
                (
                    "抢杠胡",
                    vec![
                        "抢杠胡：直接和牌，收益最高".to_string(),
                        "10 万局实测：能胡不贪大牌，直接和牌的平均收益最稳".to_string(),
                    ],
                )
            } else {
                (
                    "点胡",
                    vec![
                        "点胡：直接和牌".to_string(),
                        "能胡就胡，避免放过机会后对手先和".to_string(),
                    ],
                )
            }
        }
        _ => (
            "自摸",
            vec![
                "自摸：直接和牌".to_string(),
                "自摸场均收益高于点胡（+29.5 vs +16.8）".to_string(),
            ],
        ),
    };
    reasons.push(format!(
        "EV 校验：现在胡 ≈ {:+.1} 分 ≥ 过牌继续 ≈ {:+.1} 分（流局保听 {:+.1}、对手先和概率 {:.0}%）",
        decision.win_ev,
        decision.hold_ev,
        decision.draw_net,
        (decision.p_other_win * 100.0).round()
    ));
    CoachAdvice {
        action: "win",
        headline: format!("{}！直接和牌", label),
        reasons,
        recommended_tiles: Vec::new(),
        shanten_after: -1,
        ukeire_total: 0,
        tenpai_waits: Vec::new(),
        win_chance_pct: 100,
        win_chance_label: "已可和牌",
        win_chance_basis: "当前动作即可和牌".to_string(),
        moves: Vec::new(),
        gate_hint: None,
        chicken_hint: None,
        route_hint: None,
        defense_hint: defense_hint(read, None, &[]),
        shape_notes: hand_shape_notes(state),
        effective_draws: Vec::new(),
        improvement_draws: Vec::new(),
        route_chances: Vec::new(),
        memory: mem.items,
        memory_summary: mem.summary,
    }
}

/// 模拟一个主动动作（暗杠 / 补杠）后的手牌最优向听与进张。
fn simulate_action_value(
    state: &TableState,
    rules: &RuleConfig,
    seat: Seat,
    action: Action,
    flags: WinFlags,
) -> Option<(i8, u16)> {
    let mut sim = state.clone();
    apply(&mut sim, rules, seat, action).ok()?;
    if sim.phase == Phase::Settled {
        return None;
    }
    if sim.phase != Phase::Discard || sim.current != seat {
        return None;
    }
    let visible = table_visible(&sim, seat);
    let hand = sim.player(seat).hand_view();
    let analysis = advisor::analyze_with_visible(&hand, flags, rules, &visible);
    if hand.structural_tiles() == 14 {
        let best = analysis.discard_advice.first()?;
        Some((best.shanten_after, best.ukeire.total))
    } else if hand.structural_tiles() == 13 {
        Some((analysis.shanten.best, analysis.ukeire.total))
    } else {
        None
    }
}

fn gate_and_chicken_hints(
    state: &TableState,
    seat: Seat,
    best_waits: &[(Tile, u8)],
    best_tenpai: &[crate::tenpai::Wait],
    best_shanten_after: i8,
    chicken_notes: &[String],
) -> (Option<String>, Option<String>) {
    let p = state.player(seat);
    let rules = state.rules();
    let profile = variant::profile_for_ruleset(&state.ruleset_id)
        .unwrap_or_else(variant::current_profile);
    let big_list = ["da_dui_zi", "dan_diao", "qi_dui"]
        .iter()
        .filter_map(|id| rules.main_fan(id).map(|f| format!("{}({})", f.name, f.value)))
        .collect::<Vec<_>>()
        .join(" / ");
    let pass_channel = if rules.gang.grants_pass {
        "做杠拿通行证"
    } else {
        "把番数做够"
    };
    let gate_hint = if !rules.win_gate.pass_required_for_low_fan {
        None
    } else if p.has_pass {
        if rules.has_chicken() {
            Some("有通行证（豆）：任意番型都可以点胡，可放心下叫".to_string())
        } else {
            Some("已满足豁免条件：任意番型都可以点胡，可放心下叫".to_string())
        }
    } else if p.declared_ting {
        Some("已报听：报听后点胡不受门槛限制（仍受番种门槛约束）".to_string())
    } else if !best_tenpai.is_empty() {
        let can_point = best_tenpai
            .iter()
            .any(|w| w.by_discard.can_win_by_discard);
        if can_point {
            Some("当前听牌番数满足点胡门槛，无通行证也可点胡".to_string())
        } else {
            Some(format!(
                "无通行证：当前听 {} 番不够点胡门槛（需 ≥{} 番），听牌只能自摸；建议{}或做 ≥{} 番牌型（{}）",
                best_tenpai
                    .first()
                    .map(|w| w.by_discard.fan_total)
                    .unwrap_or(1),
                rules.win_gate.min_fan_by_discard,
                pass_channel,
                rules.win_gate.min_fan_by_discard,
                big_list
            ))
        }
    } else if best_shanten_after <= 2 {
        Some(format!(
            "无通行证：平胡只能自摸，点胡需 ≥{} 番；{}，或做 {} 等大番型",
            rules.win_gate.min_fan_by_discard, pass_channel, big_list
        ))
    } else {
        None
    };
    let _ = best_waits;
    let chicken_hint = if profile.has_chicken() && !chicken_notes.is_empty() {
        Some(chicken_notes.join("；"))
    } else {
        None
    };
    (gate_hint, chicken_hint)
}

fn discard_advice(
    state: &TableState,
    seat: Seat,
    rules: &RuleConfig,
    read: &TableRead,
) -> Option<CoachAdvice> {
    let p = state.player(seat);
    let flags = human_flags(state, seat);
    let visible = table_visible(state, seat);
    let hand = p.hand_view();
    let analysis =
        advisor::analyze_with_risk(&hand, flags, rules, &visible, Some(&read.risk_context()));
    let best = analysis.discard_advice.first()?.clone();
    let wait_total: u16 = best.tenpai.iter().map(|w| w.remaining as u16).sum();
    let best_waits: Vec<(Tile, u8)> = best
        .tenpai
        .iter()
        .map(|w| (w.tile, w.remaining))
        .collect();
    let win = estimate_win_chance(
        best.shanten_after,
        best.ukeire.total,
        if best.shanten_after <= 0 {
            Some(if wait_total > 0 {
                wait_total
            } else {
                best.ukeire.total
            })
        } else {
            None
        },
        state.discards_total,
        state.wall_remaining(),
    );

    // 暗杠 / 补杠机会：不劣化向听就提示
    let mut self_gang_note: Option<String> = None;
    for action in legal_actions(state, rules, seat) {
        if let Action::GangAn { tile } | Action::GangBu { tile } = action {
            if let Some((sh, uk)) =
                simulate_action_value(state, rules, seat, action.clone(), flags)
            {
                if sh <= best.shanten_after {
                    let label = if matches!(action, Action::GangAn { .. }) {
                        "暗杠"
                    } else {
                        "补杠"
                    };
                    self_gang_note = Some(if rules.gang.grants_pass {
                        format!(
                            "可以{} {}：杠后仍为 {} 向听、进张约 {} 张，且立即获得通行证（豆）与杠分",
                            label,
                            tile.label(),
                            sh,
                            uk
                        )
                    } else {
                        format!(
                            "可以{} {}：杠后仍为 {} 向听、进张约 {} 张，并获得杠分",
                            label,
                            tile.label(),
                            sh,
                            uk
                        )
                    });
                    break;
                }
            }
        }
    }

    let mut reasons: Vec<String> = best.reasons.iter().map(|r| r.text.clone()).collect();
    if let Some(note) = &self_gang_note {
        reasons.push(note.clone());
    }

    let headline = if best.shanten_after <= 0 {
        format!("推荐打 {}（直接听牌）", best.tile.label())
    } else {
        format!("推荐打 {}", best.tile.label())
    };

    let moves: Vec<CoachMove> = analysis
        .discard_advice
        .iter()
        .take(4)
        .map(|c| {
            let waits_total: u16 = c.tenpai.iter().map(|w| w.remaining as u16).sum();
            let wc = estimate_win_chance(
                c.shanten_after,
                c.ukeire.total,
                if c.shanten_after <= 0 {
                    Some(if waits_total > 0 {
                        waits_total
                    } else {
                        c.ukeire.total
                    })
                } else {
                    None
                },
                state.discards_total,
                state.wall_remaining(),
            );
            let score = c.danger.as_ref().map(|(s, _)| *s).unwrap_or(0);
            CoachMove {
                tile: c.tile,
                shanten_after: c.shanten_after,
                ukeire_total: c.ukeire.total,
                is_best: c.tile == best.tile,
                win_chance_pct: wc.pct,
                reasons: c.reasons.iter().map(|r| r.text.clone()).collect(),
                tenpai_waits: c
                    .tenpai
                    .iter()
                    .map(|w| (w.tile, w.remaining))
                    .collect(),
                danger_score: score,
                danger_label: danger_level(score),
                deal_in_pct: read.danger_of(c.tile).deal_in_pct,
            }
        })
        .collect();

    let rctx = route::RouteContext {
        has_pass: p.has_pass,
        wall_remaining: state.wall_remaining(),
    };
    let (route_hint, routes) = route_view(
        &hand,
        &visible,
        best.shanten_after,
        best.ukeire.total,
        &analysis.fan_potential,
        rules,
        &rctx,
    );

    let (gate_hint, chicken_hint) = gate_and_chicken_hints(
        state,
        seat,
        &best_waits,
        &best.tenpai,
        best.shanten_after,
        &analysis.chicken.notes,
    );

    let mut after_counts = hand.concealed;
    after_counts.remove(best.tile);
    let after_hand = crate::hand::HandView::new(after_counts, hand.melds.clone());
    let draws =
        effective_draws(&after_hand, &best.ukeire, &best.tenpai, state.wall_remaining());
    let improvement_draws =
        improvement_draws_from(&best.improvement, state.wall_remaining());
    let mem = read::memory_focus(read);

    Some(CoachAdvice {
        action: "discard",
        headline,
        reasons,
        recommended_tiles: vec![best.tile],
        shanten_after: best.shanten_after,
        ukeire_total: best.ukeire.total,
        tenpai_waits: best_waits,
        win_chance_pct: win.pct,
        win_chance_label: win.label,
        win_chance_basis: win.basis,
        moves,
        gate_hint,
        chicken_hint,
        route_hint,
        defense_hint: defense_hint(
            read,
            Some(best.tile),
            &analysis.discard_advice.iter().map(|c| c.tile).collect::<Vec<_>>(),
        ),
        shape_notes: hand_shape_notes(state),
        effective_draws: draws,
        improvement_draws,
        route_chances: routes,
        memory: mem.items,
        memory_summary: mem.summary,
    })
}

fn claim_advice(
    state: &TableState,
    seat: Seat,
    rules: &RuleConfig,
    read: &TableRead,
) -> Option<CoachAdvice> {
    let p = state.player(seat);
    let flags = human_flags(state, seat);
    let visible = table_visible(state, seat);
    let hand = p.hand_view();
    let base_analysis =
        advisor::analyze_with_risk(&hand, flags, rules, &visible, Some(&read.risk_context()));
    let base_shanten = base_analysis.shanten.best;
    let base_uk = base_analysis.ukeire.total;
    let base_win = estimate_win_chance(
        base_shanten,
        base_uk,
        if base_shanten <= 0 {
            Some(
                base_analysis
                    .tenpai
                    .iter()
                    .map(|w| w.remaining as u16)
                    .sum(),
            )
        } else {
            None
        },
        state.discards_total,
        state.wall_remaining(),
    );
    let mem = read::memory_focus(read);
    let draws = effective_draws(
        &hand,
        &base_analysis.ukeire,
        &base_analysis.tenpai,
        state.wall_remaining(),
    );
    let rctx = route::RouteContext {
        has_pass: p.has_pass,
        wall_remaining: state.wall_remaining(),
    };
    let (route_hint, routes) = route_view(
        &hand,
        &visible,
        base_shanten,
        base_uk,
        &base_analysis.fan_potential,
        rules,
        &rctx,
    );

    let legal = legal_actions(state, rules, seat);
    let mut best: Option<(Action, &'static str, String, i8, u16)> = None; // 动作、key、说明、向听、进张

    for action in legal {
        let (key, label) = match &action {
            Action::GangMing { tile } => ("gang", format!("点杠 {}", tile.label())),
            Action::GangAn { tile } => ("gang", format!("暗杠 {}", tile.label())),
            Action::GangBu { tile } => ("gang", format!("补杠 {}", tile.label())),
            Action::Peng { tile } => ("peng", format!("碰 {}", tile.label())),
            _ => continue,
        };
        // 补杠会打开抢杠窗口，保守处理
        if matches!(action, Action::GangBu { .. }) {
            continue;
        }
        let Some((sh, uk)) = simulate_action_value(state, rules, seat, action.clone(), flags)
        else {
            continue;
        };
        let worthwhile = match key {
            "gang" => sh <= base_shanten,
            "peng" => sh < base_shanten || (sh == base_shanten && uk >= base_uk + 8),
            _ => false,
        };
        if !worthwhile {
            continue;
        }
        let better = match &best {
            None => true,
            Some((_, bkey, _, bsh, buk)) => {
                (sh, -(uk as i32)) < (*bsh, -(*buk as i32))
                    || ((sh == *bsh) && uk == *buk && key == "gang" && *bkey != "gang")
            }
        };
        if better {
            let note = if key == "gang" {
                if rules.gang.grants_pass {
                    format!(
                        "{} 后手牌最优 {} 向听、进张约 {} 张，且获得通行证（豆）与杠分（点豆 {} / 闷豆 {} / 转弯豆 {} 倍）",
                        label,
                        sh,
                        uk,
                        rules.gang.dian_dou,
                        rules.gang.men_dou,
                        rules.gang.zhuanwan_dou
                    )
                } else {
                    format!(
                        "{} 后手牌最优 {} 向听、进张约 {} 张，并获得杠分（点豆 {} / 闷豆 {} / 转弯豆 {} 倍）",
                        label,
                        sh,
                        uk,
                        rules.gang.dian_dou,
                        rules.gang.men_dou,
                        rules.gang.zhuanwan_dou
                    )
                }
            } else {
                format!(
                    "{} 后手牌最优 {} 向听、进张约 {} 张（不碰时 {} 向听、约 {} 张）",
                    label, sh, uk, base_shanten, base_uk
                )
            };
            best = Some((action, key, note, sh, uk));
        }
    }

    if let Some((action, key, note, sh, uk)) = best {
        let wc = estimate_win_chance(sh, uk, None, state.discards_total, state.wall_remaining());
        let headline = if key == "gang" {
            format!(
                "建议{}（{}）",
                if note.starts_with("点杠") {
                    "点杠"
                } else {
                    "杠"
                },
                if rules.gang.grants_pass {
                    "拿通行证"
                } else {
                    "拿杠分"
                }
            )
        } else {
            "建议碰（加快向听）".to_string()
        };
        let mut reasons = vec![note];
        if p.has_pass {
            reasons.push("已有通行证，杠 / 碰仍可增加番值与豆分".to_string());
        } else if key == "gang" {
            if rules.gang.grants_pass {
                reasons.push("杠后通行证生效：任意番型可点胡；无豆平胡只能自摸".to_string());
            } else {
                reasons.push("杠后按本预设规则结算杠分".to_string());
            }
        }
        let mut defense = defense_hint(read, None, &[]);
        if let Some(t) = claimed_tile(&action) {
            let d = read.danger_of(t);
            let extra = format!(
                "申领的 {} 危险度 {}/100（{}）：对出牌者是熟张，对另外两家仍是生张",
                t.label(),
                d.score,
                d.label
            );
            defense = Some(match defense {
                Some(s) => format!("{}；{}", s, extra),
                None => extra,
            });
        }
        let (gate_hint, chicken_hint) = gate_and_chicken_hints(
            state,
            seat,
            &[],
            &[],
            sh,
            &base_analysis.chicken.notes,
        );
        return Some(CoachAdvice {
            action: key,
            headline,
            reasons,
            recommended_tiles: Vec::new(),
            shanten_after: sh,
            ukeire_total: uk,
            tenpai_waits: Vec::new(),
            win_chance_pct: wc.pct,
            win_chance_label: wc.label,
            win_chance_basis: wc.basis,
            moves: Vec::new(),
            gate_hint,
            chicken_hint,
            route_hint: route_hint.clone(),
            defense_hint: defense,
            shape_notes: hand_shape_notes(state),
            effective_draws: draws.clone(),
            improvement_draws: Vec::new(),
            route_chances: routes.clone(),
            memory: mem.items,
            memory_summary: mem.summary,
        });
    }

    // 默认建议过
    let reasons = vec![format!(
        "建议过：当前手牌 {} 向听、进张约 {} 张；碰 / 杠不会让手牌更快（或会破坏结构）",
        base_shanten, base_uk
    )];
    let (gate_hint, chicken_hint) = gate_and_chicken_hints(
        state,
        seat,
        &[],
        &base_analysis.tenpai,
        base_shanten,
        &base_analysis.chicken.notes,
    );
    Some(CoachAdvice {
        action: "pass",
        headline: "建议过".to_string(),
        reasons,
        recommended_tiles: Vec::new(),
        shanten_after: base_shanten,
        ukeire_total: base_uk,
        tenpai_waits: base_analysis
            .tenpai
            .iter()
            .map(|w| (w.tile, w.remaining))
            .collect(),
        win_chance_pct: base_win.pct,
        win_chance_label: base_win.label,
        win_chance_basis: base_win.basis,
        moves: Vec::new(),
        gate_hint,
        chicken_hint,
        route_hint,
        defense_hint: defense_hint(read, None, &[]),
        shape_notes: hand_shape_notes(state),
        effective_draws: draws,
        improvement_draws: Vec::new(),
        route_chances: routes,
        memory: mem.items,
        memory_summary: mem.summary,
    })
}

fn claimed_tile(action: &Action) -> Option<Tile> {
    match action {
        Action::Peng { tile }
        | Action::GangMing { tile }
        | Action::GangAn { tile }
        | Action::GangBu { tile } => Some(*tile),
        _ => None,
    }
}

/// 给指定座位生成实时教练建议（仅在该座位可行动时返回 Some）。
pub fn coach(state: &TableState, seat: Seat) -> Option<CoachAdvice> {
    if state.phase == Phase::Settled {
        return None;
    }
    if state.acting_seat() != Some(seat) {
        return None;
    }
    let rules = state.rules();
    let legal = legal_actions(state, rules, seat);
    if legal.is_empty() {
        return None;
    }
    let table_read = read::read_table(state, seat);
    if legal.iter().any(|a| matches!(a, Action::Win)) {
        return Some(win_advice(state, rules, seat, &table_read));
    }
    match &state.phase {
        Phase::Discard if state.current == seat => discard_advice(state, seat, rules, &table_read),
        Phase::Claim(_) => claim_advice(state, seat, rules, &table_read),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::default_ruleset;
    use crate::state::{start_hand, DiscardRecord};

    #[test]
    fn win_chance_is_monotonic_and_bounded() {
        // 听牌张数越多 → 概率越高
        let a = estimate_win_chance(0, 4, Some(4), 10, 40);
        let b = estimate_win_chance(0, 8, Some(8), 10, 40);
        let c = estimate_win_chance(0, 12, Some(12), 10, 40);
        assert!(a.pct < b.pct && b.pct < c.pct);
        assert!(a.basis.contains("10 万局"));
        // 越晚下叫 → 概率越低
        let early = estimate_win_chance(0, 8, Some(8), 4, 40);
        let late = estimate_win_chance(0, 8, Some(8), 30, 40);
        assert!(early.pct > late.pct);
        // 向听越远 → 概率越低
        let s1 = estimate_win_chance(1, 30, None, 10, 40);
        let s2 = estimate_win_chance(2, 30, None, 10, 40);
        let s3 = estimate_win_chance(3, 30, None, 10, 40);
        assert!(s1.pct > s2.pct && s2.pct > s3.pct);
        for p in [a.pct, b.pct, c.pct, early.pct, late.pct, s1.pct, s2.pct, s3.pct] {
            assert!(p <= 80);
        }
    }

    #[test]
    fn coach_reports_table_reads_and_danger() {
        let rules = default_ruleset();
        let mut st = start_hand(rules.id.as_str(), 7, Some(Seat(0)), 0);
        // 让对家碰两组 + 打若干牌，制造可读信息
        {
            let opp = st.player_mut(Seat(2));
            opp.melds.push(crate::hand::Meld::new(
                crate::hand::MeldKind::Peng,
                Tile::from_suited(0, 3),
            ));
            opp.melds.push(crate::hand::Meld::new(
                crate::hand::MeldKind::Peng,
                Tile::from_suited(1, 6),
            ));
            for r in [1u8, 5, 9] {
                opp.discards.push(DiscardRecord {
                    tile: Tile::from_suited(2, r),
                    tsumogiri: false,
                });
            }
        }
        // 推进到本家出牌回合
        let mut guard = 0;
        while st.phase != Phase::Settled && guard < 60 {
            if st.phase == Phase::Discard && st.current == Seat(0) {
                break;
            }
            let seat = match st.acting_seat() {
                Some(s) => s,
                None => break,
            };
            let legal = legal_actions(&st, rules, seat);
            if legal.is_empty() {
                break;
            }
            let action = if legal.contains(&Action::Win) {
                Action::Win
            } else {
                legal
                    .iter()
                    .find(|a| matches!(a, Action::Discard { .. }))
                    .cloned()
                    .unwrap_or(Action::Pass)
            };
            if apply(&mut st, rules, seat, action).is_err() {
                break;
            }
            guard += 1;
        }
        let adv = coach(&st, Seat(0)).expect("本家应可出牌并获得建议");
        assert!(adv
            .moves
            .iter()
            .all(|m| m.danger_score <= 100 && !m.danger_label.is_empty()));
        assert!(
            adv.moves.iter().any(|m| m.danger_score > 0),
            "候选打牌应带动态危险度"
        );
        // 读牌：对三名对手都能给出牌型嫌疑与依据
        let table_read = read::read_table(&st, Seat(0));
        assert_eq!(table_read.opponents.len(), 3);
        for o in &table_read.opponents {
            assert!(!o.routes.is_empty(), "{} 应有路线嫌疑", o.name);
            assert!(!o.notes.is_empty(), "{} 应有依据", o.name);
        }
        assert!(table_read
            .opponents
            .iter()
            .find(|o| o.seat == Seat(2))
            .expect("应包含对家")
            .tenpai_score
            > 0);
        // 记忆清单：应给出该记的内容与低负担说明
        assert!(!adv.memory_summary.is_empty());
        // 有效进张：非空、按还能摸到的概率降序、每项都有推断理由
        assert!(
            !adv.effective_draws.is_empty(),
            "应给出该等什么进张"
        );
        for w in adv.effective_draws.windows(2) {
            assert!(
                w[0].arrive_pct >= w[1].arrive_pct,
                "进张未按到达率排序: {:?}",
                adv.effective_draws
            );
        }
        assert!(adv
            .effective_draws
            .iter()
            .all(|d| !d.why.is_empty() && d.hit_pct <= 100 && d.arrive_pct <= 100));
    }

    #[test]
    fn arrive_probability_monotonic() {
        // 剩余越多概率越高；牌墙越多概率越低；剩余>=牌墙则接近必中
        assert!(arrive_probability(8, 40, 5) > arrive_probability(4, 40, 5));
        assert!(arrive_probability(4, 30, 5) > arrive_probability(4, 50, 5));
        assert!(arrive_probability(2, 40, 1) > arrive_probability(2, 40, 0));
        assert!((arrive_probability(40, 40, 5) - 1.0).abs() < 0.6);
    }

    #[test]
    fn route_chances_are_bounded_and_explainable() {
        let rules = default_ruleset();
        let mut found = false;
        for seed in 0..80u64 {
            let mut st = start_hand(rules.id.as_str(), seed, Some(Seat(0)), 0);
            let mut guard = 0;
            while st.phase != Phase::Settled && guard < 50 {
                if st.phase == Phase::Discard && st.current == Seat(0) {
                    break;
                }
                let seat = match st.acting_seat() {
                    Some(s) => s,
                    None => break,
                };
                let legal = legal_actions(&st, rules, seat);
                if legal.is_empty() {
                    break;
                }
                let action = legal
                    .iter()
                    .find(|a| matches!(a, Action::Discard { .. }))
                    .cloned()
                    .unwrap_or(Action::Pass);
                if apply(&mut st, rules, seat, action).is_err() {
                    break;
                }
                guard += 1;
            }
            let adv = match coach(&st, Seat(0)) {
                Some(a) => a,
                None => continue,
            };
            for rc in &adv.route_chances {
                assert!(rc.arrive_pct <= 100, "{:?}", rc);
                assert!(!rc.basis.is_empty());
                // 标定口径：承诺做牌的成功率不可能低于顺其自然的出现率
                assert!(rc.arrive_pct >= rc.natural_pct, "{:?}", rc);
                if rc.route_id == "qi_dui" && rc.distance > 0 {
                    // 实测锁死七对一律亏分，教练不应鼓动改做
                    assert!(rc.edge < route::COMMIT_MARGIN, "{:?}", rc);
                    assert!(rc.basis.contains("不值得改做"), "{}", rc.basis);
                }
                if !adv.route_chances.is_empty() {
                    found = true;
                }
            }
            // 排序约定：建议打法的路线排在最前
            let first = adv.route_chances.first().expect("至少有一条路线");
            assert!(
                first.route_id == "ping_hu"
                    || first.edge >= route::COMMIT_MARGIN
                    || adv.route_chances.iter().all(|c| c.edge <= first.edge),
                "{:?}",
                adv.route_chances
            );
            assert!(adv.route_hint.is_some());
        }
        assert!(found, "至少某些手牌应给出做牌路线概率");
    }

    #[test]
    fn coach_gives_discard_advice_on_human_turn() {
        let rules = default_ruleset();
        let mut found = 0;
        for seed in 0..50u64 {
            let mut st = start_hand(rules.id.as_str(), seed, Some(Seat(0)), 0);
            // 推进到本家可出牌
            let mut guard = 0;
            while st.phase != Phase::Settled && guard < 50 {
                if st.acting_seat() == Some(Seat(0))
                    && st.phase == Phase::Discard
                    && st.current == Seat(0)
                {
                    break;
                }
                // 让非本家/非出牌阶段直接过或用简单动作推进
                let seat = match st.acting_seat() {
                    Some(s) => s,
                    None => break,
                };
                let legal = legal_actions(&st, rules, seat);
                if legal.is_empty() {
                    break;
                }
                let action = if legal.contains(&Action::Win) {
                    Action::Win
                } else {
                    legal
                        .iter()
                        .find(|a| matches!(a, Action::Discard { .. }))
                        .cloned()
                        .unwrap_or(Action::Pass)
                };
                if apply(&mut st, rules, seat, action).is_err() {
                    break;
                }
                guard += 1;
            }
            if st.acting_seat() == Some(Seat(0))
                && st.phase == Phase::Discard
                && st.current == Seat(0)
            {
                if let Some(adv) = coach(&st, Seat(0)) {
                    assert_eq!(adv.action, "discard");
                    assert!(!adv.headline.is_empty());
                    assert!(!adv.moves.is_empty());
                    assert!(adv.win_chance_pct > 0 && adv.win_chance_pct <= 80);
                    assert!(adv.reasons.iter().any(|r| r.contains("向听") || r.contains("听牌")));
                    found += 1;
                }
            }
            if found >= 5 {
                break;
            }
        }
        assert!(found > 0, "应能找到本家出牌回合并给出建议");
    }
}
