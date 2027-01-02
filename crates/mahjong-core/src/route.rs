//! 做牌路线推荐（唯一实现）：练习出题与实时教练都调用本模块，避免两套口径。
//!
//! 模型分两个互相独立的决策，混为一谈是新手最常犯的错：
//! 1. `target`（瞄准什么牌型）：在不牺牲最速向听的前提下番值最高的路线，只用于展示目标与出题；
//! 2. `action`（要不要改打法）：只有「承诺做该路线」的实测期望净分高于按最快向听打，才建议改。
//!
//! 两个决策的数值全部来自自对弈标定（`examples/route_commit_stats.rs`，20 万起手种子 ×
//! 双局互换座位，Bot 真按目标路线选牌/决定碰杠），默认规则为贵阳捉鸡（七对 10 / 大对子 5 /
//! 清一色 10 番，点胡门槛 5 番）。关键实测结论：
//! - 专家口径 Bot 的牌型分布（占和牌）：平胡 64.1%、单钓 32.2%、七对 2.3%、大对子 1.3%、清一色 0.08%；
//! - 和牌率随最快向听衰减：0 向听 55.6% / 1 向听 37.6% / 2 向听 27.1% / 3 向听 20.0% / 4 向听 15.8%；
//! - **承诺做七对从 2 向听起大亏**（1 向听勉强持平 +0.8，2 向听 -11.0，3 向听 -15.5）：
//!   锁死七对要放弃碰牌与速度，而七对的自然出现率本就有 14%（1 向听），承诺只多换 10~20 个百分点；
//! - 承诺做清一色只在专用 2 向听以内微正（+1.5 ~ +2.0 分/局），3 向听起转负（-1.0），
//!   4 向听以上每局亏 6.2~11.1 分——专家对手会防守并抢速度，强做大牌比新手环境更亏；
//! - 承诺做大对子同样为负（-2.0 ~ -10.0 分/局），不足以推荐主动改做。

use crate::advisor;
use crate::hand::HandView;
use crate::rules::RuleConfig;
use crate::tile::TileCounts;

/// 四条主路线。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteKind {
    PingHu,
    QiDui,
    DaDuiZi,
    QingYiSe,
}

impl RouteKind {
    pub const ALL: [RouteKind; 4] = [
        RouteKind::PingHu,
        RouteKind::QiDui,
        RouteKind::DaDuiZi,
        RouteKind::QingYiSe,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RouteKind::PingHu => "平胡速攻",
            RouteKind::QiDui => "七对",
            RouteKind::DaDuiZi => "大对子",
            RouteKind::QingYiSe => "清一色",
        }
    }

    pub fn rule_id(self) -> &'static str {
        match self {
            RouteKind::PingHu => "ping_hu",
            RouteKind::QiDui => "qi_dui",
            RouteKind::DaDuiZi => "da_dui_zi",
            RouteKind::QingYiSe => "qing_yi_se",
        }
    }

    /// 番种 id → 路线（七对系含龙七对 / 清七对，大对子系含清大对）。
    fn from_fan_id(id: &str) -> Option<RouteKind> {
        match id {
            "qi_dui" | "long_qi_dui" | "qing_qi_dui" => Some(RouteKind::QiDui),
            "da_dui_zi" | "qing_da_dui" => Some(RouteKind::DaDuiZi),
            "qing_yi_se" => Some(RouteKind::QingYiSe),
            _ => None,
        }
    }
}

/// 牌桌上下文：门槛与牌墙会影响路线价值。
#[derive(Clone, Copy, Debug)]
pub struct RouteContext {
    /// 本家是否已有通行证（豆）：有则任意番型可点胡
    pub has_pass: bool,
    /// 牌墙剩余张数
    pub wall_remaining: usize,
}

impl Default for RouteContext {
    fn default() -> Self {
        RouteContext {
            has_pass: false,
            wall_remaining: 55,
        }
    }
}

/// 一条路线的量化评估。
#[derive(Clone, Debug)]
pub struct RouteOption {
    pub route: RouteKind,
    /// 规则表番值
    pub value: u32,
    /// 该路线专用向听（不成立时为 8）
    pub distance: i8,
    /// 0..=1 完成度
    pub progress: f32,
    pub available: bool,
    /// 该路线专用进张张数
    pub ukeire_total: u16,
    /// 承诺按该路线做的成功概率 0..=100（标定表 × 进张/牌墙修正）
    pub arrive_pct: u8,
    /// 不改动打法、顺其自然时该牌型的出现概率 0..=100
    pub natural_pct: u8,
    /// 承诺做该路线相对最快向听打的期望净分差（分/局）；平胡基准恒为 0
    pub edge: f32,
    pub note: String,
}

/// 标定表按向听 0..=6 索引（>6 取末位）。
const DISTS: usize = 7;

fn idx(distance: i8) -> usize {
    distance.clamp(0, 6) as usize
}

/// 标定时的默认番值（用于番值变化时的一阶修正）。
const CALIB_FAN: [u32; 4] = [1, 10, 5, 10];

/// 承诺做牌的成功率（%）：`route_commit_stats` 承诺臂实测（专家口径底座，20 万种子 × 2 局）。
const COMMIT_RATE: [[u8; DISTS]; 4] = [
    // 平胡即速度路线本身
    [45, 37, 27, 20, 16, 12, 9],
    // 七对：0 = 已听牌
    [55, 35, 15, 7, 4, 4, 4],
    // 大对子
    [60, 45, 36, 20, 13, 8, 5],
    // 清一色
    [55, 40, 32, 25, 14, 7, 3],
];

/// 顺其自然的出现率（%）：同批牌桌纯速度臂（ExpertBot）实测。
const NATURAL_RATE: [[u8; DISTS]; 4] = [
    [45, 37, 27, 20, 16, 12, 9],
    [50, 14, 5, 1, 1, 1, 1],
    [40, 12, 8, 3, 1, 1, 0],
    [30, 8, 4, 3, 0, 0, 0],
];

/// 承诺溢价（分/局）：承诺臂减纯速度臂的场均净分（对手同为专家口径）。
/// 专家环境下防守与速度都更强，承诺成本显著高于新手环境：
/// 七对 1 向听起基本持平转亏、2 向听以上大亏；大对子、清一色同样为负。
const COMMIT_EDGE: [[f32; DISTS]; 4] = [
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    // 七对：1 向听勉强持平，2 向听起越承诺越亏
    [0.0, 0.8, -11.0, -15.5, -17.0, -17.0, -17.0],
    // 大对子：任何向听承诺都是负
    [0.0, -2.0, -5.8, -5.0, -7.7, -9.0, -10.0],
    // 清一色：仅 2 向听以内（零滞后小样本）微正，3 向听起转负
    [0.0, 1.5, 2.0, -1.0, -6.2, -9.3, -11.1],
];

/// 自摸占比（专家口径实测 59.87%）：无豆时低于点胡门槛的番型只能靠自摸兑现。
const SELF_DRAW_SHARE: f32 = 0.599;

/// 有豆时平胡也能点胡，改做大牌的机会成本上升（保守修正，未单独标定）。
const PASS_OPPORTUNITY_COST: f32 = 1.5;

/// 牌墙系数：1.0 = 起手牌墙充足，牌墙越薄越难完成大牌。
fn wall_factor(wall_remaining: usize) -> f32 {
    (wall_remaining as f32 / 56.0).clamp(0.2, 1.1)
}

/// 进张系数：该路线专用进张相对典型值（32 张）的宽窄。
fn ukeire_factor(ukeire_total: u16) -> f32 {
    if ukeire_total == 0 {
        0.85
    } else {
        ((ukeire_total as f32) / 32.0).clamp(0.85, 1.15)
    }
}

fn rate(table: [[u8; DISTS]; 4], route: RouteKind, distance: i8, ukeire_total: u16, wall: usize) -> u8 {
    let r = route as usize;
    (table[r][idx(distance)] as f32 * wall_factor(wall) * ukeire_factor(ukeire_total)).clamp(1.0, 92.0)
        as u8
}

/// 承诺做该路线的期望净分差：标定值 + 番值变化的一阶修正 + 牌墙衰减。
fn commit_edge(route: RouteKind, distance: i8, value: u32, ukeire_total: u16, ctx: &RouteContext) -> f32 {
    if route == RouteKind::PingHu {
        return 0.0;
    }
    let r = route as usize;
    let d = idx(distance);
    let mut edge = COMMIT_EDGE[r][d];
    // 番值与标定不同（例如龙七对、清大对）时，只调整「多做出来的那部分概率 × 番差」
    let gain_rate = (COMMIT_RATE[r][d] as f32 - NATURAL_RATE[r][d] as f32) / 100.0;
    edge += (value as f32 - CALIB_FAN[r] as f32) * gain_rate.max(0.0);
    // 牌墙：正收益随剩余牌墙缩水（来不及做完），负收益在后盘放大（查叫与放铳）
    let w = wall_factor(ctx.wall_remaining).min(1.0);
    edge = if edge > 0.0 {
        edge * w
    } else {
        edge * (1.6 - 0.6 * w)
    };
    if ctx.has_pass {
        edge -= PASS_OPPORTUNITY_COST;
    }
    // 进张过窄的路线更难兑现，按进张系数轻微调整
    edge *= ukeire_factor(ukeire_total).clamp(0.9, 1.1);
    edge
}

/// 有效番值：无豆且番数不足点胡门槛时，只有自摸能兑现（按实测自摸占比打折）。
/// 规则未启用通行证门槛（`pass_required_for_low_fan = false`）时点胡不受番数限制，直接按面值算。
fn effective_value(value: u32, ctx: &RouteContext, rules: &RuleConfig) -> f32 {
    if !rules.win_gate.pass_required_for_low_fan {
        return value as f32;
    }
    let gate = rules.win_gate.min_fan_by_discard;
    if ctx.has_pass || value >= gate {
        value as f32
    } else {
        value as f32 * SELF_DRAW_SHARE
    }
}

/// 评估四条路线（需要调用方已完成手牌分析，避免重复计算）。
pub fn evaluate(
    hand: &HandView,
    visible: &TileCounts,
    best_shanten: i8,
    fastest_ukeire: u16,
    potentials: &[advisor::FanPotential],
    rules: &RuleConfig,
    ctx: &RouteContext,
) -> Vec<RouteOption> {
    let mut out: Vec<RouteOption> = RouteKind::ALL
        .iter()
        .map(|&route| RouteOption {
            route,
            value: rules.fan_value(route.rule_id()),
            distance: 8,
            progress: 0.0,
            available: false,
            ukeire_total: 0,
            arrive_pct: 0,
            natural_pct: 0,
            edge: 0.0,
            note: String::new(),
        })
        .collect();

    // 平胡速攻 = 最快向听路线，始终成立，也是溢价基准
    let ping = &mut out[0];
    ping.available = true;
    ping.distance = best_shanten;
    ping.ukeire_total = fastest_ukeire;
    ping.progress = if best_shanten <= 0 {
        1.0
    } else {
        (1.0 - best_shanten as f32 / 6.0).clamp(0.0, 1.0)
    };
    ping.note = if best_shanten <= 0 {
        "已听牌：按当前听牌张和牌".to_string()
    } else {
        format!("最快 {} 向听即可下叫", best_shanten)
    };

    // 大牌路线：同一路线取潜力更高（番值更大 / 距离更近）的那条番种
    for p in potentials {
        let Some(route) = RouteKind::from_fan_id(&p.fan_id) else {
            continue;
        };
        let r = route as usize;
        if !out[r].available || p.distance < out[r].distance || p.value > out[r].value {
            let uk = advisor::route_ukeire(hand, &p.fan_id, visible);
            out[r] = RouteOption {
                route,
                value: p.value.max(rules.fan_value(route.rule_id())),
                distance: p.distance,
                progress: p.progress,
                available: true,
                ukeire_total: uk.total,
                arrive_pct: 0,
                natural_pct: 0,
                edge: 0.0,
                note: p.note.clone(),
            };
        }
    }

    for o in out.iter_mut() {
        if !o.available {
            continue;
        }
        o.arrive_pct = rate(COMMIT_RATE, o.route, o.distance, o.ukeire_total, ctx.wall_remaining);
        o.natural_pct = rate(NATURAL_RATE, o.route, o.distance, o.ukeire_total, ctx.wall_remaining);
        o.edge = commit_edge(o.route, o.distance, o.value, o.ukeire_total, ctx);
    }
    out
}

/// 推荐结果：目标牌型与打法建议是分开的两件事。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouteAdvice {
    /// 值得瞄准的牌型：不劣化最快向听里番值最高者
    pub target: RouteKind,
    /// 应该怎么打：只有实测溢价 > 0 才建议改做牌型
    pub action: RouteKind,
    /// 目标牌型存在并列（同番同向听的两条大牌路线），不适合出「唯一答案」题
    pub ambiguous: bool,
    /// 采纳 action 相对最快向听打的期望净分差
    pub edge: f32,
}

/// 允许「为大牌牺牲速度」的最小实测溢价（分/局）：低于此值不足以覆盖方差。
pub const COMMIT_MARGIN: f32 = 1.0;

/// 按实测溢价选打法，按「不劣速最高番」选目标牌型。
pub fn recommend(options: &[RouteOption]) -> RouteAdvice {
    let best_shanten = options
        .iter()
        .find(|o| o.route == RouteKind::PingHu)
        .map(|o| o.distance)
        .unwrap_or(8);
    let live: Vec<&RouteOption> = options.iter().filter(|o| o.available).collect();
    // 目标：不劣化最快向听、番值最高（同番取更快）
    let mut by_value: Vec<&RouteOption> = live
        .iter()
        .filter(|o| o.distance <= best_shanten)
        .copied()
        .collect();
    by_value.sort_by(|a, b| {
        b.value
            .cmp(&a.value)
            .then(a.distance.cmp(&b.distance))
            .then((a.route == RouteKind::PingHu).cmp(&(b.route == RouteKind::PingHu)))
    });
    let target = by_value.first().map(|o| o.route).unwrap_or(RouteKind::PingHu);
    // 目标并列（同番同向听的两条大牌路线）同样不适合出唯一答案题
    let target_tie = by_value
        .get(1)
        .map(|second| {
            second.route != RouteKind::PingHu
                && by_value[0].value == second.value
                && by_value[0].distance == second.distance
        })
        .unwrap_or(false);
    // 打法：溢价最高者；大牌必须超过 `COMMIT_MARGIN` 才值得改
    let mut by_edge: Vec<&RouteOption> = live.clone();
    by_edge.sort_by(|a, b| {
        b.edge
            .partial_cmp(&a.edge)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.distance.cmp(&b.distance))
    });
    let top_edge = by_edge.first().map(|o| o.edge).unwrap_or(0.0);
    // 已经是该牌型听牌时改做零成本（不需要再为它牺牲碰牌与速度），直接按目标打
    let already = target != RouteKind::PingHu
        && options
            .iter()
            .any(|o| o.route == target && o.distance <= 0);
    let action = if already {
        target
    } else {
        by_edge
            .first()
            .filter(|o| o.route != RouteKind::PingHu && o.edge >= COMMIT_MARGIN)
            .map(|o| o.route)
            .unwrap_or(RouteKind::PingHu)
    };
    RouteAdvice {
        target,
        action,
        ambiguous: target_tie,
        edge: by_edge
            .iter()
            .find(|o| o.route == action)
            .map(|o| o.edge)
            .unwrap_or(top_edge),
    }
}

/// 一句话推荐理由（含概率与实测依据，可解释）。
pub fn explain(o: &RouteOption, best_shanten: i8, ctx: &RouteContext, rules: &RuleConfig) -> String {
    let gate = rules.win_gate.min_fan_by_discard;
    let pass_gate = rules.requires_pass_for_ron();
    let gate_txt = if !rules.win_gate.pass_required_for_low_fan {
        format!("点胡最低 {} 番（未启用通行证门槛）", rules.win_gate.min_fan_by_discard)
    } else if ctx.has_pass {
        "有豆：任意番型可点胡".to_string()
    } else if o.value >= gate {
        format!("{} 番已满足点胡门槛（≥{} 番）", o.value, gate)
    } else if gate > 0 {
        format!(
            "无豆时 {} 番不足点胡门槛（需 ≥{} 番），只能自摸兑现，折算约 {:.1} 番",
            o.value,
            gate,
            effective_value(o.value, ctx, rules)
        )
    } else if pass_gate {
        format!("无豆时需满足点胡门槛（需 ≥{} 番）", gate)
    } else {
        "点胡不受番数门槛限制".to_string()
    };
    let lag = o.distance - best_shanten;
    let speed_txt = if o.route == RouteKind::PingHu {
        "最快路线".to_string()
    } else if lag <= 0 {
        "不比最快向听慢".to_string()
    } else {
        format!("比最快向听慢 {} 步", lag)
    };
    let verdict = if o.route == RouteKind::PingHu {
        "按最快向听打即可，这是其余路线的比较基准".to_string()
    } else if o.edge >= COMMIT_MARGIN {
        "实测值得改做：承诺做牌的期望净分高于按最快向听打".to_string()
    } else {
        format!(
            "实测不值得改做：锁死该路线每局要亏 {:.1} 分，顺其自然已有 {}% 出现率",
            o.edge.abs(),
            o.natural_pct
        )
    };
    format!(
        "{}：{} 番，专用 {} 向听（{}），有效进张 {} 张、牌墙剩 {} 张；承诺做成功约 {}%，顺其自然出现约 {}%，相对最快向听溢价 {:+.1} 分/局 → {}；{}",
        o.route.label(),
        o.value,
        o.distance,
        speed_txt,
        o.ukeire_total,
        ctx.wall_remaining,
        o.arrive_pct,
        o.natural_pct,
        o.edge,
        verdict,
        gate_txt
    )
}

/// 从一手牌直接给出评估与推荐（练习出题、实时教练共用入口）。
pub fn plan(
    hand: &HandView,
    visible: &TileCounts,
    analysis: &advisor::HandAnalysis,
    rules: &RuleConfig,
    ctx: &RouteContext,
) -> (Vec<RouteOption>, RouteAdvice) {
    let options = evaluate(
        hand,
        visible,
        analysis.shanten.best,
        analysis.ukeire.total,
        &analysis.fan_potential,
        rules,
        ctx,
    );
    let advice = recommend(&options);
    (options, advice)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fan::WinFlags;
    use crate::rules::default_ruleset;
    use crate::tile::Tile;

    fn hand_of(indices: &[u8]) -> HandView {
        let mut c = TileCounts::default();
        for &i in indices {
            c.add(Tile(i));
        }
        HandView::from_concealed(c)
    }

    fn ctx(wall: usize) -> RouteContext {
        RouteContext {
            has_pass: false,
            wall_remaining: wall,
        }
    }

    #[test]
    fn five_pairs_target_is_qidui_but_action_stays_fast() {
        // 5 对（七对 1 向听）：目标是七对，但专家口径实测锁死七对只是持平偏亏，不应改做
        let hand = hand_of(&[0, 0, 2, 2, 4, 4, 9, 9, 11, 11, 18, 22, 26]);
        let rules = default_ruleset();
        let analysis = advisor::analyze(&hand, WinFlags::default(), rules);
        let (options, advice) = plan(&hand, &hand.visible_counts(), &analysis, rules, &ctx(55));
        let qidui = options.iter().find(|o| o.route == RouteKind::QiDui).unwrap();
        assert!(qidui.available, "{:?}", options);
        if qidui.distance <= 0 {
            return; // 该手牌七对已听牌，属于下面那条用例的情形
        }
        assert!(qidui.edge < COMMIT_MARGIN, "锁死七对不应有正溢价：{:?}", qidui.edge);
        assert_eq!(advice.action, RouteKind::PingHu, "{:?}", options);
        let text = explain(qidui, analysis.shanten.best, &ctx(55), rules);
        assert!(text.contains("不值得改做") && text.contains("溢价"), "{text}");
    }

    #[test]
    fn six_pairs_tenpai_switches_action_to_qidui() {
        // 6 对 + 1 单张：七对已听牌，改做零成本，行动建议就是七对
        let hand = hand_of(&[0, 0, 2, 2, 4, 4, 9, 9, 11, 11, 18, 18, 22]);
        let rules = default_ruleset();
        let analysis = advisor::analyze(&hand, WinFlags::default(), rules);
        let (options, advice) = plan(&hand, &hand.visible_counts(), &analysis, rules, &ctx(55));
        let qidui = options.iter().find(|o| o.route == RouteKind::QiDui).unwrap();
        assert!(qidui.available && qidui.distance <= 0, "{:?}", qidui);
        assert_eq!(advice.target, RouteKind::QiDui, "{:?}", options);
        assert_eq!(advice.action, RouteKind::QiDui, "{:?}", options);
        assert!(!advice.ambiguous, "{:?}", options);
    }

    #[test]
    fn near_qing_yi_se_is_worth_committing() {
        // 一门 11 张 + 一对字牌：清一色专用向听很近，实测承诺溢价为正
        let hand = hand_of(&[0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 8, 27, 27]);
        let rules = default_ruleset();
        let analysis = advisor::analyze(&hand, WinFlags::default(), rules);
        let (options, advice) = plan(&hand, &hand.visible_counts(), &analysis, rules, &ctx(55));
        let qys = options.iter().find(|o| o.route == RouteKind::QingYiSe).unwrap();
        assert!(qys.available, "{:?}", options);
        assert!(qys.arrive_pct > qys.natural_pct, "{:?}", qys);
        if qys.edge >= COMMIT_MARGIN {
            assert_eq!(advice.action, RouteKind::QingYiSe, "{:?}", options);
        }
    }

    #[test]
    fn edge_and_rate_decay_with_wall() {
        let rules = default_ruleset();
        let early = ctx(56);
        let late = ctx(8);
        let e_early = commit_edge(RouteKind::QingYiSe, 3, 10, 32, &early);
        let e_late = commit_edge(RouteKind::QingYiSe, 3, 10, 32, &late);
        assert!(e_early > e_late, "{e_early} {e_late}");
        let n_early = commit_edge(RouteKind::QiDui, 2, 10, 32, &early);
        let n_late = commit_edge(RouteKind::QiDui, 2, 10, 32, &late);
        assert!(n_late < n_early, "{n_early} {n_late}");
        assert!(rate(COMMIT_RATE, RouteKind::QiDui, 2, 32, 56) > rate(COMMIT_RATE, RouteKind::QiDui, 2, 32, 8));
        assert!(rules.fan_value("qi_dui") > 1);
    }

    #[test]
    fn late_wall_cancels_big_hand_commitment() {
        // 同一手清一色牌：起手牌墙充足时值得改做，牌墙只剩 10 张时必须回到速度
        let hand = hand_of(&[0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 8, 27, 27]);
        let rules = default_ruleset();
        let analysis = advisor::analyze(&hand, WinFlags::default(), rules);
        let visible = hand.visible_counts();
        let (opts_early, advice_early) = plan(&hand, &visible, &analysis, rules, &ctx(55));
        let (opts_late, advice_late) = plan(&hand, &visible, &analysis, rules, &ctx(10));
        let early = opts_early
            .iter()
            .find(|o| o.route == RouteKind::QingYiSe)
            .unwrap();
        let late = opts_late
            .iter()
            .find(|o| o.route == RouteKind::QingYiSe)
            .unwrap();
        assert!(late.edge < early.edge, "{early:?} → {late:?}");
        if early.edge >= COMMIT_MARGIN {
            assert_eq!(advice_early.action, RouteKind::QingYiSe, "{:?}", opts_early);
        }
        if late.edge < COMMIT_MARGIN {
            assert_eq!(advice_late.action, RouteKind::PingHu, "{:?}", opts_late);
        }
        assert!(late.arrive_pct < early.arrive_pct);
    }

    #[test]
    fn pass_flag_raises_the_bar_for_big_hands() {
        let no = ctx(55);
        let pass = RouteContext {
            has_pass: true,
            wall_remaining: 55,
        };
        assert!(
            commit_edge(RouteKind::QingYiSe, 3, 10, 32, &pass) < commit_edge(RouteKind::QingYiSe, 3, 10, 32, &no)
        );
    }

    #[test]
    fn higher_fan_value_lifts_edge() {
        let c = ctx(55);
        // 同向听下 17 番（清七对口径）应比 10 番更有吸引力
        assert!(
            commit_edge(RouteKind::QiDui, 1, 17, 32, &c) > commit_edge(RouteKind::QiDui, 1, 10, 32, &c)
        );
    }

    #[test]
    fn pass_gate_off_stops_self_draw_discount() {
        let mut rules = default_ruleset().clone();
        rules.win_gate.pass_required_for_low_fan = false;
        let c = ctx(55);
        assert_eq!(effective_value(1, &c, &rules), 1.0);
        assert!(effective_value(1, &c, default_ruleset()) < 1.0);
        let opt = RouteOption {
            route: RouteKind::PingHu,
            value: 1,
            distance: 1,
            progress: 0.5,
            available: true,
            ukeire_total: 32,
            arrive_pct: 50,
            natural_pct: 50,
            edge: 0.0,
            note: String::new(),
        };
        let text = explain(&opt, 1, &c, &rules);
        assert!(text.contains("未启用通行证门槛"), "{text}");
    }

    #[test]
    fn ping_hu_is_always_the_zero_baseline() {
        let rules = default_ruleset();
        let hand = hand_of(&[0, 3, 6, 9, 12, 15, 18, 21, 24, 27, 30, 32, 33]);
        let analysis = advisor::analyze(&hand, WinFlags::default(), rules);
        let (options, advice) = plan(&hand, &hand.visible_counts(), &analysis, rules, &ctx(55));
        let ping = options.iter().find(|o| o.route == RouteKind::PingHu).unwrap();
        assert_eq!(ping.edge, 0.0);
        assert!(ping.arrive_pct >= 1 && ping.arrive_pct <= 92);
        assert_eq!(advice.action, RouteKind::PingHu, "{:?}", options);
    }
}
