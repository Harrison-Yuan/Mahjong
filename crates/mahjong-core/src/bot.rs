//! 机器玩家：`ShantenBot`（最快听牌启发式），用于对局演练与自对弈回归。
//!
//! 决策顺序：能胡就胡 → 杠/碰仅在"不劣化向听"时执行 → 弃牌取最小向听、最大进张。
//! 复用 `shanten` / `ukeire` / `state::legal_actions`，不重复实现规则。

use crate::hand::HandView;
use crate::rules::RuleConfig;
use crate::shanten;
use crate::state::{self, Action, Phase, Seat, TableState};
use crate::tile::{Tile, TileCounts, KIND_COUNT};
use crate::ukeire;

pub trait Bot {
    fn choose(&self, state: &TableState, rules: &RuleConfig, seat: Seat) -> Action;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ShantenBot;

impl Bot for ShantenBot {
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
                // 暗杠 / 补杠：不劣化向听才做（杠同时获得通行证与豆分）
                for action in &legal {
                    if matches!(action, Action::GangAn { .. } | Action::GangBu { .. })
                        && action_keeps_or_improves(state, rules, seat, action.clone())
                    {
                        return action.clone();
                    }
                }
                let discards: Vec<&Action> = legal
                    .iter()
                    .filter(|a| matches!(a, Action::Discard { .. }))
                    .collect();
                if discards.len() == 1 {
                    return discards[0].clone();
                }
                if let Some(tile) = choose_discard(state, seat) {
                    let act = Action::Discard { tile };
                    if legal.contains(&act) {
                        return act;
                    }
                }
                if let Some(a) = discards.first() {
                    return (*a).clone();
                }
                Action::Pass
            }
            Phase::Claim(_) => {
                for action in &legal {
                    match action {
                        Action::GangMing { .. } => {
                            if action_keeps_or_improves(state, rules, seat, action.clone()) {
                                return action.clone();
                            }
                        }
                        Action::Peng { .. } => {
                            if peng_is_good(state, rules, seat, action.clone()) {
                                return action.clone();
                            }
                        }
                        _ => {}
                    }
                }
                Action::Pass
            }
            Phase::Settled => Action::Pass,
        }
    }
}

/// 当前（未动作前）手牌的最优向听：14 张取最优弃牌后的向听，13 张直接计算。
fn current_best_shanten(state: &TableState, seat: Seat) -> i8 {
    let p = state.player(seat);
    if p.hand_view().structural_tiles() == 14 {
        best_shanten_after_discard(&p.hand, p.meld_count())
    } else {
        shanten::shanten(&p.hand, p.meld_count())
    }
}

fn best_shanten_after_discard(hand: &TileCounts, open_melds: u8) -> i8 {
    let mut best = 8i8;
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        if hand.count(t) == 0 {
            continue;
        }
        let mut c = *hand;
        c.remove(t);
        best = best.min(shanten::shanten(&c, open_melds));
    }
    best
}

/// 模拟执行动作后，比较"最优弃牌后向听"是否不劣于当前。
fn action_keeps_or_improves(
    state: &TableState,
    rules: &RuleConfig,
    seat: Seat,
    action: Action,
) -> bool {
    let before = current_best_shanten(state, seat);
    let mut sim = state.clone();
    if state::apply_trusted(&mut sim, rules, seat, action).is_err() {
        return false;
    }
    let p = sim.player(seat);
    match &sim.phase {
        Phase::Settled => true,
        Phase::Discard if sim.current == seat && p.hand_view().structural_tiles() == 14 => {
            best_shanten_after_discard(&p.hand, p.meld_count()) <= before
        }
        // 补杠引出了抢杠窗口：保守放弃，避免被抢
        Phase::Claim(_) => false,
        _ => false,
    }
}

fn peng_is_good(state: &TableState, rules: &RuleConfig, seat: Seat, action: Action) -> bool {
    let before = current_best_shanten(state, seat);
    let mut sim = state.clone();
    if state::apply_trusted(&mut sim, rules, seat, action).is_err() {
        return false;
    }
    let p = sim.player(seat);
    best_shanten_after_discard(&p.hand, p.meld_count()) < before
}

fn choose_discard(state: &TableState, seat: Seat) -> Option<Tile> {
    let p = state.player(seat);
    if p.hand_view().structural_tiles() != 14 {
        return None;
    }
    let open = p.meld_count();
    // 第一趟：只保留向听最小的弃牌候选，避免对明显退步的牌计算进张
    let mut min_shanten = i8::MAX;
    let mut candidates: Vec<Tile> = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        if p.hand.count(t) == 0 {
            continue;
        }
        let mut c = p.hand;
        c.remove(t);
        let s = shanten::shanten(&c, open);
        if s < min_shanten {
            min_shanten = s;
            candidates.clear();
            candidates.push(t);
        } else if s == min_shanten {
            candidates.push(t);
        }
    }
    if candidates.is_empty() {
        return None;
    }
    // 第二趟：同向听候选中取进张最多者
    let visible = p.hand_view().visible_counts();
    let mut best: Option<(u16, Tile)> = None;
    for t in candidates {
        let mut c = p.hand;
        c.remove(t);
        let after_hand = HandView::new(c, p.melds.clone());
        let uk = ukeire::ukeire(&after_hand, &visible).total;
        if best.map(|(bu, _)| uk > bu).unwrap_or(true) {
            best = Some((uk, t));
        }
    }
    best.map(|(_, t)| t)
}
