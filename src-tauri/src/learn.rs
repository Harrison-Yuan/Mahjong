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
pub struct WaitTruthBucketView {
    pub label: String,
    pub n: u64,
    pub naive_pct: f32,
    pub truth_pct: f32,
    pub measured_pct: f32,
}

/// 下叫后「账面等张 → 墙内真值」三口径实测
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitTruthView {
    pub sample_hands: u32,
    pub avg_face: f32,
    pub avg_wall: f32,
    pub wall_factor: f32,
    pub measured_pct: f32,
    pub naive_pct: f32,
    pub expected_pct: f32,
    pub truth_pct: f32,
    pub buckets: Vec<WaitTruthBucketView>,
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
    pub wait_truth: WaitTruthView,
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
    /// 实战含义：这型牌在牌桌上到底值什么、什么局面下例外
    pub play_meaning: String,
    pub example: Vec<TileView>,
    pub example_note: String,
}

/// 复合形四个角色（定海 / 主力 / 潜力 / 替补）的实战讲解。
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleGuideView {
    /// Anchor / Core / Flex / Reserve
    pub role: String,
    /// 定海形 / 主力形 / 潜力形 / 替补形
    pub name: String,
    /// 留牌优先级 1..4（1 最该留）
    pub priority: u8,
    /// 引擎判据
    pub measure: String,
    /// 实战含义
    pub meaning: String,
    /// 什么时候动它、从哪儿拆起
    pub when_to_break: String,
    /// 学员最常犯的错
    pub pitfall: String,
    /// 做题时的一句口令
    pub cue: String,
    /// 代表牌型（万子）
    pub anchors: Vec<Vec<TileView>>,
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
    /// 随机起手 13 张出现该形状的概率（%），实测；无实测数据为 null
    pub occurrence_pct: Option<f64>,
    /// 有效进张牌种数（1..9 逐张试，只数真能让这组变强的）
    pub uke_kinds: u8,
    /// 有效进张账面枚数
    pub uke_tiles: u8,
    /// 其中「一步就多出一副成品面子」的枚数
    pub uke_meld_tiles: u8,
    /// 这组牌自己贡献的向听单位（面子算 2、搭子/对子算 1）
    pub units: u8,
    /// 策略角色：定海形 / 主力形 / 潜力形 / 替补形
    pub role: String,
    /// 留牌优先级 1..4（1 最该留）
    pub priority: u8,
    /// 角色对应的一句话提示
    pub role_hint: String,
    /// 同家族同进张档的点位数量（图鉴折叠，含本条）
    pub variant_count: u8,
    /// 被折叠掉的同档点位（万子数字串，如「4567、2344」）
    pub also: String,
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
    pub ruleset_id: String,
    pub ruleset_name: String,
    pub terms: Vec<TermView>,
    pub patterns: Vec<PatternLessonView>,
    pub wait_shapes: Vec<WaitShapeView>,
    pub basics: Vec<StrategyView>,
    pub strategies: Vec<StrategyView>,
    pub stats: LearnStatsView,
    pub tenpai_strategy: TenpaiStrategyView,
    pub priority_rules: Vec<PriorityRuleView>,
    /// 复合形四个角色的实战讲解（与图鉴的角色徽标同源）
    pub role_guides: Vec<RoleGuideView>,
    pub shapes: Vec<ShapeGuideView>,
    pub shape_case: ShapeCaseView,
    pub planning_lessons: Vec<StrategyView>,
    pub variant: VariantInfoView,
}

fn tile_views(tiles: &[Tile]) -> Vec<TileView> {
    tiles.iter().copied().map(tile_view).collect()
}

fn strategy_view(s: &learn::StrategyLesson) -> StrategyView {
    StrategyView {
        id: s.id.to_string(),
        level: s.level,
        level_name: s.level_name.to_string(),
        title: s.title.to_string(),
        summary: s.summary.to_string(),
        points: s.points.iter().map(|p| p.to_string()).collect(),
    }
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

/// 获取系统教学全部内容（术语 / 牌型概率 / 听牌形态 / 策略），按所选规则预设生成。
#[tauri::command]
pub fn get_curriculum(ruleset: Option<String>) -> CurriculumView {
    let rules = crate::resolve_ruleset(ruleset.as_deref());
    let c = learn::curriculum_for_rules(rules);
    CurriculumView {
        ruleset_id: c.ruleset_id.clone(),
        ruleset_name: c.ruleset_name.clone(),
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
        basics: c.basics.iter().map(strategy_view).collect(),
        strategies: c.strategies.iter().map(strategy_view).collect(),
        planning_lessons: c.planning_lessons.iter().map(strategy_view).collect(),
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
            wait_truth: WaitTruthView {
                sample_hands: c.tenpai_strategy.wait_truth.sample_hands,
                avg_face: c.tenpai_strategy.wait_truth.avg_face,
                avg_wall: c.tenpai_strategy.wait_truth.avg_wall,
                wall_factor: c.tenpai_strategy.wait_truth.wall_factor,
                measured_pct: c.tenpai_strategy.wait_truth.measured_pct,
                naive_pct: c.tenpai_strategy.wait_truth.naive_pct,
                expected_pct: c.tenpai_strategy.wait_truth.expected_pct,
                truth_pct: c.tenpai_strategy.wait_truth.truth_pct,
                buckets: c
                    .tenpai_strategy
                    .wait_truth
                    .buckets
                    .iter()
                    .map(|b| WaitTruthBucketView {
                        label: b.label.to_string(),
                        n: b.n,
                        naive_pct: b.naive_pct,
                        truth_pct: b.truth_pct,
                        measured_pct: b.measured_pct,
                    })
                    .collect(),
            },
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
                play_meaning: r.play_meaning.to_string(),
                example: tile_views(&r.example),
                example_note: r.example_note.to_string(),
            })
            .collect(),
        role_guides: mahjong_core::shape::role_guides()
            .into_iter()
            .map(|g| RoleGuideView {
                role: format!("{:?}", g.role),
                name: g.role.name().to_string(),
                priority: g.role.priority(),
                measure: g.measure.to_string(),
                meaning: g.meaning.to_string(),
                when_to_break: g.when_to_break.to_string(),
                pitfall: g.pitfall.to_string(),
                cue: g.cue.to_string(),
                anchors: g
                    .anchors
                    .iter()
                    .map(|ranks| {
                        ranks
                            .iter()
                            .map(|&r| tile_view(Tile::from_suited(0, r)))
                            .collect()
                    })
                    .collect(),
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
                occurrence_pct: g.occurrence_pct,
                uke_kinds: g.uke.kinds,
                uke_tiles: g.uke.tiles,
                uke_meld_tiles: g.uke.meld_tiles,
                units: g.units,
                role: g.role.name().to_string(),
                priority: g.role.priority(),
                role_hint: g.role.hint().to_string(),
                variant_count: g.variant_count,
                also: g.also,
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
