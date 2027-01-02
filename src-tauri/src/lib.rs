//! Tauri 2 薄壳：只做命令转发、DTO 序列化与会话状态保存，麻将逻辑全部在 `mahjong-core`。

mod drill;
mod learn;
mod play;

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use mahjong_core::advisor::{self, ChickenAdvice, DiscardCandidate, FanPotential, HandAnalysis, Route, ShantenInfo};
use mahjong_core::fan::ScoreSheet;
use mahjong_core::hand::HandView;
use mahjong_core::rules::{find_ruleset, RuleConfig};
use mahjong_core::tenpai::Wait;
use mahjong_core::tile::TileCounts;
use mahjong_core::ukeire::Ukeire;
use mahjong_core::{builtin_rulesets, deal, default_ruleset, Dealt, RulesetMeta, Tile};
use serde::Serialize;
use tauri::State;

/// 统一解析前端传来的规则预设 id：未知 / 缺省时回落到默认预设。
pub(crate) fn resolve_ruleset(ruleset: Option<&str>) -> &'static RuleConfig {
    ruleset
        .and_then(find_ruleset)
        .unwrap_or_else(default_ruleset)
}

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
    round: Mutex<Option<(Dealt, &'static RuleConfig)>>,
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

fn analysis_view(dealt: &Dealt, analysis: &HandAnalysis, ruleset: &RuleConfig) -> AnalysisView {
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

fn table_view(dealt: &Dealt, ruleset: &RuleConfig) -> TableView {
    TableView {
        seed: dealt.seed,
        dealer: dealt.dealer,
        wall_remaining: dealt.wall_remaining,
        ruleset: ruleset.id.clone(),
        ruleset_name: ruleset.name.clone(),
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

/// 全部内置规则预设（前端规则选择器用，唯一数据源是 `data/rules/*.toml`）。
#[tauri::command]
fn list_rulesets() -> Vec<RulesetMeta> {
    builtin_rulesets()
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WinGateView {
    pub min_fan_by_discard: u32,
    pub min_fan_by_self_draw: u32,
    pub pass_required_for_low_fan: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChickenRuleView {
    pub yaoji_fan: u32,
    pub wuguji_fan: u32,
    pub gold_yaoji_fan: u32,
    pub gold_wuguji_fan: u32,
    pub next_tile_fan: u32,
    pub chongfeng_yaoji: u32,
    pub chongfeng_wuguji: u32,
    pub zeren_yaoji: u32,
    pub zeren_wuguji: u32,
    pub baoji: bool,
    pub requires_ting: bool,
}

/// 前端展示用的规则预设详情：所有提示文案里的番值 / 门槛 / 鸡豆参数都从这里取，
/// 保证「后端算的」与「前端写的」是同一份数据（唯一数据源 data/rules/*.toml）。
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleDetailView {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub tile_set: String,
    pub win_gate: WinGateView,
    pub requires_pass_for_ron: bool,
    pub furiten_pass_win_block: bool,
    pub gang_grants_pass: bool,
    pub gang_dian_dou: u32,
    pub gang_men_dou: u32,
    pub gang_zhuanwan_dou: u32,
    pub has_chicken: bool,
    pub chicken: ChickenRuleView,
    pub fans: Vec<mahjong_core::rules::FanConfig>,
    pub additives: Vec<mahjong_core::rules::FanConfig>,
}

/// 取某个规则预设的完整详情（缺省 / 未知 id 回落默认预设）。
#[tauri::command]
fn get_ruleset_detail(ruleset: Option<String>) -> RuleDetailView {
    let r = resolve_ruleset(ruleset.as_deref());
    RuleDetailView {
        id: r.id.clone(),
        name: r.name.clone(),
        summary: r.summary.clone(),
        tile_set: r.tile_set_summary(),
        win_gate: WinGateView {
            min_fan_by_discard: r.win_gate.min_fan_by_discard,
            min_fan_by_self_draw: r.win_gate.min_fan_by_self_draw,
            pass_required_for_low_fan: r.win_gate.pass_required_for_low_fan,
        },
        requires_pass_for_ron: r.requires_pass_for_ron(),
        furiten_pass_win_block: r.furiten.pass_win_block,
        gang_grants_pass: r.gang.grants_pass,
        gang_dian_dou: r.gang.dian_dou,
        gang_men_dou: r.gang.men_dou,
        gang_zhuanwan_dou: r.gang.zhuanwan_dou,
        has_chicken: r.has_chicken(),
        chicken: ChickenRuleView {
            yaoji_fan: r.chicken.yaoji_fan,
            wuguji_fan: r.chicken.wuguji_fan,
            gold_yaoji_fan: r.chicken.gold_yaoji_fan,
            gold_wuguji_fan: r.chicken.gold_wuguji_fan,
            next_tile_fan: r.chicken.next_tile_fan,
            chongfeng_yaoji: r.chicken.chongfeng_yaoji,
            chongfeng_wuguji: r.chicken.chongfeng_wuguji,
            zeren_yaoji: r.chicken.zeren_yaoji,
            zeren_wuguji: r.chicken.zeren_wuguji,
            baoji: r.chicken.baoji,
            requires_ting: r.chicken.requires_ting,
        },
        fans: r.fans.clone(),
        additives: r.additives.clone(),
    }
}

/// 随机发牌一局；传入 seed 可复现同一副牌，`ruleset` 选择规则预设（缺省为默认预设）。
#[tauri::command]
fn new_round(seed: Option<u64>, ruleset: Option<String>, state: State<'_, AppState>) -> TableView {
    let seed = seed.unwrap_or_else(generate_seed);
    let rules = resolve_ruleset(ruleset.as_deref());
    let dealt = deal(seed);
    let view = table_view(&dealt, rules);
    *state.round.lock().expect("round mutex poisoned") = Some((dealt, rules));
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
        .map(|(dealt, rules)| table_view(dealt, rules))
}

/// 分析当前牌局本家（座位 0）手牌：向听 / 进张 / 听牌 / 番型潜力 / 打牌建议 / 鸡牌提示。
#[tauri::command]
fn analyze_hand(state: State<'_, AppState>) -> Option<AnalysisView> {
    let guard = state.round.lock().expect("round mutex poisoned");
    let (dealt, rules) = guard.as_ref()?;
    let mut counts = TileCounts::default();
    for &t in &dealt.hands[0] {
        counts.add(t);
    }
    let hand = HandView::from_concealed(counts);
    let flags = mahjong_core::fan::WinFlags::default();
    let analysis = advisor::analyze(&hand, flags, rules);
    Some(analysis_view(dealt, &analysis, rules))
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
            list_rulesets,
            get_ruleset_detail,
            new_round,
            current_table,
            analyze_hand,
            play::start_play,
            play::get_play_state,
            play::play_action,
            play::step_play,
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
