//! 机器玩家：`ShantenBot`（最快听牌启发式）与 `ExpertBot`（高手口径：全牌池进张 + 防守 + 报听）。
//!
//! `ShantenBot` 决策顺序：能胡就胡 → 杠/碰仅在"不劣化向听"时执行 → 弃牌取最小向听、最大进张。
//! `ExpertBot` 在其上补齐高手四要素：
//! 1. 进张按全桌可见牌池（自己手牌 + 四家牌河 + 全部副露）扣减；
//! 2. 弃牌考虑放铳危险度（现物 / 缺色雷区 / 副露数 / 报听 / 巡目），越晚盘越保守；
//! 3. 听牌默认报听（报听 +10 番并解锁低番点胡，除非本手先杠）；
//! 4. 碰牌除向听改善外，也接受"向听不变但进张显著变多"的提速碰。
//! 复用 `shanten` / `ukeire` / `tenpai` / `state::legal_actions`，不重复实现规则。

use crate::hand::HandView;
use crate::rules::RuleConfig;
use crate::shanten;
use crate::state::{self, Action, Phase, Seat, TableState};
use crate::tenpai;
use crate::tile::{Tile, TileCounts, KIND_COUNT};
use crate::ukeire;
use crate::fan::WinFlags;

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

// ---------------------------------------------------------------- 专家级 Bot

/// 高手口径 Bot：全牌池进张 + 放铳防守 + 报听 + 提速碰。
/// `pass_margin`：点胡过牌建议所需的期望优势（越大越倾向直接拿分；`f64::MAX` = 从不放过）。
#[derive(Clone, Copy, Debug)]
pub struct ExpertBot {
    pub pass_margin: f64,
}

impl Default for ExpertBot {
    fn default() -> Self {
        ExpertBot {
            pass_margin: crate::decision::DEFAULT_PASS_MARGIN,
        }
    }
}

/// `seat` 视角的全桌可见牌：自己暗手与副露 + 四家牌河 + 对手副露。
pub fn table_visible(state: &TableState, seat: Seat) -> TileCounts {
    let mut v = state.player(seat).hand_view().visible_counts();
    for i in 0..4u8 {
        let p = state.player(Seat(i));
        for d in &p.discards {
            v.add(d.tile);
        }
        if Seat(i) != seat {
            for m in &p.melds {
                for t in m.tiles() {
                    v.add(t);
                }
            }
        }
    }
    v
}

pub struct OppThreat {
    pub declared_ting: bool,
    pub has_pass: bool,
    pub melds: u8,
    pub genbutsu: TileCounts,
    /// 牌河里出现过的花色位掩码
    pub suit_seen: u8,
}

/// 三家对手威胁 + 是否有人报听。
pub fn threats(state: &TableState, seat: Seat) -> (Vec<OppThreat>, bool) {
    let mut out = Vec::with_capacity(3);
    let mut any_ting = false;
    for i in 0..4u8 {
        let s = Seat(i);
        if s == seat {
            continue;
        }
        let p = state.player(s);
        let mut genbutsu = TileCounts::default();
        let mut suit_seen = 0u8;
        for d in &p.discards {
            genbutsu.add(d.tile);
            if d.tile.is_suited() {
                suit_seen |= 1 << d.tile.suit_index();
            }
        }
        if p.declared_ting {
            any_ting = true;
        }
        out.push(OppThreat {
            declared_ting: p.declared_ting,
            has_pass: p.has_pass,
            melds: p.meld_count(),
            genbutsu,
            suit_seen,
        });
    }
    (out, any_ting)
}

/// 巡目进度 0..=100（越大越接近终盘）。
pub fn stage_of(state: &TableState) -> u8 {
    ((1.0 - state.wall_remaining() as f32 / 55.0).clamp(0.0, 1.0) * 100.0) as u8
}

/// 防守折价系数：有人报听最重；否则随巡目加深。
pub fn defense_lambda(stage: u8, any_ting: bool) -> f32 {
    if any_ting {
        0.22
    } else {
        0.06 + 0.10 * stage as f32 / 100.0
    }
}

/// 打 `t` 的放铳危险度 0..=100（启发式，与 read.rs 口径同源但零分配）。
pub fn danger_of(t: Tile, th: &[OppThreat], stage: u8) -> u8 {
    let base: u16 = if !t.is_suited() {
        14
    } else {
        match t.rank() {
            3..=7 => 26,
            2 | 8 => 20,
            _ => 12,
        }
    };
    let mut score = 0u16;
    for o in th {
        if o.genbutsu.count(t) > 0 {
            continue; // 现物：对该家绝对安全
        }
        if o.declared_ting {
            return 100;
        }
        let mut w = (o.melds as u16) * 20 + u16::from(o.has_pass) * 6;
        if w == 0 {
            continue;
        }
        if t.is_suited() && o.suit_seen & (1 << t.suit_index()) == 0 {
            w += 12; // 缺色雷区：该花色几乎没打过
        }
        score += w * base / 26;
    }
    score += (stage as u16) / 12; // 晚盘生张整体略升
    score.min(100) as u8
}

impl Bot for ExpertBot {
    fn choose(&self, state: &TableState, rules: &RuleConfig, seat: Seat) -> Action {
        let legal = state::legal_actions(state, rules, seat);
        if legal.is_empty() {
            return Action::Pass;
        }
        // 胡牌不再无脑执行：比较「现在胡的期望净分」与「过牌继续的期望净分」
        if legal.contains(&Action::Win)
            && crate::decision::decide_win_with(state, rules, seat, self.pass_margin).take
        {
            return Action::Win;
        }
        match &state.phase {
            Phase::Discard => {
                if state.current != seat {
                    return Action::Pass;
                }
                // 暗杠 / 补杠优先（豆分 + 通行证），不劣化向听才做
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
                let visible = table_visible(state, seat);
                // 报听：听牌即报（+10 番与点胡豁免），多个听牌口取剩余和牌张最多者
                if let Some(act) = best_declare(state, rules, seat, &visible, &legal) {
                    return act;
                }
                if let Some(tile) = choose_discard_expert(state, rules, seat, &visible) {
                    let act = Action::Discard { tile };
                    if legal.contains(&act) {
                        return act;
                    }
                }
                discards.first().map(|a| (*a).clone()).unwrap_or(Action::Pass)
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
                            if peng_speeds_up(state, rules, seat, action.clone()) {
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

/// 从 legal 的报听选项中选剩余听牌张最多的一手。
pub fn best_declare(
    state: &TableState,
    rules: &RuleConfig,
    seat: Seat,
    visible: &TileCounts,
    legal: &[Action],
) -> Option<Action> {
    let p = state.player(seat);
    let mut best: Option<(u16, Tile)> = None;
    for a in legal {
        let Action::DeclareTing { discard } = a else { continue };
        let mut c = p.hand;
        c.remove(*discard);
        let after = HandView::new(c, p.melds.clone());
        let flags = WinFlags {
            has_pass: p.has_pass,
            declared_ting: true,
            ..Default::default()
        };
        let rem: u16 = tenpai::waits(&after, visible, flags, rules)
            .iter()
            .map(|w| w.remaining as u16)
            .sum();
        if rem == 0 {
            continue;
        }
        if best.map(|(b, _)| rem > b).unwrap_or(true) {
            best = Some((rem, *discard));
        }
    }
    best.map(|(_, t)| Action::DeclareTing { discard: t })
}

/// 最小向听候选中：进张（全牌池）− 危险度惩罚，越晚盘 / 越有人报听越保守。
fn choose_discard_expert(
    state: &TableState,
    rules: &RuleConfig,
    seat: Seat,
    visible: &TileCounts,
) -> Option<Tile> {
    let p = state.player(seat);
    if p.hand_view().structural_tiles() != 14 {
        return None;
    }
    let open = p.meld_count();
    let mut scored: Vec<(Tile, i8)> = Vec::new();
    let mut min_shanten = i8::MAX;
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        if p.hand.count(t) == 0 {
            continue;
        }
        let mut c = p.hand;
        c.remove(t);
        let s = shanten::shanten(&c, open);
        min_shanten = min_shanten.min(s);
        scored.push((t, s));
    }
    let mut candidates: Vec<Tile> = scored
        .iter()
        .filter(|(_, s)| *s == min_shanten)
        .map(|(t, _)| *t)
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let stage = stage_of(state);
    let (th, any_ting) = threats(state, seat);
    // 即将听牌：按"可兑现的和牌张"打分——无豆且未报听时，平胡口径的点胡被门槛挡住，
    // 可点胡的听牌口（≥5 番或报听豁免）价值约 1.8 倍。
    if min_shanten == 0 {
        let mut best: Option<(f32, Tile)> = None;
        for t in candidates {
            let mut c = p.hand;
            c.remove(t);
            let after = HandView::new(c, p.melds.clone());
            let flags = WinFlags {
                has_pass: p.has_pass,
                declared_ting: p.declared_ting,
                ..Default::default()
            };
            let eff: f32 = tenpai::waits(&after, visible, flags, rules)
                .iter()
                .map(|w| {
                    w.remaining as f32 * if w.by_discard.can_win_by_discard { 1.8 } else { 1.0 }
                })
                .sum();
            if best.map(|(b, _)| eff > b).unwrap_or(true) {
                best = Some((eff, t));
            }
        }
        return best.map(|(_, t)| t);
    }
    // 自己未听但已接近：越晚盘 / 越有人报听越保守
    // fold 模式：对手报听或晚盘多家副露、而自己明显慢（≥2 向听）——
    // 点炮期望损失 > 追牌期望收益，允许退一步向听换绝对安全（现物优先）
    let max_melds = th.iter().map(|o| o.melds).max().unwrap_or(0);
    let folding = min_shanten >= 2 && (any_ting || (stage >= 75 && max_melds >= 3));
    if folding {
        candidates = scored
            .iter()
            .filter(|(_, s)| *s <= min_shanten + 1)
            .map(|(t, _)| *t)
            .collect();
    }
    let lambda: f32 = if folding {
        1.0
    } else {
        defense_lambda(stage, any_ting)
    };
    let uk_weight: f32 = if folding { 0.2 } else { 1.0 };
    let mut best: Option<(f32, Tile)> = None;
    for t in candidates {
        let mut c = p.hand;
        c.remove(t);
        let after = HandView::new(c, p.melds.clone());
        let uk = ukeire::ukeire(&after, visible).total as f32;
        let score = uk * uk_weight - lambda * danger_of(t, &th, stage) as f32;
        if best.map(|(b, _)| score > b).unwrap_or(true) {
            best = Some((score, t));
        }
    }
    best.map(|(_, t)| t)
}

/// 碰牌：向听严格改善，或向听不变但进张明显变多（≥3 张）。
fn peng_speeds_up(state: &TableState, rules: &RuleConfig, seat: Seat, action: Action) -> bool {
    let p = state.player(seat);
    let visible = table_visible(state, seat);
    let before_open = p.meld_count();
    let before_shanten = best_shanten_after_discard(&p.hand, before_open);
    let before_uk = {
        let mut best = 0u16;
        for kind in 0..KIND_COUNT as u8 {
            let t = Tile(kind);
            if p.hand.count(t) == 0 {
                continue;
            }
            let mut c = p.hand;
            c.remove(t);
            let h = HandView::new(c, p.melds.clone());
            if shanten::shanten(&c, before_open) == before_shanten {
                best = best.max(ukeire::ukeire(&h, &visible).total);
            }
        }
        best
    };
    let mut sim = state.clone();
    if state::apply_trusted(&mut sim, rules, seat, action).is_err() {
        return false;
    }
    let q = sim.player(seat);
    let after_open = q.meld_count();
    let after_shanten = best_shanten_after_discard(&q.hand, after_open);
    if after_shanten < before_shanten {
        return true;
    }
    if after_shanten > before_shanten {
        return false;
    }
    let mut best = 0u16;
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        if q.hand.count(t) == 0 {
            continue;
        }
        let mut c = q.hand;
        c.remove(t);
        let h = HandView::new(c, q.melds.clone());
        if shanten::shanten(&c, after_open) == after_shanten {
            best = best.max(ukeire::ukeire(&h, &visible).total);
        }
    }
    best >= before_uk + 3
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::default_ruleset;
    use crate::state::{start_hand, DiscardRecord};

    #[test]
    fn expert_folds_to_genbutsu_against_declared_ting() {
        let rules = default_ruleset();
        let mut st = start_hand(rules.id.as_str(), 5, Some(Seat(0)), 0);
        // 本家 14 张：两组面子 + 若干搭子，孤张 7筒(=15) 与孤张风牌(=27) 同为最小向听候选
        st.player_mut(Seat(0)).hand =
            TileCounts::of(&[0u8, 1, 2, 3, 4, 5, 9, 10, 20, 21, 12, 15, 24, 27].map(Tile));
        st.player_mut(Seat(0)).melds.clear();
        st.player_mut(Seat(0)).turns = 5;
        // 下家报听，且牌河里有 7 筒（现物）
        let p1 = st.player_mut(Seat(1));
        p1.declared_ting = true;
        p1.discards.push(DiscardRecord {
            tile: Tile(15),
            tsumogiri: false,
        });
        st.current = Seat(0);
        st.phase = Phase::Discard;
        let act = ExpertBot::default().choose(&st, rules, Seat(0));
        assert_eq!(
            act,
            Action::Discard { tile: Tile(15) },
            "报听局面应优先打现物 7 筒而不是生张风牌"
        );
    }

    #[test]
    fn expert_takes_ron_when_advice_says_take() {
        let rules = default_ruleset();
        let mut st = start_hand(rules.id.as_str(), 9, Some(Seat(0)), 0);
        // 构造本家已听（大对子 5 番可点胡口径），下家打出可胡张
        st.player_mut(Seat(0)).hand =
            TileCounts::of(&[0u8, 0, 0, 3, 3, 3, 6, 6, 6, 9, 9, 12, 12].map(Tile));
        st.player_mut(Seat(0)).melds.clear();
        let p1 = st.player_mut(Seat(1));
        p1.hand.add(Tile(12));
        st.current = Seat(1);
        st.phase = Phase::Discard;
        state::apply_trusted(&mut st, rules, Seat(1), Action::Discard { tile: Tile(12) })
            .expect("弃牌应合法");
        let legal = state::legal_actions(&st, rules, Seat(0));
        assert!(legal.contains(&Action::Win), "应出现点胡选项");
        let d = crate::decision::decide_win(&st, rules, Seat(0));
        let act = ExpertBot::default().choose(&st, rules, Seat(0));
        if d.take {
            assert_eq!(act, Action::Win, "决策为拿分时应直接点胡");
        } else {
            assert_ne!(act, Action::Win, "决策为过时 Bot 不应胡");
        }
    }
}
