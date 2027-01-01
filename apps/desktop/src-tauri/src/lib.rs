//! Tauri 2 薄壳：只做命令转发、DTO 序列化与会话状态保存，麻将逻辑全部在 `mahjong-core`。

mod drill;
mod learn;
mod play;

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use mahjong_core::advisor::{self, ChickenAdvice, DiscardCandidate, FanPotential, HandAnalysis, Route, ShantenInfo};
use mahjong_core::fan::ScoreSheet;
use mahjong_core::hand::HandView;
use mahjong_core::tenpai::Wait;
use mahjong_core::tile::TileCounts;
use mahjong_core::ukeire::Ukeire;
use mahjong_core::{builtin_rulesets, deal, default_ruleset, Dealt, Tile};
use serde::Serialize;
use tauri::State;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TileView {
    pub index: u8,
    pub suit: String,
    pub rank: u8,
    pub label: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerView {
    pub seat: u8,
    pub is_dealer: bool,
    pub hand: Vec<TileView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableView {
    pub seed: u64,
    pub dealer: u8,
    pub wall_remaining: usize,
    pub ruleset: String,
    pub ruleset_name: String,
    pub players: Vec<PlayerView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UkeireTileView {
    pub tile: TileView,
    pub remaining: u8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UkeireView {
    pub total: u16,
    pub tiles: Vec<UkeireTileView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitView {
    pub tile: TileView,
    pub remaining: u8,
    pub by_discard: ScoreSheet,
    pub by_self_draw: ScoreSheet,
    pub winnable: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShantenView {
    pub standard: i8,
    pub seven_pairs: Option<i8>,
    pub best: i8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FanPotentialView {
    pub fan_id: String,
    pub name: String,
    pub value: u32,
    pub progress: f32,
    pub distance: i8,
    pub note: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReasonView {
    pub code: String,
    pub text: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscardCandidateView {
    pub tile: TileView,
    pub shanten_after: i8,
    pub ukeire: UkeireView,
    pub ev: f32,
    pub reasons: Vec<ReasonView>,
    pub tenpai: Vec<WaitView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteView {
    pub name: String,
    pub fan_id: Option<String>,
    pub shanten: i8,
    pub ukeire_total: u16,
    pub expected_fan_min: u32,
    pub expected_fan_max: u32,
    pub note: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChickenView {
    pub yaoji_count: u8,
    pub wuguji_count: u8,
    pub potential_fan: u32,
    pub notes: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisView {
    pub seed: u64,
    pub ruleset: String,
    pub ruleset_name: String,
    pub structural_tiles: u16,
    pub winning: bool,
    pub shanten: ShantenView,
    pub ukeire: UkeireView,
    pub tenpai: Vec<WaitView>,
    pub fan_potential: Vec<FanPotentialView>,
    pub discard_advice: Vec<DiscardCandidateView>,
    pub routes: Vec<RouteView>,
    pub chicken: ChickenView,
}

struct AppState {
    round: Mutex<Option<Dealt>>,
}

pub(crate) fn tile_view(t: Tile) -> TileView {
    TileView {
        index: t.0,
        suit: t.suit().as_str().to_string(),
        rank: t.rank(),
        label: t.label(),
    }
}

fn ukeire_view(u: &Ukeire) -> UkeireView {
    UkeireView {
        total: u.total,
        tiles: u
            .tiles
            .iter()
            .map(|t| UkeireTileView {
                tile: tile_view(t.tile),
                remaining: t.remaining,
            })
            .collect(),
    }
}

fn wait_view(w: &Wait) -> WaitView {
    WaitView {
        tile: tile_view(w.tile),
        remaining: w.remaining,
        by_discard: w.by_discard.clone(),
        by_self_draw: w.by_self_draw.clone(),
        winnable: w.winnable(),
    }
}

fn shanten_view(s: &ShantenInfo) -> ShantenView {
    ShantenView {
        standard: s.standard,
        seven_pairs: s.seven_pairs,
        best: s.best,
    }
}

fn potential_view(p: &FanPotential) -> FanPotentialView {
    FanPotentialView {
        fan_id: p.fan_id.clone(),
        name: p.name.clone(),
        value: p.value,
        progress: p.progress,
        distance: p.distance,
        note: p.note.clone(),
    }
}

fn candidate_view(c: &DiscardCandidate) -> DiscardCandidateView {
    DiscardCandidateView {
        tile: tile_view(c.tile),
        shanten_after: c.shanten_after,
        ukeire: ukeire_view(&c.ukeire),
        ev: c.ev,
        reasons: c
            .reasons
            .iter()
            .map(|r| ReasonView {
                code: r.code.clone(),
                text: r.text.clone(),
            })
            .collect(),
        tenpai: c.tenpai.iter().map(wait_view).collect(),
    }
}

fn route_view(r: &Route) -> RouteView {
    RouteView {
        name: r.name.clone(),
        fan_id: r.fan_id.clone(),
        shanten: r.shanten,
        ukeire_total: r.ukeire_total,
        expected_fan_min: r.expected_fan.0,
        expected_fan_max: r.expected_fan.1,
        note: r.note.clone(),
    }
}

fn chicken_view(c: &ChickenAdvice) -> ChickenView {
    ChickenView {
        yaoji_count: c.yaoji_count,
        wuguji_count: c.wuguji_count,
        potential_fan: c.potential_fan,
        notes: c.notes.clone(),
    }
}

fn analysis_view(dealt: &Dealt, analysis: &HandAnalysis) -> AnalysisView {
    let ruleset = default_ruleset();
    AnalysisView {
        seed: dealt.seed,
        ruleset: ruleset.id.clone(),
        ruleset_name: ruleset.name.clone(),
        structural_tiles: analysis.structural_tiles,
        winning: analysis.winning,
        shanten: shanten_view(&analysis.shanten),
        ukeire: ukeire_view(&analysis.ukeire),
        tenpai: analysis.tenpai.iter().map(wait_view).collect(),
        fan_potential: analysis.fan_potential.iter().map(potential_view).collect(),
        discard_advice: analysis
            .discard_advice
            .iter()
            .map(candidate_view)
            .collect(),
        routes: analysis.routes.iter().map(route_view).collect(),
        chicken: chicken_view(&analysis.chicken),
    }
}

fn table_view(dealt: &Dealt) -> TableView {
    let ruleset = builtin_rulesets()
        .into_iter()
        .find(|r| r.is_default)
        .expect("默认规则预设缺失");

    TableView {
        seed: dealt.seed,
        dealer: dealt.dealer,
        wall_remaining: dealt.wall_remaining,
        ruleset: ruleset.id,
        ruleset_name: ruleset.name,
        players: (0..dealt.hands.len())
            .map(|seat| PlayerView {
                seat: seat as u8,
                is_dealer: seat as u8 == dealt.dealer,
                hand: dealt.hands[seat].iter().copied().map(tile_view).collect(),
            })
            .collect(),
    }
}

/// 生成一个 JS 安全整数范围内的随机种子（< 2^53）。
pub(crate) fn generate_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    (nanos as u64) % 10_000_000_000
}

/// 随机发牌一局；传入 seed 可复现同一副牌。
#[tauri::command]
fn new_round(seed: Option<u64>, state: State<'_, AppState>) -> TableView {
    let seed = seed.unwrap_or_else(generate_seed);
    let dealt = deal(seed);
    let view = table_view(&dealt);
    *state.round.lock().expect("round mutex poisoned") = Some(dealt);
    view
}

/// 读取当前牌局（未发牌时为 null）。
#[tauri::command]
fn current_table(state: State<'_, AppState>) -> Option<TableView> {
    state
        .round
        .lock()
        .expect("round mutex poisoned")
        .as_ref()
        .map(table_view)
}

/// 分析当前牌局本家（座位 0）手牌：向听 / 进张 / 听牌 / 番型潜力 / 打牌建议 / 鸡牌提示。
#[tauri::command]
fn analyze_hand(state: State<'_, AppState>) -> Option<AnalysisView> {
    let guard = state.round.lock().expect("round mutex poisoned");
    let dealt = guard.as_ref()?;
    let mut counts = TileCounts::default();
    for &t in &dealt.hands[0] {
        counts.add(t);
    }
    let hand = HandView::from_concealed(counts);
    let ruleset = default_ruleset();
    let flags = mahjong_core::fan::WinFlags::default();
    let analysis = advisor::analyze(&hand, flags, ruleset);
    Some(analysis_view(dealt, &analysis))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState {
            round: Mutex::new(None),
        })
        .manage(play::PlayState::default())
        .manage(drill::DrillState::default())
        .invoke_handler(tauri::generate_handler![
            new_round,
            current_table,
            analyze_hand,
            play::start_play,
            play::get_play_state,
            play::play_action,
            play::get_play_coach,
            play::get_play_read,
            play::get_fan_catalog,
            play::get_play_replay,
            play::replay_at,
            play::replay_stats,
            learn::get_curriculum,
            drill::next_drill,
            drill::drill_profile,
            drill::answer_drill
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
