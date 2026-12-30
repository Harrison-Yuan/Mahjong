//! 牌局状态机（贵阳捉鸡 108 张完整流程）。
//!
//! 职责边界：
//! - 本模块负责发牌、回合推进、动作合法性判定、副露/弃牌/报听/杠/抢杠/鸡牌追踪；
//! - 算番与计分在 `fan`，结算在 `settle`，AI 在 `bot`，彼此通过公开类型协作；
//! - 状态完全由 `seed` + 动作序列决定，可序列化复现（复盘与测试依赖）。

use std::fmt;

use rand::seq::SliceRandom;
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::fan::{score_win, ScoreSheet, WinFlags};
use crate::hand::{HandView, Meld, MeldKind};
use crate::rules::{default_ruleset, find_ruleset, RuleConfig};
use crate::settle::{self, Settlement};
use crate::shanten;
use crate::tenpai;
use crate::tile::{Tile, TileCounts, KIND_COUNT, YAO_JI, WU_GU_JI};
use crate::wall::{build_wall, HAND_SIZE, PLAYERS};

/// 座位：0..=3，出牌顺序为 seat+1（逆时针）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Seat(pub u8);

impl Seat {
    pub const fn new(v: u8) -> Self {
        Seat(v % PLAYERS as u8)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    pub const fn next(self) -> Seat {
        Seat((self.0 + 1) % PLAYERS as u8)
    }

    /// 从 `from` 出发沿出牌顺序（逆时针）到本座位的距离 1..=3。
    pub const fn distance_from(self, from: Seat) -> u8 {
        (self.0 + PLAYERS as u8 - from.0) % PLAYERS as u8
    }
}

impl fmt::Display for Seat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "座位{}", self.0)
    }
}

/// 牌河中的一张弃牌。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DiscardRecord {
    pub tile: Tile,
    /// 摸切（摸到即打）
    pub tsumogiri: bool,
}

/// 单个玩家状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerState {
    pub hand: TileCounts,
    pub melds: Vec<Meld>,
    pub discards: Vec<DiscardRecord>,
    /// 报听
    pub declared_ting: bool,
    /// 通行证（任意杠获得）
    pub has_pass: bool,
    /// 过水：本巡放弃过点胡，到再次摸牌 / 碰杠前不能再点胡
    pub passed_win: bool,
    /// 已出牌次数（首巡判断用）
    pub turns: u32,
}

impl PlayerState {
    pub fn empty() -> Self {
        PlayerState {
            hand: TileCounts::default(),
            melds: Vec::new(),
            discards: Vec::new(),
            declared_ting: false,
            has_pass: false,
            passed_win: false,
            turns: 0,
        }
    }

    pub fn hand_view(&self) -> HandView {
        HandView::new(self.hand, self.melds.clone())
    }

    pub fn meld_count(&self) -> u8 {
        self.melds.len() as u8
    }
}

/// 本局鸡牌状态（冲锋鸡归属、翻牌鸡、金鸡、责任鸡）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChickenRound {
    /// 翻牌指示牌
    pub indicator: Option<Tile>,
    /// 翻出的鸡牌（同花色 +1，9→1）
    pub chicken_tile: Option<Tile>,
    pub gold_yaoji: bool,
    pub gold_wuguji: bool,
    /// 本局首张被弃置的幺鸡 / 乌骨鸡 归属
    pub first_yaoji_discard: Option<Seat>,
    pub first_wuguji_discard: Option<Seat>,
    /// 首张幺鸡 / 乌骨鸡 被碰或杠走的玩家（责任鸡）
    pub yaoji_called_by: Option<Seat>,
    pub wuguji_called_by: Option<Seat>,
}

/// 杠的类型。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GangKind {
    /// 点杠（明杠）
    Ming,
    /// 暗杠（闷豆）
    An,
    /// 补杠（转弯豆）
    Bu,
}

/// 杠记录（结算时按是否听牌判定豆分有效性）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GangRecord {
    pub seat: Seat,
    pub kind: GangKind,
    pub tile: Tile,
    /// 明杠来源玩家
    pub from: Option<Seat>,
}

/// 待表态的申领窗口类型。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClaimKind {
    /// 普通弃牌后的碰/杠/胡窗口；`after_kong` 表示该弃牌来自杠后（杠上炮）
    Discard { after_kong: bool },
    /// 补杠被抢杠窗口
    RobKong,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClaimCandidate {
    pub seat: Seat,
    pub can_win: bool,
    pub can_peng: bool,
    pub can_gang: bool,
}

/// 申领窗口：按优先级依次询问候选座位（胡 > 杠 > 碰，同级按距出牌者最近）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimWindow {
    pub kind: ClaimKind,
    pub tile: Tile,
    pub from: Seat,
    pub candidates: Vec<ClaimCandidate>,
    pub index: usize,
}

impl ClaimWindow {
    pub fn current(&self) -> Option<&ClaimCandidate> {
        self.candidates.get(self.index)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// 轮到 `current` 出牌（已有 14 张结构牌）
    Discard,
    /// 等待申领表态
    Claim(ClaimWindow),
    /// 本局已结算
    Settled,
}

/// 玩家动作。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Discard { tile: Tile },
    Peng { tile: Tile },
    GangMing { tile: Tile },
    GangAn { tile: Tile },
    GangBu { tile: Tile },
    /// 和牌（上下文决定自摸 / 点胡 / 抢杠）
    Win,
    /// 表示放弃申领
    Pass,
    /// 报听并打出指定牌（后续摸打不换牌、不杠）
    DeclareTing { discard: Tile },
}

/// 一条已执行的动作（含执行座位），按时间顺序记录，用于牌谱回放与统计。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionRecord {
    pub seat: Seat,
    pub action: Action,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DrawSource {
    Wall,
    KongReplacement,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameEvent {
    Dealt {
        dealer: Seat,
    },
    Drawn {
        seat: Seat,
        tile: Tile,
        from: DrawSource,
    },
    Discarded {
        seat: Seat,
        tile: Tile,
        tsumogiri: bool,
    },
    Called {
        seat: Seat,
        from: Seat,
        kind: MeldKind,
        tile: Tile,
    },
    Gang {
        seat: Seat,
        kind: GangKind,
        tile: Tile,
    },
    DeclaredTing {
        seat: Seat,
        discard: Tile,
    },
    Won {
        winner: Seat,
        from: Option<Seat>,
        self_draw: bool,
        rob_kong: bool,
    },
    DrawnGame,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleError {
    IllegalAction,
    NotYourTurn,
    GameOver,
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuleError::IllegalAction => write!(f, "非法动作"),
            RuleError::NotYourTurn => write!(f, "未轮到该玩家"),
            RuleError::GameOver => write!(f, "本局已结束"),
        }
    }
}

impl std::error::Error for RuleError {}

/// 一局牌桌的完整状态。
#[derive(Clone, Debug)]
pub struct TableState {
    pub ruleset_id: String,
    pub seed: u64,
    /// 完整牌墙（`wall_head` 之前已发出/摸出）
    pub wall: Vec<Tile>,
    pub wall_head: usize,
    pub dealer: Seat,
    pub current: Seat,
    pub phase: Phase,
    pub players: [PlayerState; PLAYERS],
    pub chickens: ChickenRound,
    pub gangs: Vec<GangRecord>,
    /// 当前庄家已连庄次数（首局为 0）
    pub lian_zhuang: u8,
    /// 本局累计弃牌数（首巡判断）
    pub discards_total: u32,
    /// 当前回合摸到的牌（庄家起手为 None）
    pub drawn_tile: Option<Tile>,
    /// 当前回合是否杠后补牌（杠上开花 / 杠上炮）
    pub after_kong: bool,
    /// 当前玩家是否可自摸/起手和牌（碰牌后为 false）
    pub can_self_draw: bool,
    /// 本局和牌张（结算展示用）
    pub winning_tile: Option<Tile>,
    pub last_action: Option<Action>,
    /// 全部已执行动作（含 Bot），用于牌谱记录与逐步复盘
    pub action_log: Vec<ActionRecord>,
    pub events: Vec<GameEvent>,
    pub settlement: Option<Settlement>,
}

impl TableState {
    pub fn rules(&self) -> &'static RuleConfig {
        find_ruleset(&self.ruleset_id).unwrap_or_else(default_ruleset)
    }

    pub fn acting_seat(&self) -> Option<Seat> {
        match &self.phase {
            Phase::Discard => Some(self.current),
            Phase::Claim(w) => w.current().map(|c| c.seat),
            Phase::Settled => None,
        }
    }

    pub fn wall_remaining(&self) -> usize {
        self.wall.len().saturating_sub(self.wall_head)
    }

    pub fn player(&self, seat: Seat) -> &PlayerState {
        &self.players[seat.index()]
    }

    pub fn player_mut(&mut self, seat: Seat) -> &mut PlayerState {
        &mut self.players[seat.index()]
    }
}

/// 开一局新牌。`dealer` 为 None 时按 seed 随机定庄。
pub fn start_hand(ruleset_id: &str, seed: u64, dealer: Option<Seat>, lian_zhuang: u8) -> TableState {
    let ruleset_id = if find_ruleset(ruleset_id).is_some() {
        ruleset_id.to_string()
    } else {
        default_ruleset().id.clone()
    };

    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut wall = build_wall();
    wall.shuffle(&mut rng);
    let dealer = dealer.unwrap_or_else(|| Seat(rng.gen_range(0..PLAYERS as u8)));

    let mut players: [PlayerState; PLAYERS] = std::array::from_fn(|_| PlayerState::empty());
    let mut cursor = 0usize;
    for _ in 0..HAND_SIZE {
        for p in players.iter_mut() {
            p.hand.add(wall[cursor]);
            cursor += 1;
        }
    }
    players[dealer.index()].hand.add(wall[cursor]);
    cursor += 1;

    let mut events = vec![GameEvent::Dealt { dealer }];
    events.reserve(0);

    TableState {
        ruleset_id,
        seed,
        wall,
        wall_head: cursor,
        dealer,
        current: dealer,
        phase: Phase::Discard,
        players,
        chickens: ChickenRound::default(),
        gangs: Vec::new(),
        lian_zhuang,
        discards_total: 0,
        drawn_tile: None,
        after_kong: false,
        can_self_draw: true,
        winning_tile: None,
        last_action: None,
        action_log: Vec::new(),
        events,
        settlement: None,
    }
}

/// 当前玩家可用的全部合法动作（供 UI / Bot / 校验使用）。
pub fn legal_actions(state: &TableState, rules: &RuleConfig, seat: Seat) -> Vec<Action> {
    let mut out = Vec::new();
    match &state.phase {
        Phase::Settled => return out,
        Phase::Discard => {
            if state.current != seat {
                return out;
            }
            let p = state.player(seat);
            // 自摸 / 起手和
            if state.can_self_draw && self_draw_win_info(state, rules).is_some() {
                out.push(Action::Win);
            }
            if !p.declared_ting {
                // 暗杠
                for kind in 0..KIND_COUNT as u8 {
                    let t = Tile(kind);
                    if p.hand.count(t) == 4 {
                        out.push(Action::GangAn { tile: t });
                    }
                }
                // 补杠
                for meld in &p.melds {
                    if meld.kind == MeldKind::Peng && p.hand.count(meld.tile) >= 1 {
                        out.push(Action::GangBu { tile: meld.tile });
                    }
                }
                // 弃牌
                for kind in 0..KIND_COUNT as u8 {
                    let t = Tile(kind);
                    if p.hand.count(t) > 0 {
                        out.push(Action::Discard { tile: t });
                    }
                }
                // 报听（首巡、打后听牌）
                if p.turns == 0 {
                    for kind in 0..KIND_COUNT as u8 {
                        let t = Tile(kind);
                        if p.hand.count(t) == 0 {
                            continue;
                        }
                        let mut after = p.hand;
                        after.remove(t);
                        let after_hand = HandView::new(after, p.melds.clone());
                        if after_hand.structural_tiles() != 13 {
                            continue;
                        }
                        let flags = WinFlags {
                            has_pass: p.has_pass,
                            ..Default::default()
                        };
                        let visible = after_hand.visible_counts();
                        if !tenpai::waits(&after_hand, &visible, flags, rules).is_empty() {
                            out.push(Action::DeclareTing { discard: t });
                        }
                    }
                }
            } else if let Some(t) = state.drawn_tile {
                // 报听后只能摸切
                out.push(Action::Discard { tile: t });
            }
        }
        Phase::Claim(window) => {
            let Some(c) = window.current() else {
                return out;
            };
            if c.seat != seat {
                return out;
            }
            if c.can_win {
                out.push(Action::Win);
            }
            match window.kind {
                ClaimKind::Discard { .. } => {
                    if c.can_peng {
                        out.push(Action::Peng { tile: window.tile });
                    }
                    if c.can_gang {
                        out.push(Action::GangMing { tile: window.tile });
                    }
                }
                ClaimKind::RobKong => {}
            }
            out.push(Action::Pass);
        }
    }
    out
}

/// 执行一个动作（含合法性校验），返回产生的事件。
pub fn apply(
    state: &mut TableState,
    rules: &RuleConfig,
    seat: Seat,
    action: Action,
) -> Result<Vec<GameEvent>, RuleError> {
    if state.phase == Phase::Settled {
        return Err(RuleError::GameOver);
    }
    let legal = legal_actions(state, rules, seat);
    if !legal.contains(&action) {
        return Err(RuleError::IllegalAction);
    }
    apply_inner(state, rules, seat, action)
}

/// 执行一个已由 `legal_actions` 产生 / 校验过的动作（跳过重复合法性检查）。
///
/// 仅供 Bot 自对弈、批量模拟等性能敏感路径使用；外部入口应使用 [`apply`]。
pub fn apply_trusted(
    state: &mut TableState,
    rules: &RuleConfig,
    seat: Seat,
    action: Action,
) -> Result<Vec<GameEvent>, RuleError> {
    if state.phase == Phase::Settled {
        return Err(RuleError::GameOver);
    }
    apply_inner(state, rules, seat, action)
}

fn apply_inner(
    state: &mut TableState,
    rules: &RuleConfig,
    seat: Seat,
    action: Action,
) -> Result<Vec<GameEvent>, RuleError> {
    let before_len = state.events.len();
    match state.phase.clone() {
        Phase::Discard => {
            if state.current != seat {
                return Err(RuleError::NotYourTurn);
            }
            match action {
                Action::Discard { tile } => {
                    do_discard(state, rules, seat, tile, false);
                }
                Action::DeclareTing { discard } => {
                    state.events.push(GameEvent::DeclaredTing {
                        seat,
                        discard,
                    });
                    do_discard(state, rules, seat, discard, true);
                }
                Action::GangAn { tile } => {
                    execute_gang_an(state, rules, seat, tile);
                }
                Action::GangBu { tile } => {
                    // 先检查抢杠胡
                    let window = build_rob_window(state, rules, seat, tile);
                    if let Some(w) = window {
                        state.phase = Phase::Claim(w);
                    } else {
                        execute_bu_gang(state, rules, seat, tile);
                    }
                }
                Action::Win => {
                    let Some((win_tile, _)) = self_draw_win_info(state, rules) else {
                        return Err(RuleError::IllegalAction);
                    };
                    let input = settle::WinInput {
                        winner: seat,
                        win_tile,
                        from: None,
                        self_draw: true,
                        rob_kong: false,
                        after_kong: state.after_kong,
                    };
                    settle::settle_win(state, rules, &input);
                    state.events.push(GameEvent::Won {
                        winner: seat,
                        from: None,
                        self_draw: true,
                        rob_kong: false,
                    });
                }
                _ => return Err(RuleError::IllegalAction),
            }
        }
        Phase::Claim(window) => {
            let Some(candidate) = window.current().copied() else {
                return Err(RuleError::IllegalAction);
            };
            if candidate.seat != seat {
                return Err(RuleError::NotYourTurn);
            }
            match action {
                Action::Pass => {
                    // 过水：能点胡却选择放弃，到再次摸牌 / 碰杠前不能再点胡
                    if candidate.can_win && rules.furiten.pass_win_block {
                        state.player_mut(seat).passed_win = true;
                    }
                    let mut w = window;
                    w.index += 1;
                    if w.index < w.candidates.len() {
                        state.phase = Phase::Claim(w);
                    } else {
                        match w.kind {
                            ClaimKind::Discard { .. } => {
                                advance_after_discard_window(state, rules, w.from);
                            }
                            ClaimKind::RobKong => {
                                execute_bu_gang(state, rules, w.from, w.tile);
                            }
                        }
                    }
                }
                Action::Win => {
                    match window.kind {
                        ClaimKind::Discard { after_kong } => {
                            // 点胡：和牌张加入胜者暗手后结算
                            state.player_mut(seat).hand.add(window.tile);
                            let input = settle::WinInput {
                                winner: seat,
                                win_tile: window.tile,
                                from: Some(window.from),
                                self_draw: false,
                                rob_kong: false,
                                after_kong,
                            };
                            settle::settle_win(state, rules, &input);
                            state.events.push(GameEvent::Won {
                                winner: seat,
                                from: Some(window.from),
                                self_draw: false,
                                rob_kong: false,
                            });
                        }
                        ClaimKind::RobKong => {
                            state.player_mut(seat).hand.add(window.tile);
                            let input = settle::WinInput {
                                winner: seat,
                                win_tile: window.tile,
                                from: Some(window.from),
                                self_draw: false,
                                rob_kong: true,
                                after_kong: false,
                            };
                            settle::settle_win(state, rules, &input);
                            state.events.push(GameEvent::Won {
                                winner: seat,
                                from: Some(window.from),
                                self_draw: false,
                                rob_kong: true,
                            });
                        }
                    }
                }
                Action::Peng { tile } => {
                    execute_peng(state, rules, seat, tile, window.from);
                }
                Action::GangMing { tile } => {
                    execute_gang_ming(state, rules, seat, tile, window.from);
                }
                _ => return Err(RuleError::IllegalAction),
            }
        }
        Phase::Settled => return Err(RuleError::GameOver),
    }

    state.action_log.push(ActionRecord {
        seat,
        action: action.clone(),
    });
    state.last_action = Some(action);
    Ok(state.events[before_len..].to_vec())
}

/// 当前玩家的自摸和牌信息（和牌张 + 算番单）。庄家起手无摸牌时遍历手牌取最高番。
pub fn self_draw_win_info(state: &TableState, rules: &RuleConfig) -> Option<(Tile, ScoreSheet)> {
    if state.phase != Phase::Discard || !state.can_self_draw {
        return None;
    }
    let seat = state.current;
    let p = state.player(seat);
    let hand = p.hand_view();
    if hand.structural_tiles() != 14 {
        return None;
    }
    // 快速守卫：向听未到 -1 必然不是和牌，避免无谓的拆解与算番
    if shanten::shanten(&p.hand, p.meld_count()) != shanten::WIN_SHANTEN {
        return None;
    }
    let flags = build_win_flags(state, seat, true, None, state.after_kong, false);
    let candidates: Vec<Tile> = match state.drawn_tile {
        Some(t) => vec![t],
        None => (0..KIND_COUNT as u8)
            .map(Tile)
            .filter(|&t| p.hand.count(t) > 0)
            .collect(),
    };
    let mut best: Option<(Tile, ScoreSheet)> = None;
    for t in candidates {
        if let Some(sheet) = score_win(&hand, t, flags, rules) {
            if sheet.can_win_by_self_draw {
                let better = match &best {
                    None => true,
                    Some((_, b)) => sheet.fan_total > b.fan_total,
                };
                if better {
                    best = Some((t, sheet));
                }
            }
        }
    }
    best
}

/// 构造和牌上下文标记（点胡 / 自摸 / 抢杠 / 天胡 / 地胡 / 连庄）。
pub(crate) fn build_win_flags(
    state: &TableState,
    seat: Seat,
    self_draw: bool,
    from: Option<Seat>,
    after_kong: bool,
    rob_kong: bool,
) -> WinFlags {
    let p = state.player(seat);
    let is_dealer = seat == state.dealer;
    WinFlags {
        self_draw,
        after_kong,
        rob_kong,
        declared_ting: p.declared_ting,
        has_pass: p.has_pass,
        heavenly: self_draw && is_dealer && state.discards_total == 0,
        earthly: is_earthly(state, seat, self_draw, from),
        haidi: self_draw && state.wall_remaining() == 0,
        hedi: !self_draw && !rob_kong && state.wall_remaining() == 0,
        lian_zhuang: if is_dealer { state.lian_zhuang } else { 0 },
    }
}

fn is_earthly(state: &TableState, winner: Seat, self_draw: bool, from: Option<Seat>) -> bool {
    if winner == state.dealer {
        return false;
    }
    if self_draw {
        state.player(winner).turns == 0
            && state.discards_total == 1
            && state.player(state.dealer).turns == 1
    } else {
        from == Some(state.dealer)
            && state.discards_total == 1
            && state.player(winner).turns == 0
    }
}

fn discard_win_sheet_for(
    state: &TableState,
    rules: &RuleConfig,
    winner: Seat,
    tile: Tile,
    from: Seat,
    after_kong: bool,
) -> Option<ScoreSheet> {
    let p = state.player(winner);
    let mut counts = p.hand;
    counts.add(tile);
    if shanten::shanten(&counts, p.meld_count()) != shanten::WIN_SHANTEN {
        return None;
    }
    let hand = HandView::new(counts, p.melds.clone());
    let flags = build_win_flags(state, winner, false, Some(from), after_kong, false);
    score_win(&hand, tile, flags, rules)
}

fn rob_win_sheet_for(
    state: &TableState,
    rules: &RuleConfig,
    winner: Seat,
    tile: Tile,
    from: Seat,
) -> Option<ScoreSheet> {
    let p = state.player(winner);
    let mut counts = p.hand;
    counts.add(tile);
    if shanten::shanten(&counts, p.meld_count()) != shanten::WIN_SHANTEN {
        return None;
    }
    let hand = HandView::new(counts, p.melds.clone());
    let flags = build_win_flags(state, winner, false, Some(from), false, true);
    score_win(&hand, tile, flags, rules)
}

/// 弃牌处理：记录牌河、更新鸡牌归属、打开申领窗口或直接推进到下一家摸牌。
fn do_discard(
    state: &mut TableState,
    rules: &RuleConfig,
    seat: Seat,
    tile: Tile,
    declare_ting: bool,
) {
    let tsumogiri = state.drawn_tile == Some(tile);
    {
        let p = state.player_mut(seat);
        p.hand.remove(tile);
        p.discards.push(DiscardRecord { tile, tsumogiri });
        p.turns += 1;
        if declare_ting {
            p.declared_ting = true;
        }
    }
    state.discards_total += 1;
    if tile == YAO_JI && state.chickens.first_yaoji_discard.is_none() {
        state.chickens.first_yaoji_discard = Some(seat);
    }
    if tile == WU_GU_JI && state.chickens.first_wuguji_discard.is_none() {
        state.chickens.first_wuguji_discard = Some(seat);
    }
    let after_kong = state.after_kong;
    state.drawn_tile = None;
    state.can_self_draw = false;
    state.after_kong = false;
    state.events.push(GameEvent::Discarded {
        seat,
        tile,
        tsumogiri,
    });

    // 计算其他座位的申领能力
    let mut candidates: Vec<ClaimCandidate> = Vec::new();
    for s in 0..PLAYERS as u8 {
        let s = Seat(s);
        if s == seat {
            continue;
        }
        let p = state.player(s);
        let can_win = !(rules.furiten.pass_win_block && p.passed_win)
            && discard_win_sheet_for(state, rules, s, tile, seat, after_kong)
                .map(|sh| sh.can_win_by_discard)
                .unwrap_or(false);
        let can_gang = !p.declared_ting && p.hand.count(tile) >= 3;
        let can_peng = !p.declared_ting && p.hand.count(tile) >= 2;
        if can_win || can_gang || can_peng {
            candidates.push(ClaimCandidate {
                seat: s,
                can_win,
                can_peng,
                can_gang,
            });
        }
    }
    candidates.sort_by_key(|c| {
        let rank: u8 = if c.can_win {
            0
        } else if c.can_gang {
            1
        } else {
            2
        };
        (rank, c.seat.distance_from(seat))
    });

    if candidates.is_empty() {
        advance_after_discard_window(state, rules, seat);
    } else {
        state.phase = Phase::Claim(ClaimWindow {
            kind: ClaimKind::Discard { after_kong },
            tile,
            from: seat,
            candidates,
            index: 0,
        });
    }
}

/// 弃牌无人申领（或申领窗口结束）后：下一家摸牌；牌墙耗尽则流局查叫。
fn advance_after_discard_window(state: &mut TableState, rules: &RuleConfig, discarder: Seat) {
    let next = discarder.next();
    if state.wall_head >= state.wall.len() {
        finish_draw(state, rules);
    } else {
        draw_for(state, rules, next, DrawSource::Wall);
    }
}

fn draw_for(state: &mut TableState, rules: &RuleConfig, seat: Seat, source: DrawSource) {
    if state.wall_head >= state.wall.len() {
        finish_draw(state, rules);
        return;
    }
    let tile = state.wall[state.wall_head];
    state.wall_head += 1;
    {
        let p = state.player_mut(seat);
        p.hand.add(tile);
        // 摸牌即解除过水限制
        p.passed_win = false;
    }
    state.current = seat;
    state.drawn_tile = Some(tile);
    state.can_self_draw = true;
    state.after_kong = matches!(source, DrawSource::KongReplacement);
    state.phase = Phase::Discard;
    state.events.push(GameEvent::Drawn { seat, tile, from: source });
}

fn finish_draw(state: &mut TableState, rules: &RuleConfig) {
    settle::settle_draw(state, rules);
    state.events.push(GameEvent::DrawnGame);
}

fn record_chicken_call(state: &mut TableState, tile: Tile, discarder: Seat, caller: Seat) {
    if tile == YAO_JI && state.chickens.first_yaoji_discard == Some(discarder) {
        state.chickens.yaoji_called_by = Some(caller);
    }
    if tile == WU_GU_JI && state.chickens.first_wuguji_discard == Some(discarder) {
        state.chickens.wuguji_called_by = Some(caller);
    }
}

fn execute_peng(
    state: &mut TableState,
    rules: &RuleConfig,
    seat: Seat,
    tile: Tile,
    from: Seat,
) {
    {
        let p = state.player_mut(seat);
        p.hand.remove(tile);
        p.hand.remove(tile);
        p.melds.push(Meld::new(MeldKind::Peng, tile));
        p.passed_win = false;
    }
    record_chicken_call(state, tile, from, seat);
    state.current = seat;
    state.drawn_tile = None;
    state.can_self_draw = false;
    state.after_kong = false;
    state.phase = Phase::Discard;
    state.events.push(GameEvent::Called {
        seat,
        from,
        kind: MeldKind::Peng,
        tile,
    });
    let _ = rules;
}

fn execute_gang_ming(
    state: &mut TableState,
    rules: &RuleConfig,
    seat: Seat,
    tile: Tile,
    from: Seat,
) {
    {
        let p = state.player_mut(seat);
        for _ in 0..3 {
            p.hand.remove(tile);
        }
        p.melds.push(Meld::new(MeldKind::GangMing, tile));
        p.passed_win = false;
        if rules.gang.grants_pass {
            p.has_pass = true;
        }
    }
    state.gangs.push(GangRecord {
        seat,
        kind: GangKind::Ming,
        tile,
        from: Some(from),
    });
    record_chicken_call(state, tile, from, seat);
    state.current = seat;
    state.events.push(GameEvent::Called {
        seat,
        from,
        kind: MeldKind::GangMing,
        tile,
    });
    state.events.push(GameEvent::Gang {
        seat,
        kind: GangKind::Ming,
        tile,
    });
    draw_for(state, rules, seat, DrawSource::KongReplacement);
}

fn execute_gang_an(state: &mut TableState, rules: &RuleConfig, seat: Seat, tile: Tile) {
    {
        let p = state.player_mut(seat);
        for _ in 0..4 {
            p.hand.remove(tile);
        }
        p.melds.push(Meld::new(MeldKind::GangAn, tile));
        p.passed_win = false;
        if rules.gang.grants_pass {
            p.has_pass = true;
        }
    }
    state.gangs.push(GangRecord {
        seat,
        kind: GangKind::An,
        tile,
        from: None,
    });
    state.events.push(GameEvent::Gang {
        seat,
        kind: GangKind::An,
        tile,
    });
    draw_for(state, rules, seat, DrawSource::KongReplacement);
}

fn execute_bu_gang(state: &mut TableState, rules: &RuleConfig, seat: Seat, tile: Tile) {
    {
        let p = state.player_mut(seat);
        p.hand.remove(tile);
        if let Some(meld) = p.melds.iter_mut().find(|m| m.kind == MeldKind::Peng && m.tile == tile)
        {
            meld.kind = MeldKind::GangBu;
        }
        p.passed_win = false;
        if rules.gang.grants_pass {
            p.has_pass = true;
        }
    }
    state.gangs.push(GangRecord {
        seat,
        kind: GangKind::Bu,
        tile,
        from: None,
    });
    state.events.push(GameEvent::Gang {
        seat,
        kind: GangKind::Bu,
        tile,
    });
    draw_for(state, rules, seat, DrawSource::KongReplacement);
}

fn build_rob_window(
    state: &TableState,
    rules: &RuleConfig,
    robber: Seat,
    tile: Tile,
) -> Option<ClaimWindow> {
    let mut candidates = Vec::new();
    for s in 0..PLAYERS as u8 {
        let s = Seat(s);
        if s == robber {
            continue;
        }
        let can_win = !(rules.furiten.pass_win_block && state.player(s).passed_win)
            && rob_win_sheet_for(state, rules, s, tile, robber)
                .map(|sh| sh.can_win_by_discard)
                .unwrap_or(false);
        if can_win {
            candidates.push(ClaimCandidate {
                seat: s,
                can_win: true,
                can_peng: false,
                can_gang: false,
            });
        }
    }
    candidates.sort_by_key(|c| c.seat.distance_from(robber));
    if candidates.is_empty() {
        None
    } else {
        Some(ClaimWindow {
            kind: ClaimKind::RobKong,
            tile,
            from: robber,
            candidates,
            index: 0,
        })
    }
}

/// 判断某玩家当前 13 张结构手牌是否听牌（结算查叫 / 展示用）。
pub fn is_tenpai_player(state: &TableState, rules: &RuleConfig, seat: Seat) -> bool {
    let p = state.player(seat);
    if p.hand_view().structural_tiles() != 13 {
        return false;
    }
    if shanten::shanten(&p.hand, p.meld_count()) != 0 {
        return false;
    }
    let flags = WinFlags {
        has_pass: p.has_pass,
        declared_ting: p.declared_ting,
        ..Default::default()
    };
    let hand = p.hand_view();
    let visible = hand.visible_counts();
    !tenpai::waits(&hand, &visible, flags, rules).is_empty()
}
