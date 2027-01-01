//! 机器玩家：`ShantenBot`（最快听牌启发式）与 `ExpertBot`（高手口径：全牌池进张 + 防守 + 报听）。
//!
//! `ShantenBot` 决策顺序：能胡就胡 → 杠/碰仅在"不劣化向听"时执行 → 弃牌取最小向听、最大进张。
//! `ExpertBot` 在其上补齐高手四要素：
//! 1. 进张按全桌可见牌池（自己手牌 + 四家牌河 + 全部副露）扣减；
//! 2. 弃牌默认不按放铳危险度扣分（实测防守权重越低越强，默认 `defense_scale = 0`，
//!    见 [`ExpertBot`] 文档；危险度模型仍保留给教学/读牌与消融对照）；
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
/// `seat_scale`：座位差异强度（0 = 三家同权重，1 = 下家 1.15 / 上家 0.9，可放大到 2 做标定）。
/// `gen_discount`：现物的残余风险折扣。`0.0` = 把现物当绝对安全（旧口径）；
/// `0.4` = 实测口径——捉鸡无振听，赢家自己打过的牌照样能和，
/// 实测「放铳牌是赢家现物」占全部放铳的 5% 量级，现物 / 生张 风险比 ≈ 0.28～0.55。
/// `defense_scale`：整体防守权重（危险度惩罚 + 收手）。`1.0` = 旧口径（随巡目抬权重）；
/// `0.0` = 完全无视危险度、也不收手，但保留专家的其余决策（碰、报听、过牌）。
/// **默认 0.0**：`bot_arena` 30000 配对（同种子换座）实测，防守权重单调越低越强——
/// 以旧口径 1.0 为 0 基准（每对 = 两局合计）：scale 0.5 → +0.46、0.4 → +0.48、
/// 0.25 → +0.55、0.1 → +0.48、0 → **+0.99（t=6.24）**；只在报听时防守 → +0.37（t=2.37，
/// 反向实测 −0.12），仍显著不如完全关闭（0 vs 报听才防：+0.71，t=4.82）。
/// 机理：捉鸡独胜制 + 平均 9.1 手终局 + 报听仅 0.03 次/局，危险度几乎不 bind；
/// 而慢一巡丢掉的是先下叫权利，赔率结构不奖励重防守。
/// `defense_ting_only`：消融档，只在有人报听时才启用防守权重；默认 `false`（配合默认 scale 0 无作用）。
#[derive(Clone, Copy, Debug)]
pub struct ExpertBot {
    pub pass_margin: f64,
    pub seat_scale: f32,
    pub gen_discount: f32,
    pub defense_scale: f32,
    pub defense_ting_only: bool,
}

impl Default for ExpertBot {
    fn default() -> Self {
        ExpertBot {
            pass_margin: crate::decision::DEFAULT_PASS_MARGIN,
            seat_scale: 1.0,
            gen_discount: 0.4,
            defense_scale: 0.0,
            defense_ting_only: false,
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
    /// 座位压力（下家 1.15 / 对家 1.0 / 上家 0.9），见 [`crate::phase::seat_pressure`]
    pub pressure: f32,
    /// 现物折扣（0 = 当作绝对安全）
    pub gen_discount: f32,
    /// 整体防守权重（0 = 完全无视危险度，消融实验用）
    pub defense_scale: f32,
    /// 相对本家的座位（用于按家输出危险度）
    pub seat: Seat,
}

/// 三家对手威胁 + 是否有人报听（默认座位强度 1.0、现物折扣按实测口径）。
pub fn threats(state: &TableState, seat: Seat) -> (Vec<OppThreat>, bool) {
    threats_full(state, seat, 1.0, ExpertBot::default().gen_discount, 1.0)
}

/// 同上，但可调节座位差异强度（0 = 三家同权重，用于 A/B 标定）。
pub fn threats_scaled(state: &TableState, seat: Seat, scale: f32) -> (Vec<OppThreat>, bool) {
    threats_full(state, seat, scale, ExpertBot::default().gen_discount, 1.0)
}

/// 完整口径：座位强度 + 现物折扣都可调，供竞技场 A/B 与教学题复算使用。
pub fn threats_with(
    state: &TableState,
    seat: Seat,
    scale: f32,
    gen_discount: f32,
) -> (Vec<OppThreat>, bool) {
    threats_full(state, seat, scale, gen_discount, 1.0)
}

/// 在 [`threats_with`] 之上再加一档整体防守权重（`defense_scale`，消融实验用）。
pub fn threats_full(
    state: &TableState,
    seat: Seat,
    scale: f32,
    gen_discount: f32,
    defense_scale: f32,
) -> (Vec<OppThreat>, bool) {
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
            pressure: crate::phase::seat_pressure_scaled(seat, s, scale),
            gen_discount,
            defense_scale,
            seat: s,
        });
    }
    (out, any_ting)
}

/// 巡目进度 0..=100（越大越接近终盘）；统一取 [`crate::phase`] 的口径。
pub fn stage_of(state: &TableState) -> u8 {
    crate::phase::progress_of(state.wall_remaining())
}

/// 防守折价系数：有人报听最重；否则随巡目加深。
pub fn defense_lambda(stage: u8, any_ting: bool) -> f32 {
    crate::phase::defense_lambda(stage, any_ting)
}

/// 打 `t` 的放铳危险度 0..=100（启发式，与 read.rs 口径同源但零分配）。
/// 逐家累加时按座位压力加权：点炮给下家的代价最高。
/// 现物按 `gen_discount` 打折而不是直接归零——捉鸡没有振听，对手自己丢过的牌照样能和。
pub fn danger_of(t: Tile, th: &[OppThreat], stage: u8) -> u8 {
    let base: f32 = if !t.is_suited() {
        14.0
    } else {
        match t.rank() {
            3..=7 => 26.0,
            2 | 8 => 20.0,
            _ => 12.0,
        }
    };
    let mut score = 0f32;
    let mut ting_floor = 0f32;
    for o in th {
        let is_gen = o.genbutsu.count(t) > 0;
        if o.declared_ting {
            // 已报听：非现物一票否决；现物仍留残余风险（无振听），折扣为 0 时退回旧口径
            ting_floor = ting_floor.max(if is_gen && o.gen_discount > 0.0 {
                100.0 * o.gen_discount
            } else if is_gen {
                continue;
            } else {
                100.0
            });
            // 不能在这里直接 return 100：末尾还要乘消融开关，提前返回会让「关掉防守」失效
            continue;
        }
        if is_gen && o.gen_discount <= 0.0 {
            continue; // 旧口径：现物＝绝对安全
        }
        let mut w = o.melds as f32 * 20.0 + f32::from(o.has_pass) * 6.0;
        if w == 0.0 {
            continue;
        }
        if t.is_suited() && o.suit_seen & (1 << t.suit_index()) == 0 {
            w += 12.0; // 缺色雷区：该花色几乎没打过
        }
        let gen_factor = if is_gen { o.gen_discount } else { 1.0 };
        score += w * base / 26.0 * o.pressure * gen_factor;
    }
    let raw = (score + stage as f32 / 12.0).max(ting_floor).min(100.0);
    // 消融开关：整体防守权重 0 → 危险度恒为 0（Bot 退化成纯进攻），1 → 现行口径
    let guard = th.iter().map(|o| o.defense_scale).fold(1.0f32, f32::min);
    (raw * guard).clamp(0.0, 100.0).round() as u8
}

/// 只按「某一家」算危险度（防守教学题用：给下家和给上家不是一回事）。
pub fn danger_vs_seat(t: Tile, opp: &OppThreat, stage: u8) -> u8 {
    danger_of(t, std::slice::from_ref(opp), stage)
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
                if let Some(tile) =
                    choose_discard_expert(state, rules, seat, &visible, self)
                {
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

/// 最小向听候选中：进张（全牌池）− 危险度惩罚。默认 `defense_scale = 0` 时惩罚与收手都关闭；
/// 只有显式打开消融档才回到「越晚盘 / 越有人报听越保守」的旧口径。
fn choose_discard_expert(
    state: &TableState,
    rules: &RuleConfig,
    seat: Seat,
    visible: &TileCounts,
    bot: &ExpertBot,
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
    let (th, any_ting) =
        threats_full(state, seat, bot.seat_scale, bot.gen_discount, bot.defense_scale);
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
    // fold 模式：对手报听或末盘多家副露、而自己明显慢（≥2 向听）——
    // 点炮期望损失 > 追牌期望收益，允许退一步向听换绝对安全（现物优先）
    let clock = crate::phase::Clock::of(state);
    let max_melds = th.iter().map(|o| o.melds).max().unwrap_or(0);
    let defense_on = bot.defense_scale > 0.0 && (!bot.defense_ting_only || any_ting);
    let folding = defense_on
        && crate::phase::fold_allowed(clock.stage, min_shanten, max_melds, any_ting);
    if folding {
        candidates = scored
            .iter()
            .filter(|(_, s)| *s <= min_shanten + 1)
            .map(|(t, _)| *t)
            .collect();
    }
    let lambda: f32 = if !defense_on {
        0.0
    } else if folding {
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
    fn danger_of_weighs_next_player_above_previous_player() {
        let mk = |seat: Seat, viewer: Seat| OppThreat {
            declared_ting: false,
            has_pass: false,
            melds: 2,
            genbutsu: TileCounts::default(),
            suit_seen: 0b111, // 三门都打过：不触发缺色雷区，只看座位
            pressure: crate::phase::seat_pressure(viewer, seat),
            gen_discount: 0.0,
            defense_scale: 1.0,
            seat,
        };
        let t = Tile::from_suited(0, 5);
        let vs_next = danger_of(t, &[mk(Seat(1), Seat(0))], 40);
        let vs_across = danger_of(t, &[mk(Seat(2), Seat(0))], 40);
        let vs_prev = danger_of(t, &[mk(Seat(3), Seat(0))], 40);
        assert!(
            vs_next > vs_across && vs_across > vs_prev,
            "同样的威胁，点炮给下家应最贵：下 {vs_next} / 对 {vs_across} / 上 {vs_prev}"
        );
        // 现物对任何一家都近乎绝对安全，不因座位而变贵
        let mut gen = TileCounts::default();
        gen.add(t);
        let safe = danger_of(t, &[OppThreat { genbutsu: gen, ..mk(Seat(1), Seat(0)) }], 40);
        assert!(safe <= 5, "现物只应带晚盘底分，实际 {safe}");
        // 已报听的家一票否决，与座位无关
        let ting = danger_of(
            t,
            &[OppThreat {
                declared_ting: true,
                ..mk(Seat(3), Seat(0))
            }],
            0,
        );
        assert_eq!(ting, 100);
    }

    #[test]
    fn defense_scale_zero_blanks_out_danger() {
        // 消融口径：defense_scale = 0 时危险度必须恒为 0，否则「关掉防守」的对照实验不成立
        let mk = |guard: f32| OppThreat {
            declared_ting: true,
            has_pass: true,
            melds: 4,
            genbutsu: TileCounts::default(),
            suit_seen: 0,
            pressure: 1.15,
            gen_discount: 0.4,
            defense_scale: guard,
            seat: Seat(1),
        };
        let t = Tile::from_suited(1, 5);
        assert_eq!(danger_of(t, &[mk(0.0)], 90), 0, "关掉防守后不该有任何危险度");
        assert_eq!(danger_of(t, &[mk(1.0)], 90), 100, "报听 + 正常口径应一票否决");
        // 空威胁表不改变口径（fold 起点必须是 1.0）
        assert_eq!(danger_of(t, &[], 0), 0);
    }

    #[test]
    fn expert_folds_to_genbutsu_against_declared_ting() {
        // 默认已有 defense_scale = 0（防守在捉鸡是净亏，见 ExpertBot 文档），
        // 这里显式打开旧口径以继续覆盖「收手打现物」这条路径
        let bot = ExpertBot { defense_scale: 1.0, ..ExpertBot::default() };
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
        let act = bot.choose(&st, rules, Seat(0));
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
