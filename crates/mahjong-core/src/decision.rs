//! 胡 / 过 的期望净分决策（最终得分最高策略）。
//!
//! 用结算器对「现在胡」做全指示牌枚举求期望（鸡牌未翻，不能偷看牌墙），
//! 再与「过牌继续打」的三路期望比较：
//! - 自摸和牌（点胡放过后只剩自摸一条路）；
//! - 保持听牌打到流局（查叫 + 鸡分，按当前牌面模拟结算）；
//! - 对手先和（按副露 / 报听 / 通行证估计威胁与失分）。
//!
//! 两类典型场景：
//! - 点胡只有 1 番、而手里是 10 番七对/单钓口：查叫收益 + 自摸期望 > 现在胡 → 建议过；
//! - 对手已报听 / 多家副露、继续打大概率被先和：过牌期望为负 → 果断胡。

use crate::bot;
use crate::coach;
use crate::fan::WinFlags;
use crate::rules::RuleConfig;
use crate::settle;
use crate::state::{self, Action, Seat, TableState};
use crate::tenpai;
use crate::tile::{Tile, KIND_COUNT};

/// 一次胡牌机会的决策结果。
#[derive(Clone, Debug)]
pub struct WinDecision {
    pub take: bool,
    /// 现在胡的期望净分（对未知指示牌求加权）
    pub win_ev: f64,
    /// 过牌继续打的期望净分
    pub hold_ev: f64,
    /// 保持听牌打到流局的模拟结算净分
    pub draw_net: f64,
    /// 继续打自摸和的概率（0..=1）
    pub p_self_draw: f64,
    /// 继续打对手先和的概率（0..=1）
    pub p_other_win: f64,
    pub reasons: Vec<String>,
}

/// 现在胡的期望净分：枚举指示牌（权重 = 该牌在未可见池中的占比），逐一分结算。
/// 返回（总期望，牌型分期望）——牌型部分用于折算自摸收益。
fn win_ev(state: &TableState, rules: &RuleConfig, seat: Seat) -> (f64, f64) {
    let visible = bot::table_visible(state, seat);
    let wall = state.wall_remaining();
    let opp_hidden: usize = (0..4u8)
        .filter(|&i| Seat(i) != seat)
        .map(|i| state.player(Seat(i)).hand.total() as usize)
        .sum();
    let pool = (wall + opp_hidden).max(1) as f64;
    let mut ev = 0f64;
    let mut fan_ev = 0f64;
    let mut wsum = 0f64;
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        let unseen = 4i32 - visible.count(t) as i32;
        if unseen <= 0 {
            continue;
        }
        let w = unseen as f64 / pool;
        let mut sim = state.clone();
        if sim.wall_head < sim.wall.len() {
            sim.wall[sim.wall_head] = t;
        }
        if state::apply_trusted(&mut sim, rules, seat, Action::Win).is_err() {
            continue;
        }
        let Some(stl) = &sim.settlement else { continue };
        let mut fan_part = 0i64;
        for l in &stl.lines {
            if l.kind == "fan" {
                if l.to == seat {
                    fan_part += l.amount;
                } else if l.from == Some(seat) {
                    fan_part -= l.amount;
                }
            }
        }
        ev += w * stl.net[seat.index()] as f64;
        fan_ev += w * fan_part as f64;
        wsum += w;
    }
    if wsum <= 0.0 {
        // 兜底：直接按真实牌墙模拟一次（如墙已摸尽）
        let mut sim = state.clone();
        if state::apply_trusted(&mut sim, rules, seat, Action::Win).is_ok() {
            if let Some(stl) = &sim.settlement {
                return (stl.net[seat.index()] as f64, 0.0);
            }
        }
        return (0.0, 0.0);
    }
    (ev / wsum, fan_ev / wsum)
}

/// 过牌继续打的期望净分与过程量。
fn hold_ev(
    state: &TableState,
    rules: &RuleConfig,
    seat: Seat,
    win_ev_avg: f64,
    fan_ev: f64,
) -> (f64, f64, f64, f64, Vec<String>) {
    let p = state.player(seat);
    let hand = p.hand_view();
    let visible = bot::table_visible(state, seat);
    let flags = WinFlags {
        has_pass: p.has_pass,
        declared_ting: p.declared_ting,
        ..Default::default()
    };
    let waits = tenpai::waits(&hand, &visible, flags, rules);
    let rem: u16 = waits.iter().map(|w| w.remaining as u16).sum();
    let wall = state.wall_remaining();
    // 当前听牌口的总和牌概率（10 万局专家口径标定）；放过点胡后只剩自摸一条路
    let wc = coach::estimate_win_chance(0, rem.max(1), Some(rem.max(1)), state.discards_total, wall);
    let p_total = wc.pct as f64 / 100.0;
    let p_self = p_total * 0.60;
    // 对手先和概率与期望失分：报听最重，其次副露数
    let (th, any_ting) = bot::threats(state, seat);
    let mut raw = 0f64;
    let mut opp_cost = 8.0f64;
    for o in &th {
        if o.declared_ting {
            raw += 0.40;
            opp_cost = opp_cost.max(20.0);
        } else if o.melds >= 2 {
            raw += 0.06 + 0.07 * o.melds as f64;
            opp_cost = opp_cost.max(10.0 + 4.0 * o.melds as f64);
        } else {
            raw += 0.015;
        }
    }
    let p_other = raw.min(0.60) * (1.0 - p_self);
    let p_draw = (1.0 - p_self - p_other).max(0.0);
    // 保持听牌打到流局：按当前牌面模拟查叫 + 鸡分结算，
    // 再按「对手先和概率」与「对手副露进度」（多家副露后很可能全听流局归零）折价
    let mut sim = state.clone();
    let raw_draw = settle::settle_draw(&mut sim, rules).net[seat.index()] as f64;
    let meld_pressure = (th.iter().map(|o| o.melds as f64).sum::<f64>() * 0.15).min(0.6);
    let draw_net = raw_draw * (1.0 - p_other) * (1.0 - meld_pressure);
    // 自摸兑现：牌型部分三家各付 ×2（≈ 点胡单付的 6 倍），豆/鸡部分近似不变
    let self_draw_net = fan_ev * 6.0 + (win_ev_avg - fan_ev);
    let ev = p_self * self_draw_net + p_draw * draw_net + p_other * (-opp_cost);
    let reasons = vec![
        format!(
            "过牌继续：自摸概率约 {:.0}%（得分 ≈ {:+.1}）、流局保听概率约 {:.0}%（查叫+鸡分 ≈ {:+.1}）、对手先和概率约 {:.0}%（预期 −{:.0} 分）→ 合计期望 {:+.1}",
            p_self * 100.0,
            self_draw_net,
            p_draw * 100.0,
            draw_net,
            p_other * 100.0,
            opp_cost,
            ev
        ),
        if any_ting {
            "已有对手报听：继续打随时被先和，落袋为安优先".to_string()
        } else {
            "无人报听：流局查叫收益计入继续期望".to_string()
        },
    ];
    (ev, p_self, p_other, draw_net, reasons)
}

/// 默认边际（1.5 分）的决策入口。
pub fn decide_win(state: &TableState, rules: &RuleConfig, seat: Seat) -> WinDecision {
    decide_win_with(state, rules, seat, DEFAULT_PASS_MARGIN)
}

/// 建议过牌所需的默认期望优势（分）。
/// 竞技场实测（1.5 万~2 万配对局）：在快攻与专家环境中「放过点胡」平均都是 -0.1~-0.6 分/局，
/// 因为和牌是确定收益、鸡牌在流局同样结算——只有继续期望压倒性更高（≥5 分）才值得建议过牌。
pub const DEFAULT_PASS_MARGIN: f64 = 5.0;

/// 对当前可执行的 `Win` 动作做「拿分还是继续」的期望比较。
/// `pass_margin`：建议过牌所需的额外期望优势（确定收益的方差补偿）。
pub fn decide_win_with(state: &TableState, rules: &RuleConfig, seat: Seat, pass_margin: f64) -> WinDecision {
    let (wev, fan_ev) = win_ev(state, rules, seat);
    let (hev, p_self, p_other, draw_net, mut reasons) = hold_ev(state, rules, seat, wev, fan_ev);
    let mut top = vec![format!(
        "现在胡的期望净分 ≈ {:+.1}（已含鸡牌期望与豆分）",
        wev
    )];
    top.append(&mut reasons);
    // 确定收益有天然价值（方差 + 被抢风险）：只有继续期望明显更高才建议过
    let take = wev + pass_margin >= hev;
    top.push(if take {
        "结论：拿分期望 ≥ 继续期望，直接和牌".to_string()
    } else {
        "结论：过牌继续期望更高（查叫/自摸收益 > 现在拿分），建议放过这口".to_string()
    });
    WinDecision {
        take,
        win_ev: wev,
        hold_ev: hev,
        draw_net,
        p_self_draw: p_self,
        p_other_win: p_other,
        reasons: top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::default_ruleset;
    use crate::state::{start_hand, Phase};
    use crate::tile::TileCounts;

    /// 造一个「本家 1 番平胡听 1/4 筒、四家门前、早巡」的点胡窗口：下家刚打出 4 筒。
    /// 其余三家使用无鸡牌（1条/8筒）、无 4 筒、不成听的安全手牌，保证期望可精确推演。
    fn small_fan_tenpai_claim() -> TableState {
        let rules = default_ruleset();
        let mut st = start_hand(rules.id.as_str(), 11, Some(Seat(0)), 0);
        // 本家：123万 456万 789万 + 23筒两面 + 4筒对作将
        st.player_mut(Seat(0)).hand =
            TileCounts::of(&[0u8, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 12].map(Tile));
        // 其余三家：散牌、无 12/16/18，不可能点胡或碰 4 筒
        let safe = [0u8, 3, 6, 9, 15, 21, 24, 27, 1, 4, 10, 19, 25].map(Tile);
        for s in 1..4u8 {
            let p = st.player_mut(Seat(s));
            p.hand = TileCounts::of(&safe);
            p.melds.clear();
        }
        st.player_mut(Seat(0)).melds.clear();
        // 下家摸入 4 筒后打出，构建点胡窗口
        st.player_mut(Seat(1)).hand.add(Tile(12));
        st.current = Seat(1);
        st.phase = Phase::Discard;
        state::apply_trusted(&mut st, rules, Seat(1), Action::Discard { tile: Tile(12) })
            .expect("弃牌应合法");
        st
    }

    #[test]
    fn early_small_fan_ron_may_prefer_pass() {
        let rules = default_ruleset();
        let st = small_fan_tenpai_claim();
        assert!(matches!(st.phase, Phase::Claim(_)), "应处于点胡窗口");
        // 低边际（教学演示口径）：1 番点胡只拿 ~1 分；保听流局查叫 + 自摸 ×6 期望更高 → 建议过
        let d = decide_win_with(&st, rules, Seat(0), 1.0);
        assert!(d.win_ev < 3.0, "1 番点胡期望应很小: {}", d.win_ev);
        assert!(d.draw_net >= 1.0, "保听流局查叫应为正: {}", d.draw_net);
        assert!(!d.take, "早巡小番点胡在低边际下应建议过: {:?}", d.reasons);
        assert!(d.reasons.iter().any(|r| r.contains("过牌继续")));
        // 默认边际（实战口径）：确定收益优先，直接拿分
        let d2 = decide_win(&st, rules, Seat(0));
        assert!(d2.take, "默认边际下应拿分: {:?}", d2.reasons);
    }

    #[test]
    fn ron_is_taken_when_rival_declared_ting() {
        let rules = default_ruleset();
        let mut st = small_fan_tenpai_claim();
        // 对家报听：继续打大概率被先和 → 必须拿分
        st.player_mut(Seat(2)).declared_ting = true;
        let d = decide_win(&st, rules, Seat(0));
        assert!(d.p_other_win > 0.2, "报听家应推高对手先和概率: {}", d.p_other_win);
        assert!(d.take, "有人报听时必须拿分: {:?}", d.reasons);
    }

    #[test]
    fn decision_fields_are_sane() {
        let rules = default_ruleset();
        let st = small_fan_tenpai_claim();
        let d = decide_win(&st, rules, Seat(0));
        assert!(d.p_self_draw >= 0.0 && d.p_self_draw <= 1.0);
        assert!(d.p_other_win >= 0.0 && d.p_other_win <= 1.0);
        assert!(d.p_self_draw + d.p_other_win <= 1.0);
        assert_eq!(d.reasons.len(), 4);
    }
}
