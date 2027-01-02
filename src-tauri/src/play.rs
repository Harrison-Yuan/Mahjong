//! 对局演练命令层（薄封装）：只做状态持有、DTO 转换与 Bot 轮转驱动。
//! 全部规则与结算逻辑在 `mahjong-core`。

use std::sync::Mutex;

use mahjong_core::bot::{Bot, ExpertBot};
use mahjong_core::coach::{self, CoachAdvice};
use mahjong_core::fan::ScoreSheet;
use mahjong_core::hand::{Meld, MeldKind};
use mahjong_core::replay::{self, ReplayRecord, ReplayStats};
use mahjong_core::rules::{ChickenConfig, FanConfig, GangConfig, RuleConfig};
use mahjong_core::settle::{Outcome, Settlement};
use mahjong_core::state::{
    apply, legal_actions, start_hand, Action, ClaimKind, GameEvent, Phase, Seat, TableState,
};
use mahjong_core::tile::{Tile, KIND_COUNT};
use serde::Serialize;
use tauri::State;

use crate::{tile_view, TileView};

#[derive(Default)]
pub struct PlayState {
    table: Mutex<Option<TableState>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeldView {
    pub kind: String,
    pub label: String,
    pub tile: TileView,
    pub is_gang: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscardView {
    pub tile: TileView,
    pub tsumogiri: bool,
}

/// 最近几手弃牌的时间线一项：谁在什么时候打了什么（含摸切），按时间先后排列。
/// 牌河里的牌被碰 / 杠取走后仍然留在这条记录里。
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentDiscardView {
    pub seat: u8,
    pub tile: TileView,
    pub tsumogiri: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayPlayerView {
    pub seat: u8,
    pub is_dealer: bool,
    pub is_current: bool,
    pub is_human: bool,
    pub hand: Vec<TileView>,
    pub hand_count: usize,
    pub melds: Vec<MeldView>,
    pub discards: Vec<DiscardView>,
    pub declared_ting: bool,
    pub has_pass: bool,
    /// 过水：本巡放弃过点胡，到再次摸牌 / 碰杠前不能再点胡
    pub passed_win: bool,
    pub turns: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChickenStateView {
    pub indicator: Option<TileView>,
    pub chicken_tile: Option<TileView>,
    pub gold_yaoji: bool,
    pub gold_wuguji: bool,
    pub first_yaoji_discard: Option<u8>,
    pub first_wuguji_discard: Option<u8>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionOptionView {
    #[serde(rename = "type")]
    pub action_type: String,
    pub label: String,
    pub tile: Option<TileView>,
    pub action: Action,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleLineView {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub kind: String,
    pub fan: u32,
    pub from: Option<u8>,
    pub to: u8,
    pub amount: i64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettlementView {
    pub outcome: String,
    pub outcome_text: String,
    pub winner: Option<u8>,
    pub win_tile: Option<TileView>,
    pub self_draw: bool,
    pub rob_kong: bool,
    pub from: Option<u8>,
    pub fan_sheet: Option<ScoreSheet>,
    pub lines: Vec<SettleLineView>,
    pub net: Vec<i64>,
    pub gang_points: i64,
    pub chicken_points: i64,
    pub ting: Vec<bool>,
    pub next_dealer: u8,
    pub next_lian_zhuang: u8,
    pub indicator: Option<TileView>,
    pub chicken_tile: Option<TileView>,
    pub gold_yaoji: bool,
    pub gold_wuguji: bool,
    pub chajiao: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayStateView {
    pub seed: u64,
    pub ruleset: String,
    pub ruleset_name: String,
    pub dealer: u8,
    pub current: u8,
    pub lian_zhuang: u8,
    pub wall_remaining: usize,
    pub phase: String,
    pub discards_total: u32,
    pub players: Vec<PlayPlayerView>,
    /// 本家刚摸进的那张牌（只在轮到本家出牌时有值，用于把摸牌与理好的手牌分开放）
    pub drawn_tile: Option<TileView>,
    /// 最近 6 手弃牌（含被碰杠取走的），按时间先后排列，最后一项就是“刚打的那张”
    pub recent_discards: Vec<RecentDiscardView>,
    pub chickens: ChickenStateView,
    pub human_actions: Vec<ActionOptionView>,
    pub is_human_turn: bool,
    pub settlement: Option<SettlementView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachWaitView {
    pub tile: TileView,
    pub remaining: u8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachMoveView {
    pub tile: TileView,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    pub is_best: bool,
    pub win_chance_pct: u8,
    pub reasons: Vec<String>,
    pub tenpai_waits: Vec<CoachWaitView>,
    pub danger_score: u8,
    pub danger_label: String,
    /// 约束采样放铳概率 0..=100
    pub deal_in_pct: u8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachRouteReadView {
    pub route_id: String,
    pub label: String,
    pub confidence: u8,
    pub evidence: String,
    pub suit: Option<u8>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachOpponentReadView {
    pub seat: u8,
    pub name: String,
    pub tenpai_score: u8,
    pub tenpai_label: String,
    pub suit_tension: Vec<u8>,
    pub routes: Vec<CoachRouteReadView>,
    pub notes: Vec<String>,
    pub has_pass: bool,
    pub declared_ting: bool,
    pub meld_count: u8,
    /// 座位防守权重：下家 1.15 / 对家 1.0 / 上家 0.9（点炮给下家代价最高）
    pub pressure: f32,
    /// 约束采样：该对手已听牌时，打各牌种被其和牌的条件概率 0..=100（按牌种索引）
    pub conditional_pct: Vec<u8>,
    /// 约束采样：综合放铳概率（听牌概率 × 条件概率）0..=100（按牌种索引）
    pub deal_in_pct: Vec<u8>,
    /// 实际用于统计的合法听牌手牌样本数
    pub samples_used: u16,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableReadView {
    pub stage: u8,
    /// 牌局阶段：开局 / 中盘 / 末盘
    pub stage_label: String,
    /// 该阶段的注意力重点（教练按阶段解释用）
    pub stage_focus: String,
    pub opponents: Vec<CoachOpponentReadView>,
    pub memory: Vec<MemoryItemView>,
    pub memory_summary: String,
    /// 按牌种索引（0..34）的放铳危险度与分档标签
    pub danger_scores: Vec<u8>,
    pub danger_labels: Vec<String>,
    /// 按牌种索引（0..34）的约束采样综合放铳概率 0..=100（三家并集）
    pub danger_deal_in_pct: Vec<u8>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachDrawView {
    pub tile: TileView,
    pub remaining: u8,
    pub hit_pct: u8,
    pub arrive_pct: u8,
    pub why: String,
    pub is_win: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachRouteChanceView {
    pub route_id: String,
    pub label: String,
    pub fan: u32,
    pub distance: i8,
    pub ukeire_total: u16,
    pub arrive_pct: u8,
    pub natural_pct: u8,
    pub edge: f32,
    pub basis: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryItemView {
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub tiles: Vec<TileView>,
    pub seats: Vec<u8>,
    pub weight: u8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachAdviceView {
    pub action: String,
    pub headline: String,
    pub reasons: Vec<String>,
    pub recommended_tiles: Vec<TileView>,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    pub tenpai_waits: Vec<CoachWaitView>,
    pub win_chance_pct: u8,
    pub win_chance_label: String,
    pub win_chance_basis: String,
    pub moves: Vec<CoachMoveView>,
    pub gate_hint: Option<String>,
    pub chicken_hint: Option<String>,
    pub route_hint: Option<String>,
    pub defense_hint: Option<String>,
    pub shape_notes: Vec<String>,
    pub effective_draws: Vec<CoachDrawView>,
    /// 改良牌：摸到后不降向听、但能把形状/进张变好
    pub improvement_draws: Vec<CoachDrawView>,
    pub route_chances: Vec<CoachRouteChanceView>,
    pub memory: Vec<MemoryItemView>,
    pub memory_summary: String,
}

fn opponent_read_view(r: &mahjong_core::read::OpponentRead) -> CoachOpponentReadView {
    CoachOpponentReadView {
        seat: r.seat.0,
        name: r.name.clone(),
        tenpai_score: r.tenpai_score,
        tenpai_label: r.tenpai_label.to_string(),
        suit_tension: r.suit_tension.to_vec(),
        routes: r
            .routes
            .iter()
            .map(|x| CoachRouteReadView {
                route_id: x.route_id.to_string(),
                label: x.label.clone(),
                confidence: x.confidence,
                evidence: x.evidence.clone(),
                suit: x.suit,
            })
            .collect(),
        notes: r.notes.clone(),
        has_pass: r.has_pass,
        declared_ting: r.declared_ting,
        meld_count: r.meld_count,
        pressure: r.pressure,
        conditional_pct: r.conditional_pct.clone(),
        deal_in_pct: r.deal_in_pct.clone(),
        samples_used: r.samples_used,
    }
}

fn memory_item_view(m: &mahjong_core::read::MemoryItem) -> MemoryItemView {
    MemoryItemView {
        kind: m.kind.to_string(),
        title: m.title.clone(),
        detail: m.detail.clone(),
        tiles: m.tiles.iter().copied().map(tile_view).collect(),
        seats: m.seats.clone(),
        weight: m.weight,
    }
}

fn wait_view(w: &(Tile, u8)) -> CoachWaitView {
    CoachWaitView {
        tile: tile_view(w.0),
        remaining: w.1,
    }
}

fn coach_draw_view(d: &mahjong_core::coach::CoachDraw) -> CoachDrawView {
    CoachDrawView {
        tile: tile_view(d.tile),
        remaining: d.remaining,
        hit_pct: d.hit_pct,
        arrive_pct: d.arrive_pct,
        why: d.why.clone(),
        is_win: d.is_win,
    }
}

fn coach_advice_view(adv: &CoachAdvice) -> CoachAdviceView {
    CoachAdviceView {
        action: adv.action.to_string(),
        headline: adv.headline.clone(),
        reasons: adv.reasons.clone(),
        recommended_tiles: adv.recommended_tiles.iter().copied().map(tile_view).collect(),
        shanten_after: adv.shanten_after,
        ukeire_total: adv.ukeire_total,
        tenpai_waits: adv.tenpai_waits.iter().map(wait_view).collect(),
        win_chance_pct: adv.win_chance_pct,
        win_chance_label: adv.win_chance_label.to_string(),
        win_chance_basis: adv.win_chance_basis.clone(),
        moves: adv
            .moves
            .iter()
            .map(|m| CoachMoveView {
                tile: tile_view(m.tile),
                shanten_after: m.shanten_after,
                ukeire_total: m.ukeire_total,
                is_best: m.is_best,
                win_chance_pct: m.win_chance_pct,
                reasons: m.reasons.clone(),
                tenpai_waits: m.tenpai_waits.iter().map(wait_view).collect(),
                danger_score: m.danger_score,
                danger_label: m.danger_label.to_string(),
                deal_in_pct: m.deal_in_pct,
            })
            .collect(),
        gate_hint: adv.gate_hint.clone(),
        chicken_hint: adv.chicken_hint.clone(),
        route_hint: adv.route_hint.clone(),
        defense_hint: adv.defense_hint.clone(),
        shape_notes: adv.shape_notes.clone(),
        effective_draws: adv.effective_draws.iter().map(coach_draw_view).collect(),
        improvement_draws: adv
            .improvement_draws
            .iter()
            .map(coach_draw_view)
            .collect(),
        route_chances: adv
            .route_chances
            .iter()
            .map(|r| CoachRouteChanceView {
                route_id: r.route_id.clone(),
                label: r.label.clone(),
                fan: r.fan,
                distance: r.distance,
                ukeire_total: r.ukeire_total,
                arrive_pct: r.arrive_pct,
                natural_pct: r.natural_pct,
                edge: r.edge,
                basis: r.basis.clone(),
            })
            .collect(),
        memory: adv.memory.iter().map(memory_item_view).collect(),
        memory_summary: adv.memory_summary.clone(),
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FanCatalogView {
    pub ruleset: String,
    pub name: String,
    pub fans: Vec<FanConfig>,
    pub additives: Vec<FanConfig>,
    pub chicken: ChickenConfig,
    pub gang: GangConfig,
}

pub(crate) fn meld_kind_key(kind: MeldKind) -> &'static str {
    match kind {
        MeldKind::Peng => "peng",
        MeldKind::GangMing => "gang_ming",
        MeldKind::GangAn => "gang_an",
        MeldKind::GangBu => "gang_bu",
    }
}

pub(crate) fn meld_view(meld: &Meld) -> MeldView {
    MeldView {
        kind: meld_kind_key(meld.kind).to_string(),
        label: mahjong_core::settle::meld_kind_label(meld.kind).to_string(),
        tile: tile_view(meld.tile),
        is_gang: meld.is_gang(),
    }
}

fn expand_counts(counts: &mahjong_core::tile::TileCounts) -> Vec<TileView> {
    let mut out = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        for _ in 0..counts.count(t) {
            out.push(tile_view(t));
        }
    }
    out
}

fn action_type(action: &Action) -> &'static str {
    match action {
        Action::Discard { .. } => "discard",
        Action::Peng { .. } => "peng",
        Action::GangMing { .. } => "gang_ming",
        Action::GangAn { .. } => "gang_an",
        Action::GangBu { .. } => "gang_bu",
        Action::Win => "win",
        Action::Pass => "pass",
        Action::DeclareTing { .. } => "declare_ting",
    }
}

fn action_tile(action: &Action) -> Option<Tile> {
    match action {
        Action::Discard { tile }
        | Action::Peng { tile }
        | Action::GangMing { tile }
        | Action::GangAn { tile }
        | Action::GangBu { tile } => Some(*tile),
        Action::DeclareTing { discard } => Some(*discard),
        Action::Win | Action::Pass => None,
    }
}

fn action_label(state: &TableState, action: &Action) -> String {
    match action {
        Action::Discard { tile } => format!("打出 {}", tile.label()),
        Action::DeclareTing { discard } => format!("报听并打出 {}", discard.label()),
        Action::Peng { .. } => "碰".into(),
        Action::GangMing { .. } => "点杠".into(),
        Action::GangAn { .. } => "暗杠".into(),
        Action::GangBu { .. } => "补杠".into(),
        Action::Win => match &state.phase {
            Phase::Discard => "自摸".into(),
            Phase::Claim(w) => match w.kind {
                ClaimKind::RobKong => "抢杠胡".into(),
                ClaimKind::Discard { .. } => "胡牌（点胡）".into(),
            },
            Phase::Settled => "和牌".into(),
        },
        Action::Pass => "过".into(),
    }
}

fn settlement_view(s: &Settlement) -> SettlementView {
    let (outcome, outcome_text, winner, win_tile, self_draw, rob_kong, from) = match &s.outcome {
        Outcome::Win {
            winner,
            self_draw,
            rob_kong,
            from,
            win_tile,
        } => {
            let text = if *rob_kong {
                "抢杠胡".to_string()
            } else if *self_draw {
                "自摸".to_string()
            } else {
                "点胡".to_string()
            };
            (
                "win".to_string(),
                text,
                Some(winner.0),
                Some(tile_view(*win_tile)),
                *self_draw,
                *rob_kong,
                from.map(|f| f.0),
            )
        }
        Outcome::Draw => (
            "draw".to_string(),
            if s.chajiao {
                "流局查叫".to_string()
            } else {
                "流局平局".to_string()
            },
            None,
            None,
            false,
            false,
            None,
        ),
    };
    SettlementView {
        outcome,
        outcome_text,
        winner,
        win_tile,
        self_draw,
        rob_kong,
        from,
        fan_sheet: s.fan_sheet.clone(),
        lines: s
            .lines
            .iter()
            .map(|l| SettleLineView {
                id: l.id.clone(),
                label: l.label.clone(),
                detail: l.detail.clone(),
                kind: l.kind.clone(),
                fan: l.fan,
                from: l.from.map(|f| f.0),
                to: l.to.0,
                amount: l.amount,
            })
            .collect(),
        net: s.net.to_vec(),
        gang_points: s.gang_points,
        chicken_points: s.chicken_points,
        ting: s.ting.to_vec(),
        next_dealer: s.next_dealer.0,
        next_lian_zhuang: s.next_lian_zhuang,
        indicator: s.indicator.map(tile_view),
        chicken_tile: s.chicken_tile.map(tile_view),
        gold_yaoji: s.gold_yaoji,
        gold_wuguji: s.gold_wuguji,
        chajiao: s.chajiao,
    }
}

fn play_view(state: &TableState) -> PlayStateView {
    play_view_with_reveal(state, false)
}

fn play_view_with_reveal(state: &TableState, reveal_all: bool) -> PlayStateView {
    let rules = state.rules();
    let acting = state.acting_seat();
    let settled = state.phase == Phase::Settled;
    let players = (0..4u8)
        .map(|i| {
            let seat = Seat(i);
            let p = state.player(seat);
            let reveal = i == 0 || settled || reveal_all;
            PlayPlayerView {
                seat: i,
                is_dealer: state.dealer == seat,
                is_current: acting == Some(seat),
                is_human: i == 0,
                hand: if reveal {
                    expand_counts(&p.hand)
                } else {
                    Vec::new()
                },
                hand_count: p.hand.total() as usize,
                melds: p.melds.iter().map(meld_view).collect(),
                discards: p
                    .discards
                    .iter()
                    .map(|d| DiscardView {
                        tile: tile_view(d.tile),
                        tsumogiri: d.tsumogiri,
                    })
                    .collect(),
                declared_ting: p.declared_ting,
                has_pass: p.has_pass,
                passed_win: p.passed_win,
                turns: p.turns,
            }
        })
        .collect();

    let human_actions: Vec<ActionOptionView> = legal_actions(state, rules, Seat(0))
        .into_iter()
        .map(|action| ActionOptionView {
            action_type: action_type(&action).to_string(),
            label: action_label(state, &action),
            tile: action_tile(&action).map(tile_view),
            action,
        })
        .collect();

    let phase = match &state.phase {
        Phase::Discard => "discard",
        Phase::Claim(_) => "claim",
        Phase::Settled => "settled",
    }
    .to_string();

    let is_human_turn = acting == Some(Seat(0)) && !human_actions.is_empty();
    // 只公开本家刚摸进的那张：碰 / 杠后需出牌但没有摸牌，此时保持 None
    let drawn_tile = match &state.phase {
        Phase::Discard if state.current == Seat(0) => state.drawn_tile.map(tile_view),
        _ => None,
    };
    // 最近几手：从事件流尾部倒着取，被碰杠取走的牌依然在案可查
    let mut recent_discards: Vec<RecentDiscardView> = Vec::new();
    for ev in state.events.iter().rev() {
        if let GameEvent::Discarded {
            seat,
            tile,
            tsumogiri,
        } = ev
        {
            recent_discards.push(RecentDiscardView {
                seat: seat.0,
                tile: tile_view(*tile),
                tsumogiri: *tsumogiri,
            });
            if recent_discards.len() >= 6 {
                break;
            }
        }
    }
    recent_discards.reverse();

    PlayStateView {
        seed: state.seed,
        ruleset: rules.id.clone(),
        ruleset_name: rules.name.clone(),
        dealer: state.dealer.0,
        current: state.current.0,
        lian_zhuang: state.lian_zhuang,
        wall_remaining: state.wall_remaining(),
        phase,
        discards_total: state.discards_total,
        players,
        drawn_tile,
        recent_discards,
        chickens: ChickenStateView {
            indicator: state.chickens.indicator.map(tile_view),
            chicken_tile: state.chickens.chicken_tile.map(tile_view),
            gold_yaoji: state.chickens.gold_yaoji,
            gold_wuguji: state.chickens.gold_wuguji,
            first_yaoji_discard: state.chickens.first_yaoji_discard.map(|s| s.0),
            first_wuguji_discard: state.chickens.first_wuguji_discard.map(|s| s.0),
        },
        human_actions,
        is_human_turn,
        settlement: state.settlement.as_ref().map(settlement_view),
    }
}

/// 让一个 Bot 走一步（轮到本家或已结算时不动），推进成功返回 true。
///
/// 不在这里一口气跑完：由前端逐拍调用 `step_play`，在两拍之间留出停顿，
/// 让玩家看清每一张弃牌（浮标跟着最新弃牌流动）。
fn advance_one_bot(state: &mut TableState) -> bool {
    if state.phase == Phase::Settled {
        return false;
    }
    let Some(seat) = state.acting_seat() else {
        return false;
    };
    if seat == Seat(0) {
        return false;
    }
    let rules = state.rules();
    let bot = ExpertBot::default();
    let action = bot.choose(state, rules, seat);
    apply(state, rules, seat, action).is_ok()
}

/// 开一局对局演练（本家 vs 3 个专家级 Bot），`ruleset` 选择规则预设。
/// 开局若轮到 Bot，由前端调用 `step_play` 逐拍推进。
#[tauri::command]
pub fn start_play(
    seed: Option<u64>,
    ruleset: Option<String>,
    state: State<'_, PlayState>,
) -> PlayStateView {
    let seed = seed.unwrap_or_else(crate::generate_seed);
    let rules = crate::resolve_ruleset(ruleset.as_deref());
    let table = start_hand(rules.id.as_str(), seed, None, 0);
    let view = play_view(&table);
    *state.table.lock().expect("play mutex poisoned") = Some(table);
    view
}

/// 读取当前对局状态。
#[tauri::command]
pub fn get_play_state(state: State<'_, PlayState>) -> Option<PlayStateView> {
    state
        .table
        .lock()
        .expect("play mutex poisoned")
        .as_ref()
        .map(play_view)
}

/// 本家执行一个动作；其余座位由前端调用 `step_play` 逐拍推进。
#[tauri::command]
pub fn play_action(action: Action, state: State<'_, PlayState>) -> Result<PlayStateView, String> {
    let mut guard = state.table.lock().expect("play mutex poisoned");
    let table = guard.as_mut().ok_or_else(|| "尚未开局".to_string())?;
    if table.phase == Phase::Settled {
        return Err("本局已结束".to_string());
    }
    if table.acting_seat() != Some(Seat(0)) {
        return Err("当前不是你的回合".to_string());
    }
    let rules = table.rules();
    apply(table, rules, Seat(0), action).map_err(|e| e.to_string())?;
    Ok(play_view(table))
}

/// 让下一个 Bot 走一步并返回最新状态（轮到本家 / 已结束时原样返回）。
#[tauri::command]
pub fn step_play(state: State<'_, PlayState>) -> Result<PlayStateView, String> {
    let mut guard = state.table.lock().expect("play mutex poisoned");
    let table = guard.as_mut().ok_or_else(|| "尚未开局".to_string())?;
    advance_one_bot(table);
    Ok(play_view(table))
}

/// 实时教练：仅在本家可行动时给出当前最优行动与和牌率参考，否则返回 null。
#[tauri::command]
pub fn get_play_coach(state: State<'_, PlayState>) -> Option<CoachAdviceView> {
    let guard = state.table.lock().expect("play mutex poisoned");
    let table = guard.as_ref()?;
    coach::coach(table, Seat(0)).as_ref().map(coach_advice_view)
}

/// 取当前已结束对局的牌谱（未结算时为 null）。
#[tauri::command]
pub fn get_play_replay(state: State<'_, PlayState>) -> Option<ReplayRecord> {
    let guard = state.table.lock().expect("play mutex poisoned");
    let table = guard.as_ref()?;
    if table.settlement.is_none() {
        return None;
    }
    Some(ReplayRecord::from_state(table))
}

/// 重放牌谱到第 `step` 步，返回该步的牌桌视图（复盘用）。
#[tauri::command]
pub fn replay_at(
    record: ReplayRecord,
    step: usize,
    reveal_all: bool,
) -> Result<PlayStateView, String> {
    let table = replay::replay_to(&record, step).map_err(|e| e.to_string())?;
    Ok(play_view_with_reveal(&table, reveal_all))
}

/// 汇总个人（本家座位 0）对局统计。
#[tauri::command]
pub fn replay_stats(records: Vec<ReplayRecord>) -> ReplayStats {
    replay::summarize(&records, Seat(0))
}

/// 牌桌读牌：依据公开牌面推断对手牌型与每张牌危险度（任何时刻都可查看）。
#[tauri::command]
pub fn get_play_read(state: State<'_, PlayState>) -> Option<TableReadView> {
    let guard = state.table.lock().expect("play mutex poisoned");
    let table = guard.as_ref()?;
    let read = mahjong_core::read::read_table(table, Seat(0));
    let mem = mahjong_core::read::memory_focus(&read);
    Some(TableReadView {
        stage: read.stage,
        stage_label: read.stage_label.to_string(),
        stage_focus: read.stage_focus.to_string(),
        opponents: read.opponents.iter().map(opponent_read_view).collect(),
        memory: mem.items.iter().map(memory_item_view).collect(),
        memory_summary: mem.summary,
        danger_scores: read.danger.iter().map(|d| d.score).collect(),
        danger_labels: read.danger.iter().map(|d| d.label.to_string()).collect(),
        danger_deal_in_pct: read.danger.iter().map(|d| d.deal_in_pct).collect(),
    })
}

/// 牌型图鉴数据（番种 / 附加番 / 鸡 / 豆规则），按所选规则预设返回。
#[tauri::command]
pub fn get_fan_catalog(ruleset: Option<String>) -> FanCatalogView {
    let rules: &RuleConfig = crate::resolve_ruleset(ruleset.as_deref());
    FanCatalogView {
        ruleset: rules.id.clone(),
        name: rules.name.clone(),
        fans: rules.fans.clone(),
        additives: rules.additives.clone(),
        chicken: rules.chicken.clone(),
        gang: rules.gang.clone(),
    }
}
