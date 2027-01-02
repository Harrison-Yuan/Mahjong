//! 新手专项练习命令层：出题 / 判分（逻辑与解释全部在 mahjong-core::drill）。

use std::sync::Mutex;

use mahjong_core::drill::{self, Drill, DrillKind, RouteKind};
use mahjong_core::fan::ScoreSheet;
use mahjong_core::hand::{Meld, MeldKind};
use mahjong_core::shanten;
use mahjong_core::tile::Tile;
use serde::Serialize;
use tauri::State;

use crate::play::MeldView;
use crate::{tile_view, TileView};

#[derive(Default)]
pub struct DrillState {
    current: Mutex<Option<Drill>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UkeireTileView {
    pub tile: TileView,
    pub remaining: u8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadOpponentView {
    pub seat: u8,
    pub name: String,
    pub melds: Vec<MeldView>,
    pub discards: Vec<TileView>,
    pub declared_ting: bool,
    pub has_pass: bool,
    pub hand_count: u8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrillQuestionView {
    pub kind: String,
    pub tiles: Vec<TileView>,
    /// 进张题：指定要打出的牌
    pub discard: Option<TileView>,
    /// 进张 / 算番题的数字选项
    pub options: Vec<u32>,
    /// 算番题：和牌张与口径
    pub win_tile: Option<TileView>,
    pub self_draw: bool,
    pub has_pass: bool,
    /// 读牌题：三家对手公开信息
    pub opponents: Vec<ReadOpponentView>,
    pub wall_remaining: u8,
    pub discards_total: u32,
    /// 题型分类标签（如“两面听”“好形一向听”“清龙背”“副露领先”）
    pub pattern: String,
    /// 防守题：三家公开牌面 + 牌局阶段
    pub defense: Option<DefenseSetupView>,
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
    /// 形状合格但没进公式的搭子（面子+搭子已满 4 块，或将牌只算一对），页面要写明原因
    pub surplus_groups: Vec<ShantenGroupView>,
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
    /// 打后保留五块的搭子质量分（面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1）
    pub quality: u16,
    /// 打后富余块里最好一块的分（0 = 没有富余块）
    pub reserve: u16,
    /// 打后保留块之间的重叠等张种数
    pub overlap: u8,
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
    /// "常规效率" | "多搭取舍"
    pub pattern: String,
    /// 多搭题：最佳打法下的分块清单（面子 / 搭子 / 将 / 浮牌 / 多余块）
    pub block_plan: Vec<String>,
}

/// 防守题：题面信息（三家公开牌面 + 阶段）。
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefenseOpponentView {
    pub seat: u8,
    pub name: String,
    pub melds: Vec<MeldView>,
    pub discards: Vec<TileView>,
    pub declared_ting: bool,
    pub has_pass: bool,
    pub hand_count: u8,
    pub tenpai_score: u8,
    pub tenpai_label: String,
    /// 座位防守权重：下家 1.15 / 对家 1.0 / 上家 0.9
    pub pressure: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefenseSetupView {
    pub opponents: Vec<DefenseOpponentView>,
    /// 开局 / 中盘 / 末盘
    pub stage_label: String,
    /// 该阶段的注意力重点
    pub stage_focus: String,
    pub wall_remaining: u8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefenseCandidateView {
    pub tile: TileView,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    pub danger: u8,
    pub danger_label: String,
    pub deal_in_pct: u8,
    /// 分家放铳率：[下家, 对家, 上家]
    pub per_seat: [u8; 3],
    pub genbutsu: [bool; 3],
    pub is_best: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefenseRevealView {
    pub name: String,
    pub hand: Vec<TileView>,
    pub shanten: i8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefenseFeedbackView {
    pub correct: bool,
    pub message: String,
    /// "选最安全的一张" | "该不该收手" | "最容易点炮的一张"
    pub pattern: String,
    pub stage_label: String,
    pub candidates: Vec<DefenseCandidateView>,
    pub answer_tile: TileView,
    pub answer_reasons: Vec<String>,
    pub reveals: Vec<DefenseRevealView>,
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
pub struct UkeireFeedbackView {
    pub correct: bool,
    pub chosen: u16,
    pub answer_total: u16,
    pub effective: Vec<UkeireTileView>,
    pub best_discards: Vec<TileView>,
    pub message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitsFeedbackView {
    pub correct: bool,
    pub chosen: Vec<TileView>,
    pub waits: Vec<UkeireTileView>,
    pub missed: Vec<TileView>,
    pub extra: Vec<TileView>,
    pub message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FanFeedbackView {
    pub correct: bool,
    pub chosen: u32,
    pub answer_fan: u32,
    pub sheet: ScoreSheet,
    pub can_win_by_discard: bool,
    pub can_win_by_self_draw: bool,
    pub message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadRevealView {
    pub name: String,
    pub seat: u8,
    pub hand: Vec<TileView>,
    pub melds: Vec<MeldView>,
    pub shanten: i8,
    pub declared_ting: bool,
    pub tenpai_score: u8,
    pub tenpai_label: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadFeedbackView {
    pub correct: bool,
    pub chosen_index: usize,
    pub answer_index: usize,
    pub reveals: Vec<ReadRevealView>,
    pub message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrillFeedbackView {
    pub kind: String,
    pub shanten: Option<ShantenFeedbackView>,
    pub discard: Option<DiscardFeedbackView>,
    pub route: Option<RouteFeedbackView>,
    pub ukeire: Option<UkeireFeedbackView>,
    pub waits: Option<WaitsFeedbackView>,
    pub fan: Option<FanFeedbackView>,
    pub read: Option<ReadFeedbackView>,
    pub defense: Option<DefenseFeedbackView>,
}

fn parse_kind(kind: &str) -> DrillKind {
    match kind {
        "discard" => DrillKind::Discard,
        "route" => DrillKind::Route,
        "ukeire" => DrillKind::Ukeire,
        "waits" => DrillKind::Waits,
        "fan" => DrillKind::Fan,
        "read" => DrillKind::Read,
        "defense" => DrillKind::Defense,
        _ => DrillKind::Shanten,
    }
}

fn plain_question(kind: &str, tiles: &[Tile]) -> DrillQuestionView {
    DrillQuestionView {
        kind: kind.into(),
        tiles: tiles.iter().copied().map(tile_view).collect(),
        discard: None,
        options: Vec::new(),
        win_tile: None,
        self_draw: false,
        has_pass: false,
        opponents: Vec::new(),
        wall_remaining: 0,
        discards_total: 0,
        pattern: String::new(),
        defense: None,
    }
}

fn meld_views(melds: &[(MeldKind, Tile)]) -> Vec<MeldView> {
    melds
        .iter()
        .map(|&(kind, tile)| crate::play::meld_view(&Meld::new(kind, tile)))
        .collect()
}

fn view_question(drill: &Drill) -> DrillQuestionView {
    match drill {
        Drill::Shanten(q) => plain_question("shanten", &q.tiles),
        Drill::Discard(q) => DrillQuestionView {
            pattern: q.pattern.clone(),
            ..plain_question("discard", &q.tiles)
        },
        Drill::Route(q) => plain_question("route", &q.tiles),
        Drill::Ukeire(q) => DrillQuestionView {
            discard: Some(tile_view(q.discard)),
            options: q.options.iter().map(|&v| v as u32).collect(),
            pattern: q.pattern.clone(),
            ..plain_question("ukeire", &q.tiles)
        },
        Drill::Waits(q) => DrillQuestionView {
            pattern: q.pattern.clone(),
            ..plain_question("waits", &q.tiles)
        },
        Drill::Fan(q) => DrillQuestionView {
            options: q.options.clone(),
            win_tile: Some(tile_view(q.win_tile)),
            self_draw: q.self_draw,
            has_pass: q.has_pass,
            pattern: q.pattern.clone(),
            ..plain_question("fan", &q.tiles)
        },
        Drill::Read(q) => {
            let mut view = plain_question("read", &q.tiles);
            view.pattern = q.pattern.clone();
            view.wall_remaining = q.wall_remaining;
            view.discards_total = q.discards_total;
            view.opponents = q
                .opponents
                .iter()
                .map(|o| ReadOpponentView {
                    seat: o.seat.0,
                    name: o.name.clone(),
                    melds: meld_views(&o.melds),
                    discards: o.discards.iter().copied().map(tile_view).collect(),
                    declared_ting: o.declared_ting,
                    has_pass: o.has_pass,
                    hand_count: o.hand_count,
                })
                .collect();
            view
        }
        Drill::Defense(q) => {
            let mut view = plain_question("defense", &q.tiles);
            view.pattern = q.pattern.clone();
            view.wall_remaining = q.wall_remaining;
            view.defense = Some(DefenseSetupView {
                opponents: q
                    .opponents
                    .iter()
                    .map(|o| DefenseOpponentView {
                        seat: o.seat.0,
                        name: o.name.clone(),
                        melds: meld_views(&o.melds),
                        discards: o.discards.iter().copied().map(tile_view).collect(),
                        declared_ting: o.declared_ting,
                        has_pass: o.has_pass,
                        hand_count: o.hand_count,
                        tenpai_score: o.tenpai_score,
                        tenpai_label: o.tenpai_label.clone(),
                        pressure: o.pressure,
                    })
                    .collect(),
                stage_label: q.stage_label.clone(),
                stage_focus: q.stage_focus.clone(),
                wall_remaining: q.wall_remaining,
            });
            view
        }
    }
}

fn view_defense_candidate(c: &drill::DefenseCandidate) -> DefenseCandidateView {
    DefenseCandidateView {
        tile: tile_view(c.tile),
        shanten_after: c.shanten_after,
        ukeire_total: c.ukeire_total,
        danger: c.danger,
        danger_label: mahjong_core::advisor::danger_level(c.danger).to_string(),
        deal_in_pct: c.deal_in_pct,
        per_seat: c.per_seat,
        genbutsu: c.genbutsu,
        is_best: c.is_best,
    }
}

fn ukeire_tiles(items: &[(Tile, u16)]) -> Vec<UkeireTileView> {
    items
        .iter()
        .map(|&(tile, remaining)| UkeireTileView {
            tile: tile_view(tile),
            remaining: remaining.min(255) as u8,
        })
        .collect()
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
        quality: c.quality,
        reserve: c.reserve,
        overlap: c.overlap,
        is_best: c.is_best,
    }
}

/// 出题强度档位的「题目侧重」说明（前端按段位显示，文案来自引擎，保证与筛选条件同源）。
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StrengthProfileView {
    pub level: u8,
    pub label: String,
    pub focus: String,
    pub skip: String,
}

/// 生成下一题（`kind`: "shanten" 看向听 / "discard" 快速下叫 / "defense" 防守与收手 …）。
/// `level`：出题强度 1..=7，跟随玩家段位（缺省 4 = 不筛题型）。
/// `ruleset`：规则预设 id，算番 / 听口 / 路线 / 读牌 / 防守题按所选规则生成。
#[tauri::command]
pub fn next_drill(
    kind: String,
    seed: Option<u64>,
    level: Option<u8>,
    ruleset: Option<String>,
    state: State<'_, DrillState>,
) -> DrillQuestionView {
    let seed = seed.unwrap_or_else(crate::generate_seed);
    let rules = crate::resolve_ruleset(ruleset.as_deref());
    let drill = drill::generate_at_with(
        parse_kind(&kind),
        seed,
        level.unwrap_or(4).clamp(1, 7),
        rules,
    );
    let view = view_question(&drill);
    *state.current.lock().expect("drill mutex poisoned") = Some(drill);
    view
}

/// 查某档强度实际多出 / 回避哪类题（段位页与练习页共用一份口径）。
#[tauri::command]
pub fn drill_profile(level: Option<u8>) -> StrengthProfileView {
    let p = drill::profile_of(level.unwrap_or(4).clamp(1, 7));
    StrengthProfileView {
        level: p.level,
        label: p.label.to_string(),
        focus: p.focus.to_string(),
        skip: p.skip.to_string(),
    }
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
                defense: None,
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
                    surplus_groups: dec
                        .surplus
                        .iter()
                        .map(|g| ShantenGroupView {
                            tiles: g.iter().copied().map(tile_view).collect(),
                            kind: shanten::taatsu_label(g).to_string(),
                        })
                        .collect(),
                    leftovers: dec.leftovers.iter().copied().map(tile_view).collect(),
                    shape_notes: fb.shape_notes.clone(),
                    message: fb.message,
                }),
                discard: None,
                route: None,
                ukeire: None,
                waits: None,
                fan: None,
                read: None,
            })
        }
        Drill::Discard(q) => {
            let tile = Tile(answer as u8);
            let fb = drill::grade_discard(q, tile).ok_or_else(|| "无效的弃牌".to_string())?;
            Ok(DrillFeedbackView {
                kind: "discard".into(),
                defense: None,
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
                    pattern: fb.pattern,
                    block_plan: fb.block_plan,
                }),
                route: None,
                ukeire: None,
                waits: None,
                fan: None,
                read: None,
            })
        }
        Drill::Route(q) => {
            let chosen = RouteKind::ALL[(answer as usize).min(RouteKind::ALL.len() - 1)];
            let fb = drill::grade_route(q, chosen);
            Ok(DrillFeedbackView {
                kind: "route".into(),
                defense: None,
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
                ukeire: None,
                waits: None,
                fan: None,
                read: None,
            })
        }
        Drill::Ukeire(q) => {
            let fb = drill::grade_ukeire(q, answer.min(u16::MAX as u32) as u16);
            Ok(DrillFeedbackView {
                kind: "ukeire".into(),
                defense: None,
                shanten: None,
                discard: None,
                route: None,
                ukeire: Some(UkeireFeedbackView {
                    correct: fb.correct,
                    chosen: fb.chosen,
                    answer_total: fb.answer_total,
                    effective: ukeire_tiles(&fb.effective),
                    best_discards: fb.best_discards.iter().copied().map(tile_view).collect(),
                    message: fb.message,
                }),
                waits: None,
                fan: None,
                read: None,
            })
        }
        Drill::Waits(q) => {
            // answer 为 27 位牌种位图（bit i = Tile(i)）
            let fb = drill::grade_waits(q, answer);
            Ok(DrillFeedbackView {
                kind: "waits".into(),
                defense: None,
                shanten: None,
                discard: None,
                route: None,
                ukeire: None,
                waits: Some(WaitsFeedbackView {
                    correct: fb.correct,
                    chosen: fb.chosen.iter().copied().map(tile_view).collect(),
                    waits: ukeire_tiles(&fb.waits),
                    missed: fb.missed.iter().copied().map(tile_view).collect(),
                    extra: fb.extra.iter().copied().map(tile_view).collect(),
                    message: fb.message,
                }),
                fan: None,
                read: None,
            })
        }
        Drill::Fan(q) => {
            let fb = drill::grade_fan(q, answer);
            Ok(DrillFeedbackView {
                kind: "fan".into(),
                defense: None,
                shanten: None,
                discard: None,
                route: None,
                ukeire: None,
                waits: None,
                fan: Some(FanFeedbackView {
                    correct: fb.correct,
                    chosen: fb.chosen,
                    answer_fan: fb.answer_fan,
                    sheet: fb.sheet,
                    can_win_by_discard: fb.can_win_by_discard,
                    can_win_by_self_draw: fb.can_win_by_self_draw,
                    message: fb.message,
                }),
                read: None,
            })
        }
        Drill::Read(q) => {
            let fb = drill::grade_read(q, answer as usize);
            Ok(DrillFeedbackView {
                kind: "read".into(),
                shanten: None,
                discard: None,
                route: None,
                ukeire: None,
                waits: None,
                fan: None,
                read: Some(ReadFeedbackView {
                    correct: fb.correct,
                    chosen_index: fb.chosen_index,
                    answer_index: fb.answer_index,
                    reveals: fb
                        .reveals
                        .iter()
                        .map(|r| ReadRevealView {
                            name: r.name.clone(),
                            seat: r.seat.0,
                            hand: r.hand.iter().copied().map(tile_view).collect(),
                            melds: meld_views(&r.melds),
                            shanten: r.shanten,
                            declared_ting: r.declared_ting,
                            tenpai_score: r.tenpai_score,
                            tenpai_label: r.tenpai_label.clone(),
                            notes: r.notes.clone(),
                        })
                        .collect(),
                    message: fb.message,
                }),
                defense: None,
            })
        }
        Drill::Defense(q) => {
            let fb = drill::grade_defense(q, Tile(answer as u8)).ok_or_else(|| "该题无候选牌".to_string())?;
            Ok(DrillFeedbackView {
                kind: "defense".into(),
                shanten: None,
                discard: None,
                route: None,
                ukeire: None,
                waits: None,
                fan: None,
                read: None,
                defense: Some(DefenseFeedbackView {
                    correct: fb.correct,
                    message: fb.message,
                    pattern: fb.pattern,
                    stage_label: fb.stage_label,
                    candidates: fb.candidates.iter().map(view_defense_candidate).collect(),
                    answer_tile: tile_view(fb.answer_tile),
                    answer_reasons: fb.answer_reasons,
                    reveals: fb
                        .reveals
                        .into_iter()
                        .map(|(name, hand, shanten)| DefenseRevealView {
                            name,
                            hand: hand.iter().copied().map(tile_view).collect(),
                            shanten,
                        })
                        .collect(),
                }),
            })
        }
    }
}
