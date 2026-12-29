//! 系统教学命令层：将核心教学数据转换为前端 DTO。

use mahjong_core::learn;
use mahjong_core::tile::Tile;
use serde::Serialize;

use crate::{tile_view, TileView};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TermView {
    pub id: String,
    pub category: String,
    pub name: String,
    pub definition: String,
    pub example: Vec<TileView>,
    pub example_note: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatternLessonView {
    pub fan_id: String,
    pub name: String,
    pub value: u32,
    pub occurrence_pct: f32,
    pub difficulty: u8,
    pub example: Vec<TileView>,
    pub example_win_tile: TileView,
    pub summary: String,
    pub tips: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitTileView {
    pub tile: TileView,
    pub remaining: u8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitShapeView {
    pub id: String,
    pub name: String,
    pub example: Vec<TileView>,
    pub description: String,
    pub tip: String,
    pub waits: Vec<WaitTileView>,
    pub total_remaining: u16,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyView {
    pub id: String,
    pub level: u8,
    pub level_name: String,
    pub title: String,
    pub summary: String,
    pub points: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnStatsView {
    pub sample_hands: u32,
    pub win_rate_pct: f32,
    pub self_draw_share_pct: f32,
    pub discard_win_share_pct: f32,
    pub avg_total_fan: f32,
    pub avg_main_fan: f32,
    pub start_shanten_pct: Vec<f32>,
    pub method_note: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TenpaiBucketView {
    pub label: String,
    pub n: u64,
    pub win_rate_pct: f32,
    pub tenpai_rate_pct: Option<f32>,
    pub avg_net: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PassStatView {
    pub label: String,
    pub n: u64,
    pub win_rate_pct: f32,
    pub point_win_rate_pct: f32,
    pub avg_net: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryNetView {
    pub label: String,
    pub n: u64,
    pub avg_net: f32,
    pub fan_net: f32,
    pub gang_net: f32,
    pub chicken_net: f32,
    pub chajiao_net: f32,
    pub penalty_net: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FanNetView {
    pub name: String,
    pub count: u64,
    pub avg_net: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TenpaiStrategyView {
    pub sample_hands: u32,
    pub sample_seats: u32,
    pub start_shanten: Vec<TenpaiBucketView>,
    pub wait_remaining: Vec<TenpaiBucketView>,
    pub wait_kinds: Vec<TenpaiBucketView>,
    pub tenpai_turn: Vec<TenpaiBucketView>,
    pub pass_stats: Vec<PassStatView>,
    pub category_net: Vec<CategoryNetView>,
    pub win_method: Vec<TenpaiBucketView>,
    pub fan_net: Vec<FanNetView>,
    pub conclusions: Vec<String>,
    pub method_note: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriorityRuleView {
    pub rank: u8,
    pub name: String,
    pub action: String,
    pub reason: String,
    pub example: Vec<TileView>,
    pub example_note: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeCaseCandidateView {
    pub tile: TileView,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    pub is_best: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeCaseView {
    pub title: String,
    pub scenario: String,
    pub hand: Vec<TileView>,
    pub best_shanten: i8,
    pub best_discards: Vec<TileView>,
    pub candidates: Vec<ShapeCaseCandidateView>,
    pub takeaway: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeGuideView {
    pub family: String,
    pub family_name: String,
    pub ranks: Vec<TileView>,
    pub note: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantRoadmapView {
    pub kind: String,
    pub name: String,
    pub short_name: String,
    pub status: String,
    pub stance: String,
    pub focus: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantInfoView {
    pub kind: String,
    pub key: String,
    pub name: String,
    pub short_name: String,
    pub status: String,
    pub tile_set: String,
    pub key_rules: Vec<String>,
    pub stance: String,
    pub teaching_focus: Vec<String>,
    pub variant_notes: Vec<String>,
    pub defense_notes: Vec<String>,
    pub route_priorities: Vec<String>,
    pub roadmap: Vec<VariantRoadmapView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurriculumView {
    pub terms: Vec<TermView>,
    pub patterns: Vec<PatternLessonView>,
    pub wait_shapes: Vec<WaitShapeView>,
    pub strategies: Vec<StrategyView>,
    pub stats: LearnStatsView,
    pub tenpai_strategy: TenpaiStrategyView,
    pub priority_rules: Vec<PriorityRuleView>,
    pub shapes: Vec<ShapeGuideView>,
    pub shape_case: ShapeCaseView,
    pub planning_lessons: Vec<StrategyView>,
    pub variant: VariantInfoView,
}

fn tile_views(tiles: &[Tile]) -> Vec<TileView> {
    tiles.iter().copied().map(tile_view).collect()
}

fn bucket_view(b: &learn::TenpaiBucket) -> TenpaiBucketView {
    TenpaiBucketView {
        label: b.label.to_string(),
        n: b.n,
        win_rate_pct: b.win_rate_pct,
        tenpai_rate_pct: b.tenpai_rate_pct,
        avg_net: b.avg_net,
    }
}

/// 获取系统教学全部内容（术语 / 牌型概率 / 听牌形态 / 策略）。
#[tauri::command]
pub fn get_curriculum() -> CurriculumView {
    let c = learn::curriculum();
    CurriculumView {
        terms: c
            .terms
            .iter()
            .map(|t| TermView {
                id: t.id.to_string(),
                category: t.category.to_string(),
                name: t.name.to_string(),
                definition: t.definition.to_string(),
                example: tile_views(&t.example),
                example_note: t.example_note.to_string(),
            })
            .collect(),
        patterns: c
            .patterns
            .iter()
            .map(|p| PatternLessonView {
                fan_id: p.fan_id.to_string(),
                name: p.name.to_string(),
                value: p.value,
                occurrence_pct: p.occurrence_pct,
                difficulty: p.difficulty,
                example: tile_views(&p.example),
                example_win_tile: tile_view(p.example_win_tile),
                summary: p.summary.to_string(),
                tips: p.tips.to_string(),
            })
            .collect(),
        wait_shapes: c
            .wait_shapes
            .iter()
            .map(|w| WaitShapeView {
                id: w.id.to_string(),
                name: w.name.to_string(),
                example: tile_views(&w.example),
                description: w.description.to_string(),
                tip: w.tip.to_string(),
                waits: w
                    .waits
                    .iter()
                    .map(|t| WaitTileView {
                        tile: tile_view(t.tile),
                        remaining: t.remaining,
                    })
                    .collect(),
                total_remaining: w.total_remaining,
            })
            .collect(),
        strategies: c
            .strategies
            .iter()
            .map(|s| StrategyView {
                id: s.id.to_string(),
                level: s.level,
                level_name: s.level_name.to_string(),
                title: s.title.to_string(),
                summary: s.summary.to_string(),
                points: s.points.iter().map(|p| p.to_string()).collect(),
            })
            .collect(),
        planning_lessons: c
            .planning_lessons
            .iter()
            .map(|s| StrategyView {
                id: s.id.to_string(),
                level: s.level,
                level_name: s.level_name.to_string(),
                title: s.title.to_string(),
                summary: s.summary.to_string(),
                points: s.points.iter().map(|p| p.to_string()).collect(),
            })
            .collect(),
        stats: LearnStatsView {
            sample_hands: c.stats.sample_hands,
            win_rate_pct: c.stats.win_rate_pct,
            self_draw_share_pct: c.stats.self_draw_share_pct,
            discard_win_share_pct: c.stats.discard_win_share_pct,
            avg_total_fan: c.stats.avg_total_fan,
            avg_main_fan: c.stats.avg_main_fan,
            start_shanten_pct: c.stats.start_shanten_pct.to_vec(),
            method_note: c.stats.method_note.to_string(),
        },
        tenpai_strategy: TenpaiStrategyView {
            sample_hands: c.tenpai_strategy.sample_hands,
            sample_seats: c.tenpai_strategy.sample_seats,
            start_shanten: c.tenpai_strategy.start_shanten.iter().map(bucket_view).collect(),
            wait_remaining: c.tenpai_strategy.wait_remaining.iter().map(bucket_view).collect(),
            wait_kinds: c.tenpai_strategy.wait_kinds.iter().map(bucket_view).collect(),
            tenpai_turn: c.tenpai_strategy.tenpai_turn.iter().map(bucket_view).collect(),
            pass_stats: c
                .tenpai_strategy
                .pass_stats
                .iter()
                .map(|p| PassStatView {
                    label: p.label.to_string(),
                    n: p.n,
                    win_rate_pct: p.win_rate_pct,
                    point_win_rate_pct: p.point_win_rate_pct,
                    avg_net: p.avg_net,
                })
                .collect(),
            category_net: c
                .tenpai_strategy
                .category_net
                .iter()
                .map(|x| CategoryNetView {
                    label: x.label.to_string(),
                    n: x.n,
                    avg_net: x.avg_net,
                    fan_net: x.fan_net,
                    gang_net: x.gang_net,
                    chicken_net: x.chicken_net,
                    chajiao_net: x.chajiao_net,
                    penalty_net: x.penalty_net,
                })
                .collect(),
            win_method: c.tenpai_strategy.win_method.iter().map(bucket_view).collect(),
            fan_net: c
                .tenpai_strategy
                .fan_net
                .iter()
                .map(|f| FanNetView {
                    name: f.name.to_string(),
                    count: f.count,
                    avg_net: f.avg_net,
                })
                .collect(),
            conclusions: c
                .tenpai_strategy
                .conclusions
                .iter()
                .map(|s| s.to_string())
                .collect(),
            method_note: c.tenpai_strategy.method_note.to_string(),
        },
        priority_rules: c
            .priority_rules
            .iter()
            .map(|r| PriorityRuleView {
                rank: r.rank,
                name: r.name.to_string(),
                action: r.action.to_string(),
                reason: r.reason.to_string(),
                example: tile_views(&r.example),
                example_note: r.example_note.to_string(),
            })
            .collect(),
        shapes: mahjong_core::shape::catalog()
            .into_iter()
            .map(|g| ShapeGuideView {
                family: format!("{:?}", g.family),
                family_name: g.family.name().to_string(),
                ranks: g
                    .ranks
                    .iter()
                    .map(|&r| tile_view(Tile::from_suited(g.suit, r)))
                    .collect(),
                note: g.note,
            })
            .collect(),
        shape_case: ShapeCaseView {
            title: c.shape_case.title.to_string(),
            scenario: c.shape_case.scenario.to_string(),
            hand: tile_views(&c.shape_case.hand),
            best_shanten: c.shape_case.best_shanten,
            best_discards: tile_views(&c.shape_case.best_discards),
            candidates: c
                .shape_case
                .candidates
                .iter()
                .map(|x| ShapeCaseCandidateView {
                    tile: tile_view(x.tile),
                    shanten_after: x.shanten_after,
                    ukeire_total: x.ukeire_total,
                    is_best: x.is_best,
                })
                .collect(),
            takeaway: c.shape_case.takeaway.to_string(),
        },
        variant: VariantInfoView {
            kind: c.variant.kind.clone(),
            key: c.variant.key.clone(),
            name: c.variant.name.clone(),
            short_name: c.variant.short_name.clone(),
            status: c.variant.status.clone(),
            tile_set: c.variant.tile_set.clone(),
            key_rules: c.variant.key_rules.clone(),
            stance: c.variant.stance.clone(),
            teaching_focus: c.variant.teaching_focus.clone(),
            variant_notes: c.variant.variant_notes.clone(),
            defense_notes: c.variant.defense_notes.clone(),
            route_priorities: c.variant.route_priorities.clone(),
            roadmap: c
                .variant
                .roadmap
                .iter()
                .map(|r| VariantRoadmapView {
                    kind: r.kind.clone(),
                    name: r.name.clone(),
                    short_name: r.short_name.clone(),
                    status: r.status.clone(),
                    stance: r.stance.clone(),
                    focus: r.focus.clone(),
                })
                .collect(),
        },
    }
}
