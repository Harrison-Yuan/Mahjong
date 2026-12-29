//! 新手专项练习命令层：出题 / 判分（逻辑与解释全部在 mahjong-core::drill）。

use std::sync::Mutex;

use mahjong_core::drill::{self, Drill, DrillKind, RouteKind};
use mahjong_core::shanten;
use mahjong_core::tile::Tile;
use serde::Serialize;
use tauri::State;

use crate::{tile_view, TileView};

#[derive(Default)]
pub struct DrillState {
    current: Mutex<Option<Drill>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrillQuestionView {
    pub kind: String,
    pub tiles: Vec<TileView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShantenGroupView {
    pub tiles: Vec<TileView>,
    pub kind: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShantenFeedbackView {
    pub correct: bool,
    pub answer_bucket: u8,
    pub answer_exact: i8,
    pub melds: u8,
    pub taatsu: u8,
    pub pair: u8,
    pub meld_groups: Vec<ShantenGroupView>,
    pub taatsu_groups: Vec<ShantenGroupView>,
    pub pair_group: Option<Vec<TileView>>,
    pub leftovers: Vec<TileView>,
    pub shape_notes: Vec<String>,
    pub message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscardCandidateView {
    pub tile: TileView,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    pub is_best: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscardFeedbackView {
    pub quality: String,
    pub correct: bool,
    pub message: String,
    pub chosen: DiscardCandidateView,
    pub best_discards: Vec<TileView>,
    pub best_shanten: i8,
    pub candidates: Vec<DiscardCandidateView>,
    pub shape_notes: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteOptionView {
    pub route: String,
    pub label: String,
    pub value: u32,
    pub distance: i8,
    pub progress: f32,
    pub available: bool,
    pub arrive_pct: u8,
    pub natural_pct: u8,
    pub edge: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteFeedbackView {
    pub correct: bool,
    pub chosen: String,
    /// 应瞄准的牌型
    pub target: String,
    pub target_label: String,
    /// 实测值得改做的牌型（平胡速攻 = 按最快向听打）
    pub action: String,
    pub action_label: String,
    pub best_shanten: i8,
    pub message: String,
    pub options: Vec<RouteOptionView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrillFeedbackView {
    pub kind: String,
    pub shanten: Option<ShantenFeedbackView>,
    pub discard: Option<DiscardFeedbackView>,
    pub route: Option<RouteFeedbackView>,
}

fn parse_kind(kind: &str) -> DrillKind {
    match kind {
        "discard" => DrillKind::Discard,
        "route" => DrillKind::Route,
        _ => DrillKind::Shanten,
    }
}

fn view_question(drill: &Drill) -> DrillQuestionView {
    match drill {
        Drill::Shanten(q) => DrillQuestionView {
            kind: "shanten".into(),
            tiles: q.tiles.iter().copied().map(tile_view).collect(),
        },
        Drill::Discard(q) => DrillQuestionView {
            kind: "discard".into(),
            tiles: q.tiles.iter().copied().map(tile_view).collect(),
        },
        Drill::Route(q) => DrillQuestionView {
            kind: "route".into(),
            tiles: q.tiles.iter().copied().map(tile_view).collect(),
        },
    }
}

fn view_route_option(o: &drill::RouteOption) -> RouteOptionView {
    RouteOptionView {
        route: o.route.rule_id().to_string(),
        label: o.route.label().to_string(),
        value: o.value,
        distance: o.distance,
        progress: o.progress,
        available: o.available,
        arrive_pct: o.arrive_pct,
        natural_pct: o.natural_pct,
        edge: o.edge,
    }
}

fn view_candidate(c: &drill::DiscardCandidate) -> DiscardCandidateView {
    DiscardCandidateView {
        tile: tile_view(c.tile),
        shanten_after: c.shanten_after,
        ukeire_total: c.ukeire_total,
        is_best: c.is_best,
    }
}

/// 生成下一题（`kind`: "shanten" 看向听 / "discard" 快速下叫）。
#[tauri::command]
pub fn next_drill(
    kind: String,
    seed: Option<u64>,
    state: State<'_, DrillState>,
) -> DrillQuestionView {
    let seed = seed.unwrap_or_else(crate::generate_seed);
    let drill = drill::generate(parse_kind(&kind), seed);
    let view = view_question(&drill);
    *state.current.lock().expect("drill mutex poisoned") = Some(drill);
    view
}

/// 提交答案：向听题为 0..=4 桶；弃牌题为牌种索引。
#[tauri::command]
pub fn answer_drill(answer: u32, state: State<'_, DrillState>) -> Result<DrillFeedbackView, String> {
    let guard = state.current.lock().expect("drill mutex poisoned");
    let current = guard.as_ref().ok_or_else(|| "尚未出题".to_string())?;
    match current {
        Drill::Shanten(q) => {
            let bucket = answer.min(4) as u8;
            let fb = drill::grade_shanten(q, bucket);
            let dec = &fb.decomposition;
            Ok(DrillFeedbackView {
                kind: "shanten".into(),
                shanten: Some(ShantenFeedbackView {
                    correct: fb.correct,
                    answer_bucket: fb.answer_bucket,
                    answer_exact: fb.answer_exact,
                    melds: fb.breakdown.melds,
                    taatsu: fb.breakdown.taatsu,
                    pair: fb.breakdown.pair,
                    meld_groups: dec
                        .melds
                        .iter()
                        .map(|g| ShantenGroupView {
                            tiles: g.iter().copied().map(tile_view).collect(),
                            kind: shanten::meld_label(g).to_string(),
                        })
                        .collect(),
                    taatsu_groups: dec
                        .taatsu
                        .iter()
                        .map(|g| ShantenGroupView {
                            tiles: g.iter().copied().map(tile_view).collect(),
                            kind: shanten::taatsu_label(g).to_string(),
                        })
                        .collect(),
                    pair_group: dec
                        .pair
                        .as_ref()
                        .map(|g| g.iter().copied().map(tile_view).collect()),
                    leftovers: dec.leftovers.iter().copied().map(tile_view).collect(),
                    shape_notes: fb.shape_notes.clone(),
                    message: fb.message,
                }),
                discard: None,
                route: None,
            })
        }
        Drill::Discard(q) => {
            let tile = Tile(answer as u8);
            let fb = drill::grade_discard(q, tile).ok_or_else(|| "无效的弃牌".to_string())?;
            Ok(DrillFeedbackView {
                kind: "discard".into(),
                shanten: None,
                discard: Some(DiscardFeedbackView {
                    quality: fb.quality.to_string(),
                    correct: fb.correct,
                    message: fb.message,
                    chosen: view_candidate(&fb.chosen),
                    best_discards: fb.best_discards.iter().copied().map(tile_view).collect(),
                    best_shanten: fb.best_shanten,
                    candidates: fb.candidates.iter().map(view_candidate).collect(),
                    shape_notes: fb.shape_notes,
                }),
                route: None,
            })
        }
        Drill::Route(q) => {
            let chosen = RouteKind::ALL[(answer as usize).min(RouteKind::ALL.len() - 1)];
            let fb = drill::grade_route(q, chosen);
            Ok(DrillFeedbackView {
                kind: "route".into(),
                shanten: None,
                discard: None,
                route: Some(RouteFeedbackView {
                    correct: fb.correct,
                    chosen: fb.chosen.rule_id().to_string(),
                    target: fb.target.rule_id().to_string(),
                    target_label: fb.target.label().to_string(),
                    action: fb.action.rule_id().to_string(),
                    action_label: fb.action.label().to_string(),
                    best_shanten: fb.best_shanten,
                    message: fb.message,
                    options: fb.options.iter().map(view_route_option).collect(),
                }),
            })
        }
    }
}
