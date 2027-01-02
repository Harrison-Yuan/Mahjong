//! 系统教学内容（由浅入深）：
//! ① 认识术语 → ② 胡牌牌型与实战概率 → ③ 听牌形态（下叫概率）→ ④ 打牌策略。
//!
//! 全部牌例都在单元测试中用引擎（`decompose` / `score_win` / `tenpai::waits`）校验，
//! 保证教学数据与规则实现始终一致；概率数据来自 10 万局专家口径 Bot 自对弈实测。

use crate::fan::WinFlags;
use crate::hand::HandView;
use crate::rules::{default_ruleset, find_ruleset, RuleConfig};
use crate::shanten;
use crate::tenpai;
use crate::tile::{Tile, TileCounts};
use crate::variant::{self, VariantKind, VariantProfile, VariantStatus};

#[derive(Clone, Debug)]
pub struct Term {
    pub id: &'static str,
    pub category: &'static str,
    pub name: &'static str,
    /// 术语定义（规则相关数字由预设生成，不写死）
    pub definition: String,
    /// 可选示例牌（牌种索引转换）
    pub example: Vec<Tile>,
    pub example_note: &'static str,
}

#[derive(Clone, Debug)]
pub struct PatternLesson {
    pub fan_id: &'static str,
    pub name: String,
    pub value: u32,
    /// 实测出现率（占全部和牌局的百分比；0 表示 1000 局样本中未出现）
    pub occurrence_pct: f32,
    /// 1..=5，越大越难成型
    pub difficulty: u8,
    /// 14 张和牌示例
    pub example: Vec<Tile>,
    pub example_win_tile: Tile,
    pub summary: String,
    pub tips: String,
}

#[derive(Clone, Copy, Debug)]
pub struct WaitTileInfo {
    pub tile: Tile,
    pub remaining: u8,
}

#[derive(Clone, Debug)]
pub struct WaitShapeLesson {
    pub id: &'static str,
    pub name: &'static str,
    /// 13 张听牌示例
    pub example: Vec<Tile>,
    pub description: &'static str,
    /// 提示（规则相关番值由预设生成）
    pub tip: String,
    /// 由引擎实时计算的听牌张与剩余枚数
    pub waits: Vec<WaitTileInfo>,
    pub total_remaining: u16,
}

#[derive(Clone, Debug)]
pub struct StrategyLesson {
    pub id: &'static str,
    pub level: u8,
    pub level_name: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    /// 要点（规则相关数字由预设生成）
    pub points: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct LearnStats {
    pub sample_hands: u32,
    pub win_rate_pct: f32,
    pub self_draw_share_pct: f32,
    pub discard_win_share_pct: f32,
    pub avg_total_fan: f32,
    pub avg_main_fan: f32,
    /// 起手向听分布：0 / 1 / 2 / 3 / 4+ 向听占比
    pub start_shanten_pct: [f32; 5],
    pub method_note: String,
}

/// 下叫策略统计（10 万局四人 Bot 自对弈实测）。
#[derive(Clone, Debug)]
pub struct TenpaiStrategyStats {
    pub sample_hands: u32,
    pub sample_seats: u32,
    /// 起手向听 → 下叫率 / 和牌率 / 平均净分
    pub start_shanten: Vec<TenpaiBucket>,
    /// 首次下叫听牌张数（分组）→ 和牌率 / 平均净分
    pub wait_remaining: Vec<TenpaiBucket>,
    /// 首次下叫听牌种类 → 和牌率 / 平均净分
    pub wait_kinds: Vec<TenpaiBucket>,
    /// 首次下叫巡目（累计弃牌数）→ 和牌率 / 平均净分
    pub tenpai_turn: Vec<TenpaiBucket>,
    /// 下叫时无豆 / 有豆
    pub pass_stats: Vec<PassStat>,
    /// 和牌 / 听牌未和 / 未听牌 的场均净分构成
    pub category_net: Vec<CategoryNet>,
    /// 点胡 / 自摸
    pub win_method: Vec<TenpaiBucket>,
    /// 各主番和牌者场均净收益
    pub fan_net: Vec<FanNetStat>,
    /// 下叫后「账面等张 → 墙内真值」三口径实测（`calibration theory`）
    pub wait_truth: WaitTruth,
    /// 核心结论（可直接用于教学卡片；规则相关数字由预设生成）
    pub conclusions: Vec<String>,
    pub method_note: String,
}

/// 下叫后的进张就是和牌张：账面剩余（4 − 自己已有）≠ 牌墙里真能摸到的枚数。
///
/// 数值来源：`examples/calibration.rs` 的 `theory` 段——12000 手随机发牌恰好听牌的手牌，
/// 看不见的 95 张里只有 55 张在牌墙（对手暗手 40 张摸不到），所以墙内真值平均是账面的 0.58 倍。
/// 三口径必须一起报：A 天真（把账面枚数全当在墙里）= 高估 21pt；
/// B 期望（×0.58）= 与实测只差 1pt；C 真值（本局墙内实际枚数）= 应恰好等于实测。
#[derive(Clone, Debug)]
pub struct WaitTruth {
    /// 抽样听牌手数（`calibration theory`）
    pub sample_hands: u32,
    /// 平均账面等张（`waits.remaining` 之和，= 4 − 自己手里已有）
    pub avg_face: f32,
    /// 其中真在牌墙里的平均枚数
    pub avg_wall: f32,
    /// 墙内 / 账面 系数（牌墙 55 / 看不见 95）
    pub wall_factor: f32,
    /// 实测自摸率 %
    pub measured_pct: f32,
    /// A 天真口径 %：把账面枚数全当在墙里
    pub naive_pct: f32,
    /// B 期望口径 %：账面枚数 × 系数
    pub expected_pct: f32,
    /// C 墙内真值口径 %：本局牌墙里实际存在的目标枚数
    pub truth_pct: f32,
    /// 按账面等张分档（天真 / 真值 / 实测）
    pub buckets: Vec<WaitTruthBucket>,
}

#[derive(Clone, Debug)]
pub struct WaitTruthBucket {
    pub label: &'static str,
    pub n: u64,
    /// A 天真口径 %
    pub naive_pct: f32,
    /// C 墙内真值口径 %
    pub truth_pct: f32,
    /// 实测 %
    pub measured_pct: f32,
}

#[derive(Clone, Debug)]
pub struct TenpaiBucket {
    pub label: &'static str,
    pub n: u64,
    /// 和牌率（占该桶样本的百分比）
    pub win_rate_pct: f32,
    /// 可选：下叫率（仅起手向听章节使用）
    pub tenpai_rate_pct: Option<f32>,
    /// 场均净分
    pub avg_net: f32,
}

#[derive(Clone, Debug)]
pub struct PassStat {
    pub label: &'static str,
    pub n: u64,
    pub win_rate_pct: f32,
    pub point_win_rate_pct: f32,
    pub avg_net: f32,
}

#[derive(Clone, Debug)]
pub struct CategoryNet {
    pub label: &'static str,
    pub n: u64,
    pub avg_net: f32,
    pub fan_net: f32,
    pub gang_net: f32,
    pub chicken_net: f32,
    pub chajiao_net: f32,
    pub penalty_net: f32,
}

#[derive(Clone, Debug)]
pub struct FanNetStat {
    pub name: &'static str,
    pub count: u64,
    pub avg_net: f32,
}

/// 牌型优先级：留什么 / 打什么。
#[derive(Clone, Debug)]
pub struct PriorityRule {
    pub rank: u8,
    pub name: &'static str,
    /// 操作建议，如 "优先保留" / "优先打出"
    pub action: &'static str,
    pub reason: &'static str,
    /// 实战含义：这型牌在牌桌上到底值什么、什么局面下例外。与 reason（为什么排这个名次）分开写，
    /// 学员做题时要看的是这一句。
    pub play_meaning: &'static str,
    pub example: Vec<Tile>,
    pub example_note: &'static str,
}

#[derive(Clone, Debug)]
pub struct ShapeCaseCandidate {
    pub tile: Tile,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    pub is_best: bool,
}

/// 实战牌型取舍案例（由引擎实时计算各弃牌的向听与进张）。
#[derive(Clone, Debug)]
pub struct ShapeCase {
    pub title: &'static str,
    pub scenario: &'static str,
    /// 14 张手牌
    pub hand: Vec<Tile>,
    pub best_shanten: i8,
    pub best_discards: Vec<Tile>,
    pub candidates: Vec<ShapeCaseCandidate>,
    pub takeaway: &'static str,
}

/// 当前玩法信息与教学策略。
#[derive(Clone, Debug)]
pub struct VariantInfo {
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
    /// 后续规划玩法（川麻 / 国标），用于展示教学扩展路线
    pub roadmap: Vec<VariantRoadmapItem>,
}

#[derive(Clone, Debug)]
pub struct VariantRoadmapItem {
    pub kind: String,
    pub name: String,
    pub short_name: String,
    pub status: String,
    pub stance: String,
    pub focus: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Curriculum {
    pub ruleset_id: String,
    pub ruleset_name: String,
    pub terms: Vec<Term>,
    pub patterns: Vec<PatternLesson>,
    pub wait_shapes: Vec<WaitShapeLesson>,
    /// 打牌地基（五搭子 / 先定将 / 好形与愚形）
    pub basics: Vec<StrategyLesson>,
    /// 高阶攻防策略（通行证 / 鸡牌 / 胡过 / 防守）
    pub strategies: Vec<StrategyLesson>,
    pub stats: LearnStats,
    pub tenpai_strategy: TenpaiStrategyStats,
    pub priority_rules: Vec<PriorityRule>,
    pub shape_case: ShapeCase,
    /// 做牌路线规划（如何做牌型）教学
    pub planning_lessons: Vec<StrategyLesson>,
    /// 当前玩法与教学策略（按玩法区分，不写死在页面）
    pub variant: VariantInfo,
}

fn tiles(indices: &[u8]) -> Vec<Tile> {
    indices.iter().map(|&i| Tile(i)).collect()
}

/// 默认预设立场的整套教学内容（兼容旧调用）。
pub fn curriculum() -> Curriculum {
    curriculum_for_rules(default_ruleset())
}

/// 按规则预设 id 生成教学包；未知 id 回落到默认预设。
pub fn curriculum_for_ruleset(ruleset_id: &str) -> Curriculum {
    let rules = find_ruleset(ruleset_id).unwrap_or_else(default_ruleset);
    curriculum_for_rules(rules)
}

/// 按规则预设生成教学包（教学数字 / 策略文案 / 课程筛选都由同一份 `RuleConfig` 推导）。
pub fn curriculum_for_rules(rules: &RuleConfig) -> Curriculum {
    let profile = variant::profile_for_ruleset(&rules.id).unwrap_or_else(variant::current_profile);
    match profile.kind {
        VariantKind::Zhuaji => build_measured_curriculum(profile, rules),
        _ => build_planned_curriculum(profile),
    }
}

/// 按玩法档案生成教学包：新玩法注册 profile 后在此接入对应教学包，共用同一套数据结构与页面。
pub fn curriculum_for(profile: &VariantProfile) -> Curriculum {
    match profile.kind {
        VariantKind::Zhuaji => {
            let rules = profile.rules().unwrap_or_else(default_ruleset);
            build_measured_curriculum(profile, rules)
        }
        _ => build_planned_curriculum(profile),
    }
}

fn build_variant_info(profile: &VariantProfile) -> VariantInfo {
    VariantInfo {
        kind: profile.kind.key().to_string(),
        key: profile.key.to_string(),
        name: profile.name.to_string(),
        short_name: profile.short_name.to_string(),
        status: profile.status.label().to_string(),
        tile_set: profile.tile_set.to_string(),
        key_rules: profile.key_rules.iter().map(|s| s.to_string()).collect(),
        stance: profile.stance.to_string(),
        teaching_focus: profile.teaching_focus.iter().map(|s| s.to_string()).collect(),
        variant_notes: profile.variant_notes.iter().map(|s| s.to_string()).collect(),
        defense_notes: profile.defense_notes.iter().map(|s| s.to_string()).collect(),
        route_priorities: profile
            .route_priorities
            .iter()
            .map(|s| s.to_string())
            .collect(),
        roadmap: variant::all_profiles()
            .iter()
            .filter(|p| p.status == VariantStatus::Planned && p.key != profile.key)
            .map(|p| VariantRoadmapItem {
                kind: p.kind.key().to_string(),
                name: p.name.to_string(),
                short_name: p.short_name.to_string(),
                status: p.status.label().to_string(),
                stance: p.stance.to_string(),
                focus: p
                    .teaching_focus
                    .iter()
                    .take(3)
                    .map(|s| s.to_string())
                    .collect(),
            })
            .collect(),
    }
}

/// 用规则预设生成玩法策略（策略文案与数值全部来自同一份预设，不再写死在静态档案里）。
fn build_rules_strategy_info(profile: &VariantProfile, rules: &RuleConfig) -> VariantInfo {
    let strategy = variant::strategy_for_rules(rules);
    let mut info = build_variant_info(profile);
    info.kind = profile.kind.key().to_string();
    info.key = rules.id.clone();
    info.name = strategy.name;
    info.short_name = strategy.short_name;
    info.status = profile.status.label().to_string();
    info.tile_set = strategy.tile_set;
    info.key_rules = strategy.key_rules;
    info.stance = strategy.stance;
    info.teaching_focus = strategy.teaching_focus;
    info.variant_notes = strategy.variant_notes;
    info.defense_notes = strategy.defense_notes;
    info.route_priorities = strategy.route_priorities;
    info
}

/// 默认预设（实测数据的采集口径）；其它预设的番值 / 门槛不同，实测数字只能当量级参照。
fn measured_ruleset() -> &'static RuleConfig {
    default_ruleset()
}

fn stats_provenance_note(rules: &RuleConfig) -> String {
    let base = measured_ruleset();
    if rules.id == base.id {
        String::new()
    } else {
        format!(
            "当前选择的预设是「{}」，而以下实测数字采集自默认预设「{}」；番值 / 门槛 / 鸡豆参数不同时数值仅作量级参照。",
            rules.name, base.name
        )
    }
}

fn build_measured_curriculum(profile: &VariantProfile, rules: &RuleConfig) -> Curriculum {
    let mut patterns = build_patterns(rules);
    // 按实测出现率从高到低排序（稳定排序，稀有牌型内部保持原定义顺序）
    patterns.sort_by(|a, b| {
        b.occurrence_pct
            .partial_cmp(&a.occurrence_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let provenance = stats_provenance_note(rules);
    let mut stats = build_learn_stats();
    if !provenance.is_empty() {
        stats.method_note = format!("{} {}", provenance, stats.method_note);
    }
    let mut tenpai = build_tenpai_strategy_stats(rules);
    if !provenance.is_empty() {
        tenpai.method_note = format!("{} {}", provenance, tenpai.method_note);
    }
    Curriculum {
        ruleset_id: rules.id.clone(),
        ruleset_name: rules.name.clone(),
        terms: build_terms(rules),
        patterns,
        wait_shapes: build_wait_shapes(rules),
        basics: build_basics(),
        strategies: build_strategies(rules),
        stats,
        tenpai_strategy: tenpai,
        priority_rules: build_priority_rules(),
        shape_case: build_shape_case(),
        planning_lessons: build_planning_lessons(profile, rules),
        variant: build_rules_strategy_info(profile, rules),
    }
}

fn build_learn_stats() -> LearnStats {
    LearnStats {
        sample_hands: 100_000,
        win_rate_pct: 96.23,
        self_draw_share_pct: 59.87,
        discard_win_share_pct: 40.13,
        avg_total_fan: 5.00,
        avg_main_fan: 4.17,
        start_shanten_pct: [0.27, 7.47, 41.17, 44.53, 6.56],
        method_note:
            "10 万局四人专家口径 Bot 自对弈实测（全牌池进张 + 首巡报听 + 提速碰；该批统计采集于旧防守口径，默认 Bot 现已关闭防守权重，数值仅作量级参照）；起手向听分布基于 40 万手起手牌。"
                .to_string(),
    }
}

/// 规划中玩法的占位教学包：复用同一 Curriculum 结构与前端页面，接入规则后补充统计与牌例。
fn build_planned_curriculum(profile: &VariantProfile) -> Curriculum {
    Curriculum {
        ruleset_id: profile.ruleset_id.unwrap_or_default().to_string(),
        ruleset_name: profile.name.to_string(),
        terms: Vec::new(),
        patterns: Vec::new(),
        wait_shapes: Vec::new(),
        basics: Vec::new(),
        strategies: Vec::new(),
        stats: LearnStats {
            sample_hands: 0,
            win_rate_pct: 0.0,
            self_draw_share_pct: 0.0,
            discard_win_share_pct: 0.0,
            avg_total_fan: 0.0,
            avg_main_fan: 0.0,
            start_shanten_pct: [0.0; 5],
            method_note: "该玩法规则与统计数据待接入。".to_string(),
        },
        tenpai_strategy: TenpaiStrategyStats {
            sample_hands: 0,
            sample_seats: 0,
            start_shanten: Vec::new(),
            wait_remaining: Vec::new(),
            wait_kinds: Vec::new(),
            tenpai_turn: Vec::new(),
            pass_stats: Vec::new(),
            category_net: Vec::new(),
            win_method: Vec::new(),
            fan_net: Vec::new(),
            wait_truth: WaitTruth {
                sample_hands: 0,
                avg_face: 0.0,
                avg_wall: 0.0,
                wall_factor: 0.0,
                measured_pct: 0.0,
                naive_pct: 0.0,
                expected_pct: 0.0,
                truth_pct: 0.0,
                buckets: Vec::new(),
            },
            conclusions: Vec::new(),
            method_note: "该玩法统计数据待接入。".to_string(),
        },
        priority_rules: Vec::new(),
        shape_case: ShapeCase {
            title: "该玩法教学包规划中",
            scenario: "",
            hand: Vec::new(),
            best_shanten: 8,
            best_discards: Vec::new(),
            candidates: Vec::new(),
            takeaway: "待规则预设与引擎检测器接入后，补充牌例与实战统计。",
        },
        planning_lessons: build_planning_lessons(profile, default_ruleset()),
        variant: build_variant_info(profile),
    }
}

fn build_planning_lessons(profile: &VariantProfile, rules: &RuleConfig) -> Vec<StrategyLesson> {
    if profile.kind != VariantKind::Zhuaji {
        return vec![
            StrategyLesson {
                id: "variant_overview",
                level: 1,
                level_name: "玩法策略",
                title: profile.name,
                summary: profile.stance,
                points: profile.teaching_focus.iter().map(|s| s.to_string()).collect(),
            },
            StrategyLesson {
                id: "variant_routes",
                level: 2,
                level_name: "路线优先级",
                title: "做牌路线与取舍",
                summary: "按玩法规则先定路线，再比较速度与收益。",
                points: profile.route_priorities.iter().map(|s| s.to_string()).collect(),
            },
            StrategyLesson {
                id: "variant_notes",
                level: 3,
                level_name: "易错点",
                title: "玩法专属策略与防守",
                summary: "这些要点由玩法档案驱动，页面不写死。",
                points: profile
                    .variant_notes
                    .iter()
                    .chain(profile.defense_notes.iter())
                    .copied()
                    .map(|s| s.to_string())
                    .collect(),
            },
        ];
    }
    let gate = rules.win_gate.min_fan_by_discard;
    let daduizi_point = rules.fan_display("da_dui_zi").map_or_else(
        || "大对子：对子多且碰牌顺、已有 2–3 刻/对；专家口径实测承诺做牌为负（-2 ~ -10 分/局），所以顺路做、不硬凑。"
                .to_string(),
        |d| {
            if rules.requires_pass_for_ron() && rules.fan_value("da_dui_zi") >= gate {
                format!(
                    "大对子（{}）：对子多且碰牌顺、已有 2–3 刻/对；{} 番正好达到点胡门槛（≥{} 番）。专家口径实测承诺做牌为负（-2 ~ -10 分/局），所以顺路做、不硬凑。",
                    d,
                    rules.fan_value("da_dui_zi"),
                    gate
                )
            } else {
                format!(
                    "大对子（{}）：对子多且碰牌顺、已有 2–3 刻/对。专家口径实测承诺做牌为负（-2 ~ -10 分/局），所以顺路做、不硬凑。",
                    d
                )
            }
        },
    );
    let gang_signal = if rules.gang.grants_pass {
        "出现暗杠/补杠 → 拿通行证。"
    } else {
        "出现暗杠/补杠 → 先算杠分与向听是否退化。"
    };
    vec![
        StrategyLesson {
            id: "plan_three_steps",
            level: 1,
            level_name: "做牌三步法",
            title: "看结构 → 算差距 → 算承诺成本",
            summary: "做牌型不是先想做什么大牌，而是先分清「该瞄准什么」和「值不值得为它改变打法」。",
            points: vec![
                "看结构：数对子数量、同花色张数、刻子/副露，判断哪条路线有基础。".to_string(),
                "算差距：用专用向听衡量——七对看对子数，大对子看刻子/对子，清一色看只留目标花色后的向听；与最快向听比较，慢就不能当目标。".to_string(),
                "算承诺成本：锁死一条路线要放弃碰牌、放弃更快听牌、后盘还要多付放炮与查叫，这些在 20 万局专家口径自对弈里都是实打实的负分。".to_string(),
                "铁律一：目标牌型不得比最快向听慢；铁律二：除非实测承诺溢价为正（专家口径下只有清一色专用 ≤2 向听微正），否则不改变按最快向听打的动作。".to_string(),
            ],
        },
        StrategyLesson {
            id: "plan_four_routes",
            level: 2,
            level_name: "四条主路线",
            title: "这手牌适合做什么：对号入座",
            summary: "把起手牌快速归入四条主路线之一，是新手到进阶最重要的一步。",
            points: vec![
                "平胡速攻（默认）：散牌多、2–4 向听，保持五搭子 + 两面，先下叫；占实战和牌 64.1%，也是其余路线的比较基准。".to_string(),
                "七对：起手 5 对（1 向听）只是顺路看一眼，6 对即听；不要为它拒绝碰牌——专家口径实测锁死七对 1 向听仅 +0.8 分/局持平、2 向听起每局亏 11~15 分，而按最快向听打本来就有约 14% 和成七对。".to_string(),
                daduizi_point,
                "清一色：同花色 ≥10 张（专用 ≤2 向听、零滞后）是唯一可能微正的改做路线（+1.5~2 分/局）；3 向听起转负（-1 分/局），4 向听以上强做每局亏 6~11 分。".to_string(),
            ],
        },
        StrategyLesson {
            id: "plan_switch",
            level: 3,
            level_name: "转型时机",
            title: "什么时候转路线，什么时候收手",
            summary: "牌型是动态选择：摸到关键牌就转，条件走坏就收。",
            points: vec![
                format!(
                    "转路线信号：摸到第 6 对 → 直接锁死七对（此时已听牌，改做零成本）；同花色突破 10 张 → 看清一色；对子连续碰出 → 看大对子；{}",
                    gang_signal
                ),
                "收手信号：大牌路线比最快向听慢 ≥2 步，或关键张已见 3–4 张（绝张）→ 立刻回到平胡速攻。".to_string(),
                "牌墙越薄越不该改做：实测后盘（牌墙 <20 张）强行做牌只会多付查叫与放炮，正溢价按剩余牌墙衰减。".to_string(),
                "听牌后不轻易换听：10 万局实测听牌未和场均仅 -2.20，未听牌 -16.17（鸡分 -9.69 是最大失血）。".to_string(),
                "进阶：同时保留两条路线（速度路线 + 大牌路线），等摸牌决定走哪条，不要提前锁死。".to_string(),
            ],
        },
    ]
}

fn build_priority_rules() -> Vec<PriorityRule> {
    vec![
        PriorityRule {
            rank: 1,
            name: "完整面子（顺子 / 刻子）",
            action: "优先保留",
            reason: "手牌骨架。除大牌路线或防守需要外不拆；拆面子等于向听退步。",
            play_meaning:
                "实战含义：它已经把「4 块」里的一格填死了，剩下的张数只取决于还缺几块。\
                 手里有 2 副面子 + 1 将，就是 1 向听级别的牌。例外只有两种：做清一色要把这副拆去凑同花色，\
                 或者别人报听、这张正好是现物可以安全打出。",
            example: tiles(&[0, 1, 2]),
            example_note: "123 万一组成型",
        },
        PriorityRule {
            rank: 2,
            name: "两面搭子（如 45）",
            action: "优先保留",
            reason: "两种和牌张、理论最多 8 张，进张最多；同向听时优先于嵌张 / 边张。",
            play_meaning:
                "实战含义：听牌时是双面听，最多能等 8 张；愚形只听 4 张，胡牌率差一倍。\
                 开局它也是最容易兑现的一块（摸 3 张里就有 1 张能用上）。\
                 例外：手牌 4 块已经满、又已有将时，第二个两面属于可拆的余量，别为它拆复合形。",
            example: tiles(&[3, 4]),
            example_note: "45 万听 3 / 6 万",
        },
        PriorityRule {
            rank: 3,
            name: "中张四连形（如 2345）",
            action: "保留整体，切两端",
            reason: "灵活复合形：可切一端直接变成 234 / 345 面子，也可当作两个搭子（23 + 45）继续变化；不要拆中间张。",
            play_meaning:
                "实战含义：一张牌同时喂两块（3456 = 34 + 56），摸 2 或 7 时两块同时变好——这是图鉴里\
                 唯一既涨整手受入（+4.24 枚）又降向听（−0.52 步）的形状。\
                 同样算主力形，三四五六（28 枚、28 枚都能一步成面子）明显强于\
                 一二三四（20 枚、0 枚一步成面子），靠中张的那份才算数。",
            example: tiles(&[1, 2, 3, 4]),
            example_note: "2345 万：切 2 留 345，切 5 留 234",
        },
        PriorityRule {
            rank: 4,
            name: "对子",
            action: "按需保留",
            reason: "可作将牌或碰成刻子；1 对最稳，2 对看双碰 / 七对，3 对以上根据路线取舍。块数已够时多余对子可拆。",
            play_meaning:
                "实战含义：一个对子＝「将来的将牌」+「碰成刻子的候选」双保险，别人打出来你还能碰。\
                 手里必须留住一对做将，否则整手算不出向听；但第 3 对以后就不再增值，\
                 只做七对 / 大对子路线时才继续留。碰牌要算番：本玩法里乱碰会丢自摸与门前清。",
            example: tiles(&[13, 13]),
            example_note: "55 筒",
        },
        PriorityRule {
            rank: 5,
            name: "嵌张搭子（如 35）",
            action: "次优保留",
            reason: "只有 1 种和牌张、理论 4 张，比两面少一半；没有更好搭子时才保留。",
            play_meaning:
                "实战含义：只听中间那一张，但它是「会升级的愚形」——摸到 2、4、6 任意一张都能变成两面\
                 或成品面子，所以比边张值钱。听牌阶段就别留它了：嵌张听 4 张 vs 两面听 8 张。",
            example: tiles(&[2, 4]),
            example_note: "35 万只听 4 万",
        },
        PriorityRule {
            rank: 6,
            name: "边张搭子（12 / 89）",
            action: "优先拆",
            reason: "只有一种和牌张（4 张），且 1、9 侧灵活性最差；缺搭子时才留。",
            play_meaning:
                "实战含义：只听一张，而且升级方向是死的（12 只能等 3，摸 4 也救不回成两面）。\
                 搭子过剩时先拆它；唯一例外是做一九相关的牌型，或已经听牌在等了。",
            example: tiles(&[0, 1]),
            example_note: "12 万只听 3 万",
        },
        PriorityRule {
            rank: 7,
            name: "中张孤张（3–7）",
            action: "其次打出",
            reason: "保留价值高于边张：更容易摸到相邻牌组成两面搭子；但相比成型搭子仍优先打。",
            play_meaning:
                "实战含义：它是下一个两面的胚胎——孤张 5 摸 3 / 4 / 6 / 7 都能开出好搭子，\
                 孤张 1 只能摸 2、3。\
                 但别把浮张当搭子数进块数里，块数要按引擎拆解结果数（多出来的算富余块）。\
                 中张还有一个副作用：中期打出去容易放铳，防守时要往后排。",
            example: tiles(&[4]),
            example_note: "孤张 5 万",
        },
        PriorityRule {
            rank: 8,
            name: "边张孤张（1、9）",
            action: "最先打出",
            reason: "只能组成边张或嵌张，价值最低（除非做七对 / 大对子）。",
            play_meaning:
                "实战含义：成搭概率最低、成好搭概率近乎为零，开局先处理掉最划算。\
                 例外三条：手里已有 7 对以上走大对子；这张已经出现过 3 张、留着绝对安全\
                 （末盘当安全牌用）；或者刚摸到、先打别的保持手牌张数节奏。",
            example: tiles(&[8]),
            example_note: "孤张 9 万",
        },
    ]
}

/// 2345m + 45p 的经典取舍案例：引擎实时计算各弃牌结果。
fn build_shape_case() -> ShapeCase {
    // 2345m + 45p + 567s + 222s + 99s（14 张）
    let indices = [
        1, 2, 3, 4, // 2345m
        12, 13, // 45p
        22, 23, 24, // 567s
        19, 19, 19, // 222s
        26, 26, // 99s
    ];
    let hand = tiles(&indices);
    let counts = TileCounts::of(&hand);
    let mut raw: Vec<(Tile, i8, u16)> = Vec::new();
    for kind in 0..crate::tile::KIND_COUNT as u8 {
        let tile = Tile(kind);
        if counts.count(tile) == 0 {
            continue;
        }
        let mut after = counts;
        after.remove(tile);
        let after_hand = HandView::from_concealed(after);
        let s = shanten::shanten(&after, 0);
        // 进张统一按原始 14 张可见牌计算剩余枚数（含刚打出的牌）
        let uk_total = crate::ukeire::ukeire(&after_hand, &counts).total;
        raw.push((tile, s, uk_total));
    }
    let best_shanten = raw.iter().map(|x| x.1).min().unwrap_or(8);
    let best_ukeire = raw
        .iter()
        .filter(|x| x.1 == best_shanten)
        .map(|x| x.2)
        .max()
        .unwrap_or(0);
    let mut candidates: Vec<ShapeCaseCandidate> = raw
        .into_iter()
        .map(|(tile, shanten_after, ukeire_total)| ShapeCaseCandidate {
            tile,
            shanten_after,
            ukeire_total,
            is_best: shanten_after == best_shanten && ukeire_total == best_ukeire,
        })
        .collect();
    candidates.sort_by(|a, b| {
        b.is_best
            .cmp(&a.is_best)
            .then(a.shanten_after.cmp(&b.shanten_after))
            .then(b.ukeire_total.cmp(&a.ukeire_total))
            .then(a.tile.cmp(&b.tile))
    });
    let best_discards: Vec<Tile> = candidates
        .iter()
        .filter(|c| c.is_best)
        .map(|c| c.tile)
        .collect();
    ShapeCase {
        title: "2345 万 + 45 筒：打 2 还是拆 45？",
        scenario: "手牌：2345m + 45p + 567s + 222s + 99s（14 张）。2345 是四连形，45p 是两面搭子，该打哪一张？",
        hand,
        best_shanten,
        best_discards,
        candidates,
        takeaway: "打 2m 或 5m：四连形切一端立即变成 345 / 234 面子，保留 45p 听 3p / 6p（8 张）直接下叫。打中间 3m / 4m 或拆 45p 都会退成 1 向听——中间张不能拆，两面搭子优先于破坏结构。",
    }
}

/// 下叫策略统计（10 万局四人专家口径 Bot 自对弈实测，采集口径为默认预设）。
fn build_tenpai_strategy_stats(rules: &RuleConfig) -> TenpaiStrategyStats {
    let bucket = |label, n, win_rate_pct, avg_net| TenpaiBucket {
        label,
        n,
        win_rate_pct,
        tenpai_rate_pct: None,
        avg_net,
    };
    let gate = rules.win_gate.min_fan_by_discard;
    let dan_diao = rules.fan_display("dan_diao");
    let mut conclusions: Vec<String> = vec![
        "越早下叫越赚：≤8 张弃牌（约前 2 轮）下叫，和牌率 49.6%、场均 +15.5；拖到 27 张弃牌后才下叫只剩 25.4%、+3.2。".to_string(),
        "高手局里慢的惩罚更重：起手 2 向听以内才是正收益区间（平均 +1.6 以上）；3 向听以上平均 -2.3 以下，先求防守控损，不要强追大牌。".to_string(),
    ];
    let low_wait_note = if let Some(ref d) = dan_diao {
        if rules.requires_pass_for_ron() && rules.fan_value("dan_diao") >= gate {
            format!("而 ≤3 张的单钓（{}，无豆也可点胡）有 37.0%", d)
        } else if let Some(ref d) = dan_diao {
            format!("而 ≤3 张的单钓（{}）有 37.0%", d)
        } else {
            "而 ≤3 张的高番单钓口有 37.0%".to_string()
        }
    } else {
        "而 ≤3 张的高番单钓口有 37.0%".to_string()
    };
    conclusions.push(format!(
        "张数重要，但「能不能点胡」更重要：4 张的普通嵌张 / 双碰口只有 30.0%，{}，≥9 张多面听 50.4%。",
        low_wait_note
    ));
    if rules.requires_pass_for_ron() {
        conclusions.push(
            "有豆下叫是放大器：有通行证和牌率 51.2%、点胡率 39.2%（无豆仅 33.0% / 11.7%），平均净分 +13.3 vs +6.4。"
                .to_string(),
        );
    }
    if rules.has_chicken() {
        conclusions.push(
            "下叫本身就是防守：听牌未和场均仅 -2.20（鸡分 +2.92 抵消大部分支出），未听牌为 -16.17，其中鸡分 -9.69 是最大失血点。"
                .to_string(),
        );
    } else {
        conclusions.push(
            "下叫本身就是防守：听牌未和场均仅 -2.20，未听牌为 -16.17——保持听牌本身就是正收益。"
                .to_string(),
        );
    }
    conclusions.push(
        "高番听牌值得保留：单钓 / 七对 / 龙七对和牌者场均 +34.3 / +33.7 / +67.5，远高于平胡 +19.2；专家打法里单钓占全部和牌的 32.2%——碰杠成形后暗手剩一对，天然带出单钓口。"
            .to_string(),
    );
    conclusions.push(
        "自摸比点胡更值钱：自摸场均 +29.5，点胡 +16.8（自摸 +1 番且三家付分）；扩大可自摸的进张面本身就是收益。"
            .to_string(),
    );
    conclusions.push(
        "下叫后的每一张有效进张都是和牌张：账面上「剩 4 张」平均只有 2.86 张真在牌墙里——看不见的 95 张里只有 55 张能被摸到（对手暗手里扣着的摸不到），墙内枚数要把账面 ×0.58 才是期望真值。"
            .to_string(),
    );
    conclusions.push(
        "按账面枚数直接算自摸率会高估近 21 个百分点：账面上等 4 张天真算 70.3%、实际只有 48.2%；等 8 张 92.2% → 74.7%。×0.58 的期望口径 53.9% 与实测 53.0% 只差 0.9pt。"
            .to_string(),
    );
    TenpaiStrategyStats {
        sample_hands: 100_000,
        sample_seats: 400_000,
        start_shanten: vec![
            TenpaiBucket {
                label: "0 向听（起手已听）",
                n: 1094,
                win_rate_pct: 55.58,
                tenpai_rate_pct: Some(100.00),
                avg_net: 32.32,
            },
            TenpaiBucket {
                label: "1 向听",
                n: 29877,
                win_rate_pct: 37.59,
                tenpai_rate_pct: Some(89.41),
                avg_net: 7.99,
            },
            TenpaiBucket {
                label: "2 向听",
                n: 164688,
                win_rate_pct: 27.08,
                tenpai_rate_pct: Some(75.51),
                avg_net: 1.56,
            },
            TenpaiBucket {
                label: "3 向听",
                n: 178115,
                win_rate_pct: 20.03,
                tenpai_rate_pct: Some(63.58),
                avg_net: -2.25,
            },
            TenpaiBucket {
                label: "4+ 向听",
                n: 26226,
                win_rate_pct: 15.76,
                tenpai_rate_pct: Some(54.50),
                avg_net: -4.95,
            },
        ],
        wait_remaining: vec![
            bucket("≤3 张（多为单钓 / 高番口）", 33496, 36.99, 10.41),
            bucket("4 张（双碰 / 嵌边张）", 124591, 30.02, 5.55),
            bucket("5–6 张（有损耗的两面 / 双嵌）", 11240, 42.76, 12.16),
            bucket("7–8 张（新鲜两面）", 103293, 36.85, 6.66),
            bucket("≥9 张（三面 / 多面听）", 7084, 50.37, 11.39),
        ],
        wait_kinds: vec![
            bucket("1 种和牌张", 133997, 31.62, 6.89),
            bucket("2 种和牌张", 136546, 36.23, 6.77),
            bucket("3 种以上", 9161, 48.00, 10.61),
        ],
        tenpai_turn: vec![
            bucket("≤8（前 2 轮）", 17663, 49.59, 15.45),
            bucket("9–14", 42600, 44.49, 10.63),
            bucket("15–20", 59994, 38.75, 8.59),
            bucket("21–26", 59570, 33.41, 6.51),
            bucket("27+（约 7 轮后）", 99877, 25.41, 3.16),
        ],
        pass_stats: vec![
            PassStat {
                label: "无豆（无通行证）",
                n: 257826,
                win_rate_pct: 32.98,
                point_win_rate_pct: 11.65,
                avg_net: 6.42,
            },
            PassStat {
                label: "有豆（通行证）",
                n: 21878,
                win_rate_pct: 51.19,
                point_win_rate_pct: 39.23,
                avg_net: 13.30,
            },
        ],
        category_net: vec![
            CategoryNet {
                label: "和牌",
                n: 96232,
                avg_net: 24.44,
                fan_net: 16.28,
                gang_net: 1.46,
                chicken_net: 6.57,
                chajiao_net: 0.00,
                penalty_net: 0.13,
            },
            CategoryNet {
                label: "听牌未和",
                n: 183365,
                avg_net: -2.20,
                fan_net: -5.07,
                gang_net: -0.17,
                chicken_net: 2.92,
                chajiao_net: 0.19,
                penalty_net: -0.07,
            },
            CategoryNet {
                label: "未听牌",
                n: 120403,
                avg_net: -16.17,
                fan_net: -5.29,
                gang_net: -0.91,
                chicken_net: -9.69,
                chajiao_net: -0.29,
                penalty_net: 0.00,
            },
        ],
        win_method: vec![
            bucket("点胡", 38617, 40.13, 16.82),
            bucket("自摸", 57615, 59.87, 29.54),
        ],
        fan_net: vec![
            FanNetStat {
                name: "平胡",
                count: 61701,
                avg_net: 19.16,
            },
            FanNetStat {
                name: "单钓",
                count: 30936,
                avg_net: 34.29,
            },
            FanNetStat {
                name: "七对",
                count: 2197,
                avg_net: 33.70,
            },
            FanNetStat {
                name: "大对子",
                count: 1245,
                avg_net: 20.88,
            },
            FanNetStat {
                name: "龙七对",
                count: 55,
                avg_net: 67.49,
            },
            FanNetStat {
                name: "清一色",
                count: 76,
                avg_net: 39.32,
            },
        ],
        wait_truth: build_wait_truth(),
        conclusions,
        method_note:
            "10 万局四人专家口径 Bot 自对弈（40 万座位样本）：进张按全牌池计算、首巡报听、提速碰（该批统计采集于旧防守口径，默认 Bot 现已关闭防守权重，数值仅作量级参照）。统计首次下叫时的听牌张数 / 种类 / 巡目 / 是否有豆，以及和牌与净分构成；绝对值仅用于比较策略优劣。"
                .to_string(),
    }
}

/// 下叫后三口径实测表（`calibration theory`，12000 手听牌）。
fn build_wait_truth() -> WaitTruth {
    let row = |label, n, naive_pct, truth_pct, measured_pct| WaitTruthBucket {
        label,
        n,
        naive_pct,
        truth_pct,
        measured_pct,
    };
    WaitTruth {
        sample_hands: 12_000,
        avg_face: 4.95,
        avg_wall: 2.86,
        wall_factor: 0.58,
        measured_pct: 52.98,
        naive_pct: 73.96,
        expected_pct: 53.92,
        truth_pct: 52.87,
        buckets: vec![
            row("等 1 张", 36, 25.5, 17.0, 16.7),
            row("等 2 张", 204, 44.8, 27.1, 31.9),
            row("等 3 张", 2562, 59.4, 38.1, 37.2),
            row("等 4 张", 5335, 70.3, 47.6, 48.2),
            row("等 5 张", 65, 78.5, 55.2, 58.5),
            row("等 6 张", 532, 84.5, 61.6, 59.6),
            row("等 7 张", 792, 88.9, 68.7, 67.6),
            row("等 8 张", 2073, 92.2, 73.7, 74.7),
            row("等 9 张", 84, 94.5, 77.1, 72.6),
            row("等 10 张", 66, 96.2, 81.9, 81.8),
            row("等 11 张", 230, 97.4, 84.6, 82.6),
        ],
    }
}

fn build_terms(rules: &RuleConfig) -> Vec<Term> {
    let gate = rules.win_gate.min_fan_by_discard;
    let self_gate = rules.win_gate.min_fan_by_self_draw;
    let cfg = &rules.chicken;
    let has_chicken = rules.has_chicken();
    let pass_gate = rules.requires_pass_for_ron();
    let allow_chi = rules.allow_chi;
    let add_value = |id: &str| rules.additive(id).map(|f| f.value).unwrap_or(0);
    let di_long = rules
        .main_fan("di_long")
        .map(|f| format!("本玩法计{}（{} 番），", f.name, f.value))
        .unwrap_or_default();
    let dan_diao_desc = match rules.fan_display("dan_diao") {
        Some(d) => format!("本玩法计{}，是副露手最常见的凑番出路。", d),
        None => "单钓将牌和牌。".to_string(),
    };
    let mut list = vec![
        // 牌组基础
        Term {
            id: "shunzi",
            category: "牌组基础",
            name: "顺子",
            definition: "同花色三张连续牌，如 123 万。和牌的基本面子之一。".to_string(),
            example: tiles(&[0, 1, 2]),
            example_note: "一、二、三万",
        },
        Term {
            id: "kezi",
            category: "牌组基础",
            name: "刻子",
            definition: "三张相同的牌；通过碰或杠亮出的称为明刻。".to_string(),
            example: tiles(&[0, 0, 0]),
            example_note: "三张一万",
        },
        Term {
            id: "jiang",
            category: "牌组基础",
            name: "将牌（雀头）",
            definition: "和牌中唯一的一对，如 55 筒。".to_string(),
            example: tiles(&[13, 13]),
            example_note: "五筒对子",
        },
        Term {
            id: "dazi",
            category: "牌组基础",
            name: "搭子",
            definition: "还差 1 张就能成为面子的两张牌，分为两面、嵌张、边张与对子搭。".to_string(),
            example: tiles(&[3, 4]),
            example_note: "四五万：两面搭子，摸 3 万或 6 万成顺子",
        },
        Term {
            id: "liangmian",
            category: "牌组基础",
            name: "两面搭子",
            definition: "两张连续中张，如 45 万，可听 3 万与 6 万两种牌，进张最多。".to_string(),
            example: tiles(&[3, 4]),
            example_note: "四、五万",
        },
        Term {
            id: "kanzhang",
            category: "牌组基础",
            name: "嵌张搭子",
            definition: "相隔一张的搭子，如 35 万只听 4 万，进张只有 4 张。".to_string(),
            example: tiles(&[2, 4]),
            example_note: "三、五万，嵌四万",
        },
        Term {
            id: "bianzhang",
            category: "牌组基础",
            name: "边张搭子",
            definition: "12 万只听 3 万、89 万只听 7 万，灵活性最差。".to_string(),
            example: tiles(&[0, 1]),
            example_note: "一、二万，边三万",
        },
        Term {
            id: "duizi",
            category: "牌组基础",
            name: "对子",
            definition: "两张相同的牌，可作将牌，也可碰成刻子。".to_string(),
            example: tiles(&[9, 9]),
            example_note: "一对一万筒",
        },
        Term {
            id: "guzhang",
            category: "牌组基础",
            name: "孤张（浮牌）",
            definition: "与周围牌没有关联的单张，通常是弃牌首选；中张孤张价值高于边张。".to_string(),
            example: tiles(&[26]),
            example_note: "九条孤张",
        },
        Term {
            id: "fulu",
            category: "牌组基础",
            name: "副露",
            definition: if allow_chi {
                "吃、碰、杠亮出的牌组；本玩法可以吃牌。".to_string()
            } else {
                "碰、杠亮出的牌组；本玩法只能碰杠，不能吃。".to_string()
            },
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "anshou",
            category: "牌组基础",
            name: "暗手",
            definition: "尚未亮出的手牌。副露越多，暗手越少，牌型变化也越少。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        // 向听与听牌
        Term {
            id: "xiangting",
            category: "向听与听牌",
            name: "向听数",
            definition: "距离听牌还差几步：0 向听 = 已听牌，1 向听 = 再进一张有效牌即可听牌。".to_string(),
            example: Vec::new(),
            example_note: "向听越小，下叫越快",
        },
        Term {
            id: "jinzhang",
            category: "向听与听牌",
            name: "进张（有效牌）",
            definition: "摸到后能降低向听的牌；进张总数 = 各有效牌剩余枚数之和。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "tingpai",
            category: "向听与听牌",
            name: "听牌（下叫）",
            definition: "只差 1 张牌即可和牌的状态。听牌越早，和牌机会越大。".to_string(),
            example: tiles(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]),
            example_note: "示例听五筒",
        },
        Term {
            id: "hepaizhang",
            category: "向听与听牌",
            name: "和牌张 / 剩余枚数",
            definition: "能让自己和牌的牌；剩余枚数 = 4 − 场上已见张数。".to_string(),
            example: Vec::new(),
            example_note: "见过越多，实际剩余越少",
        },
        Term {
            id: "duomianting",
            category: "向听与听牌",
            name: "多面听",
            definition: "同一手牌可和 3 种以上牌，如 23456 形可和 1 / 4 / 7。".to_string(),
            example: tiles(&[0, 1, 2, 3, 4, 5, 13, 13, 19, 20, 21, 22, 23]),
            example_note: "三面听：和牌张 2/5/8 条",
        },
        Term {
            id: "zimo",
            category: "向听与听牌",
            name: "自摸",
            definition: format!("自己摸到和牌张；自摸最低 {} 番即可和牌（平胡也能自摸）。", self_gate),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "dianhu",
            category: "向听与听牌",
            name: "点胡（放炮）",
            definition: if pass_gate {
                format!("和他人打出的牌。无通行证时点胡需 ≥{} 番。", gate)
            } else {
                format!("和他人打出的牌。点胡最低需 ≥{} 番。", gate)
            },
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "qiangganghu",
            category: "向听与听牌",
            name: "抢杠胡",
            definition: format!(
                "抢走他人补杠的那张牌和牌，+{} 番{}。",
                add_value("qiang_gang_hu"),
                if has_chicken { "，被抢者包三家且鸡豆全烧" } else { "" }
            ),
            example: Vec::new(),
            example_note: "",
        },
        // 对局与结算
        Term {
            id: "baoting",
            category: "对局与结算",
            name: "报听",
            definition: format!(
                "首巡听牌时可声明报听，之后摸打不换牌、不杠；报听后点胡不受门槛限制，+{} 番。",
                add_value("bao_ting")
            ),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "lianzhuang",
            category: "对局与结算",
            name: "连庄",
            definition: format!(
                "庄家连续坐庄；每连一庄 +{} 番，可叠加。",
                add_value("lian_zhuang")
            ),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "chajiao",
            category: "对局与结算",
            name: "查叫",
            definition: "黄牌流局时亮牌判听：未听者向每个听牌者赔付其听牌型番值。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        // 捉鸡特色
        Term {
            id: "tongxingzheng",
            category: "捉鸡特色",
            name: "通行证（豆）",
            definition: format!(
                "{}；无通行证时点胡需 ≥{} 番，自摸需 ≥{} 番；有通行证任意番型可点胡。",
                if rules.gang.grants_pass {
                    "任意杠获得通行证"
                } else {
                    "点胡达到门槛才可和牌"
                },
                gate,
                self_gate
            ),
            example: Vec::new(),
            example_note: "本玩法核心规则：做杠既是得分也是通行证",
        },
        Term {
            id: "jipai",
            category: "捉鸡特色",
            name: "鸡牌（常鸡）",
            definition: format!(
                "幺鸡（1 条）{} 番/张、乌骨鸡（8 筒）{} 番/张{}。",
                cfg.yaoji_fan,
                cfg.wuguji_fan,
                if cfg.requires_ting {
                    "，仅听牌 / 和牌后生效"
                } else {
                    ""
                }
            ),
            example: tiles(&[18, 16]),
            example_note: "幺鸡与乌骨鸡",
        },
        Term {
            id: "fanpaiji",
            category: "捉鸡特色",
            name: "翻牌鸡",
            definition: format!(
                "胡牌后翻开牌墙指示牌，同花色 +1（9 转 1）为翻牌鸡，每张 {} 番。",
                cfg.next_tile_fan
            ),
            example: tiles(&[8, 0]),
            example_note: "指示牌九万 → 翻牌鸡为一万",
        },
        Term {
            id: "jinji",
            category: "捉鸡特色",
            name: "金鸡",
            definition: format!(
                "翻出的鸡牌恰好是 1 条或 8 筒时，常鸡升级：金幺鸡 {} 番、金乌骨鸡 {} 番。",
                cfg.gold_yaoji_fan, cfg.gold_wuguji_fan
            ),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "chongfengji",
            category: "捉鸡特色",
            name: "冲锋鸡",
            definition: format!(
                "本局首张打出的幺鸡/乌骨鸡：打出者计冲幺鸡 +{} 番、冲乌骨鸡 +{} 番。",
                cfg.chongfeng_yaoji, cfg.chongfeng_wuguji
            ),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "zerenji",
            category: "捉鸡特色",
            name: "责任鸡",
            definition: format!(
                "首张幺鸡/乌骨鸡被碰或杠走：打出者赔碰/杠者 {} / {} 番，不再计冲锋番。",
                cfg.zeren_yaoji, cfg.zeren_wuguji
            ),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "baoji",
            category: "捉鸡特色",
            name: "包鸡",
            definition: "未听牌玩家已亮出（打出/碰/杠）的幺鸡、乌骨鸡，按其番数赔给听牌玩家。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        // 牌桌行话：牌桌上真实会喊的说法
        Term {
            id: "xunmu",
            category: "牌桌行话",
            name: "巡目",
            definition: "四家各摸打一次算一巡。牌局过半（中盘）之后就要开始兼顾防守与读牌。".to_string(),
            example: Vec::new(),
            example_note: "教练面板里的「巡目进度」就是按牌墙消耗折算",
        },
        Term {
            id: "paihe",
            category: "牌桌行话",
            name: "牌河（舍牌区）",
            definition: "各家打出的牌摆成的区域，是读牌唯一能依据的公开信息：谁打过什么、哪一色一张没打，都从这里看。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "paiqiang",
            category: "牌桌行话",
            name: "牌墙 / 海底",
            definition: "还没摸的牌堆叫牌墙（牌山）；最后一张可摸的牌叫「海底」，摸完就黄牌。".to_string(),
            example: Vec::new(),
            example_note: "牌墙剩余越少，等特定进张的概率越低",
        },
        Term {
            id: "huangpai",
            category: "牌桌行话",
            name: "黄牌（荒庄 / 流局）",
            definition: if has_chicken {
                "牌墙摸完仍无人和牌。黄牌不等于平局：要亮牌查叫，未下叫的赔已下叫的，已亮出的鸡还要包赔。".to_string()
            } else {
                "牌墙摸完仍无人和牌。黄牌时按玩法规则亮牌查叫 / 查花猪，未下叫的要赔已下叫的。".to_string()
            },
            example: Vec::new(),
            example_note: "所以「保听」本身就是分数",
        },
        Term {
            id: "du_sheng",
            category: "牌桌行话",
            name: "独胜",
            definition: "一家和牌立即终局结算，不像血战到底那样继续打；多家同时想和同一张时按顺时针最近的一家优先（截胡）。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "menqing",
            category: "牌桌行话",
            name: "门清（门前清）",
            definition: "一次都没碰、没杠，全部牌都扣在暗手。本玩法不为门清单独加番，但七对、地龙、龙七对必须门清才成立。".to_string(),
            example: Vec::new(),
            example_note: "碰一次就破功，做七对前要想清楚还能不能碰",
        },
        Term {
            id: "mingshou",
            category: "牌桌行话",
            name: "明手（亮牌）",
            definition: "已经碰杠亮出的部分。明手越多，暗手越少，别人越容易推断你在等什么。".to_string(),
            example: Vec::new(),
            example_note: "读牌主要看明手组数与牌河花色",
        },
        Term {
            id: "gen",
            category: "牌桌行话",
            name: "根（四归一）",
            definition: format!(
                "暗手里 4 张同一张牌且没杠出去。{}川麻叫「根」；一旦杠出去只剩豆分，番就没了。",
                di_long
            ),
            example: tiles(&[0, 0, 0, 0]),
            example_note: "四张一万留在手里",
        },
        Term {
            id: "dou_names",
            category: "牌桌行话",
            name: "点豆 / 闷豆 / 转弯豆 / 憨包豆",
            definition: format!(
                "四种杠的本地叫法：点豆＝明杠（别人打的，{} 倍），闷豆＝暗杠（{} 倍），转弯豆＝碰后补杠（{} 倍），憨包豆＝不赢分但同样给通行证（{} 倍）。",
                rules.gang.dian_dou, rules.gang.men_dou, rules.gang.zhuanwan_dou, rules.gang.hanbao_dou
            ),
            example: Vec::new(),
            example_note: "任意杠都拿通行证；转弯豆会被抢杠",
        },
        Term {
            id: "haidi_laoyue",
            category: "牌桌行话",
            name: "海底捞月",
            definition: format!(
                "自摸牌墙的最后一张，+{} 番。牌墙见底时别放弃，最后一张也是番。",
                add_value("haidi_laoyue").max(1)
            ),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "hedi_laoyu",
            category: "牌桌行话",
            name: "河底捞鱼",
            definition: format!(
                "和牌墙最后一张所对应的弃牌（别人海底打出的那张）点胡，+{} 番。",
                add_value("hedi_laoyu").max(1)
            ),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "gang_shang",
            category: "牌桌行话",
            name: "杠上开花 / 杠上炮",
            definition: format!(
                "杠后补牌立刻自摸＝杠上开花（+{} 番）；杠后补牌打出去被人和＝杠上炮（对方 +{} 番）。杠之前先想想这一进一出。",
                add_value("gang_shang_hua").max(1),
                add_value("gang_shang_pao").max(1)
            ),
            example: Vec::new(),
            example_note: "会改变向听或送出危险牌时，宁可不杠",
        },
        Term {
            id: "guoshui",
            category: "牌桌行话",
            name: "过水（同巡禁胡）",
            definition: "同一巡里能点胡却选了「过」，在自己再次摸牌或碰杠之前不能再点胡，只能等自摸。".to_string(),
            example: Vec::new(),
            example_note: "能胡就胡，过水基本等于白丢一次机会",
        },
        Term {
            id: "jiehu",
            category: "牌桌行话",
            name: "截胡（抢和）",
            definition: "一张牌多家都要和。本玩法是独胜制，按出牌者往后的顺序，离得最近的一家优先拿走。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "zhafu",
            category: "牌桌行话",
            name: "诈胡",
            definition: if pass_gate {
                format!(
                    "牌型不成立或没达到番值门槛（无豆点胡平胡，点胡需 ≥{} 番）却宣布和牌，按包赔处理，是新手最容易犯的错。",
                    gate
                )
            } else {
                "牌型不成立或没达到番值门槛却宣布和牌，按包赔处理，是新手最容易犯的错。".to_string()
            },
            example: Vec::new(),
            example_note: "点胡前先确认有没有通行证",
        },
        Term {
            id: "xianggong",
            category: "牌桌行话",
            name: "相公",
            definition: "手牌张数不对（多张＝大相公，少张＝小相公），本局失去和牌资格，只能陪打到黄牌。".to_string(),
            example: Vec::new(),
            example_note: "碰杠后忘记补牌是常见原因",
        },
        Term {
            id: "wu_dazi",
            category: "牌桌行话",
            name: "五搭子",
            definition: "和牌要 4 组面子 + 1 对将，正好 5 块。手上凑够 5 组候选块后，再多出来的牌就是该打的浮牌。".to_string(),
            example: Vec::new(),
            example_note: "先数块数，再决定打哪张",
        },
        // 防守黑话
        Term {
            id: "sheng_shu",
            category: "防守黑话",
            name: "生张 / 熟张",
            definition: "场上从未出现过的牌是生张（可能点炮），已经出现过的叫熟张（相对安全）。牌墙越短，生张越危险。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "xianwu",
            category: "防守黑话",
            name: "现物",
            definition: "某家牌河里已经出现过的牌，打给他明显更安全。注意本玩法没有振听限制，赢家自己打过的牌照样能和：实测现物／生张放铳率比约 0.28～0.55，现物不是绝对安全。".to_string(),
            example: tiles(&[13]),
            example_note: "五筒在该家牌河出现过",
        },
        Term {
            id: "jinpai",
            category: "防守黑话",
            name: "筋牌（一路熟）",
            definition: "与已舍牌同线的 1-4-7 / 2-5-8 / 3-6-9。比如他打过 6 万，3、9 万就是筋，风险比生张低一档；但对方已报听时不能当现物用。".to_string(),
            example: tiles(&[5, 2, 8]),
            example_note: "打过六万 → 三万、九万是筋",
        },
        Term {
            id: "zhuida",
            category: "防守黑话",
            name: "追打 / 抄熟张",
            definition: "上家打什么就跟着打什么，是防守期最省脑子的安全打法；三家都打过的牌对谁都明显更安全，但同样不是绝对安全（无振听）。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "koupai",
            category: "防守黑话",
            name: "扣牌",
            definition: "明知危险也不打，把某张（某色）死扣在手里，既防人也为自己留进张。扣太久会拖慢向听，需要权衡。".to_string(),
            example: Vec::new(),
            example_note: "",
        },
        Term {
            id: "chai_pao",
            category: "防守黑话",
            name: "拆炮牌（退让）",
            definition: "为了防守，把已成搭甚至已成面的牌拆掉改打熟张——用速度换安全，慢手遇到报听时最常见的选择。".to_string(),
            example: Vec::new(),
            example_note: "实测：把防守权重常态化每局净亏约 0.5 分，只在对手报听／快成形时才值得退让",
        },
        // 补进听牌章节的黑话
        Term {
            id: "tingkou",
            category: "向听与听牌",
            name: "听口（听牌形状）",
            definition: "听牌时和牌张的组合形状：两面 / 双碰 / 嵌张 / 边张 / 单钓 / 三面 / 四面。听口越宽、剩余枚数越多，和牌率越高。".to_string(),
            example: tiles(&[11, 12, 13, 14, 15]),
            example_note: "三至七筒的五连形：听二、五、八筒，就是一种宽听口",
        },
        Term {
            id: "ka_xin_wu",
            category: "向听与听牌",
            name: "卡心五（嵌张俗称）",
            definition: "4、6 夹着中间的 5（如 46 万只听 5 万），本地话叫「卡心五」，只有 4 张可和，属愚形。".to_string(),
            example: tiles(&[3, 5]),
            example_note: "四万、六万，卡五万",
        },
        Term {
            id: "diao_jiang",
            category: "向听与听牌",
            name: "吊将（钓将）",
            definition: format!("面子全齐、只剩一对差一张成将，即单钓。{}", dan_diao_desc),
            example: tiles(&[26, 26]),
            example_note: "单钓九条成将",
        },
        Term {
            id: "loutou_pai",
            category: "牌组基础",
            name: "老头牌（幺九牌）",
            definition: "1、9 数牌与字牌的统称，靠张最少、成搭最难，通常是开局第一批要打掉的牌。".to_string(),
            example: tiles(&[0, 8, 27]),
            example_note: "一万、九万、东风",
        },
        Term {
            id: "zhongzhang",
            category: "牌组基础",
            name: "中张",
            definition: "4-6 的数字牌。靠张最多、最容易与邻牌成搭，价值最高，一般留到最后才考虑打。".to_string(),
            example: tiles(&[3, 4, 5]),
            example_note: "四、五、六万",
        },
    ];
    // 规则没启用的术语不展示（例如没有鸡牌 / 通行证的预设就不该出现捉鸡特色词条）。
    list.retain(|t| match t.id {
        "tongxingzheng" => pass_gate || rules.gang.grants_pass,
        "jipai" => has_chicken && (cfg.yaoji_fan > 0 || cfg.wuguji_fan > 0),
        "fanpaiji" => has_chicken && cfg.reveal_after_win && cfg.next_tile_fan > 0,
        "jinji" => has_chicken && (cfg.gold_yaoji_fan > 0 || cfg.gold_wuguji_fan > 0),
        "chongfengji" => has_chicken && (cfg.chongfeng_yaoji > 0 || cfg.chongfeng_wuguji > 0),
        "zerenji" => has_chicken && (cfg.zeren_yaoji > 0 || cfg.zeren_wuguji > 0),
        "baoji" => has_chicken && cfg.baoji,
        "dou_names" => rules.gang.grants_pass || has_chicken,
        "haidi_laoyue" => rules.additive("haidi_laoyue").is_some(),
        "hedi_laoyu" => rules.additive("hedi_laoyu").is_some(),
        "guoshui" => rules.furiten.pass_win_block,
        "baoting" => rules.additive("bao_ting").is_some(),
        _ => true,
    });
    list
}

fn build_patterns(rules: &RuleConfig) -> Vec<PatternLesson> {
    // 番值、门槛、名称全部读自当前规则预设；预设里没有的番种直接不展示。
    // 出现率为默认预设下 10 万局专家口径 Bot 自对弈实测（占和牌比例）。
    let gate = rules.win_gate.min_fan_by_discard;
    let pass_gate = rules.requires_pass_for_ron();
    let v = |id: &str| rules.fan_value(id);
    let has = |id: &str| rules.main_fan(id).is_some();
    let mut out: Vec<PatternLesson> = Vec::new();

    if has("ping_hu") {
        let tips = if pass_gate {
            format!(
                "和牌率的绝对主力。核心是速度与进张：保持五搭子、多做两面搭子，先下叫再谈番数。注意无豆时平胡不能点胡，需要自摸或先拿通行证（点胡需 ≥{} 番）。",
                gate
            )
        } else {
            "和牌率的绝对主力。核心是速度与进张：保持五搭子、多做两面搭子，先下叫再谈番数。".to_string()
        };
        out.push(PatternLesson {
            fan_id: "ping_hu",
            name: rules.fan_name("ping_hu").to_string(),
            value: v("ping_hu"),
            occurrence_pct: 64.12,
            difficulty: 1,
            example: tiles(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13]),
            example_win_tile: Tile(9),
            summary: format!(
                "最基础、最快的和牌方式：4 组面子 + 1 对将，未命中其他主番时计 {} 番。",
                v("ping_hu")
            ),
            tips,
        });
    }
    if has("dan_diao") {
        let tips = if pass_gate && v("dan_diao") >= gate {
            format!(
                "实战第二常见的高番牌型。虽然只和 3 张，但 {} 番已满足无豆点胡门槛（≥{} 番）；副露多时注意保留单钓机会。",
                v("dan_diao"),
                gate
            )
        } else {
            "实战第二常见的高番牌型。虽然只和 3 张，但番值高；副露多时注意保留单钓机会。"
                .to_string()
        };
        out.push(PatternLesson {
            fan_id: "dan_diao",
            name: rules.fan_name("dan_diao").to_string(),
            value: v("dan_diao"),
            occurrence_pct: 32.15,
            difficulty: 2,
            example: tiles(&[0, 0, 0, 1, 1, 1, 2, 2, 2, 12, 13, 14, 26, 26]),
            example_win_tile: Tile(26),
            summary: format!(
                "和牌张正好组成将牌（单钓将），{} 番；不计大对子。碰杠多、暗手只剩 2 张时自然形成。",
                v("dan_diao")
            ),
            tips,
        });
    }
    if has("qi_dui") {
        let long_note = if has("long_qi_dui") {
            format!("含四归一即成{}（{} 番）。", rules.fan_name("long_qi_dui"), v("long_qi_dui"))
        } else {
            String::new()
        };
        out.push(PatternLesson {
            fan_id: "qi_dui",
            name: rules.fan_name("qi_dui").to_string(),
            value: v("qi_dui"),
            occurrence_pct: 2.28,
            difficulty: 2,
            example: tiles(&[0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 9, 9, 10, 10]),
            example_win_tile: Tile(10),
            summary: format!(
                "7 个对子成和，{} 番。无需副露，6 对即听牌，是重要的“第二速度路线”。",
                v("qi_dui")
            ),
            tips: format!(
                "起手 5 对（1 向听）才是顺路看一眼，6 对即听；不要为七对拒绝碰牌或拆好形——承诺成本见「做牌路线」。{}",
                long_note
            ),
        });
    }
    if has("da_dui_zi") {
        let gate_note = if pass_gate {
            if v("da_dui_zi") >= gate {
                format!("正好达到无豆点胡门槛（≥{} 番）。", gate)
            } else {
                format!("点胡仍需凑够 ≥{} 番。", gate)
            }
        } else {
            "顺路可做的刻子路线。".to_string()
        };
        let tips = if pass_gate && v("da_dui_zi") >= gate {
            format!(
                "对子多、碰牌顺利时转型。本玩法里大对子最大价值是 {} 番可直接点胡，不必依赖通行证。",
                v("da_dui_zi")
            )
        } else {
            "对子多、碰牌顺利时转型；对子不够时不要为了大牌放弃两面搭子。".to_string()
        };
        out.push(PatternLesson {
            fan_id: "da_dui_zi",
            name: rules.fan_name("da_dui_zi").to_string(),
            value: v("da_dui_zi"),
            occurrence_pct: 1.29,
            difficulty: 2,
            example: tiles(&[0, 0, 0, 1, 1, 1, 2, 2, 2, 21, 21, 21, 22, 22]),
            example_win_tile: Tile(21),
            summary: format!(
                "4 组刻子/杠 + 将，{} 番——{}",
                v("da_dui_zi"), gate_note
            ),
            tips,
        });
    }
    if has("di_long") {
        let mut combo = String::new();
        if has("shuang_di_long") {
            combo.push_str(&format!("双地龙 {}、", v("shuang_di_long")));
        }
        if has("san_di_long") {
            combo.push_str(&format!("三地龙 {}，", v("san_di_long")));
        }
        let flush_note = if has("qing_yi_se") {
            format!("叠清一色另计 {} 番。", v("qing_yi_se"))
        } else {
            String::new()
        };
        out.push(PatternLesson {
            fan_id: "di_long",
            name: rules.fan_name("di_long").to_string(),
            value: v("di_long"),
            occurrence_pct: 0.61,
            difficulty: 4,
            example: tiles(&[0, 0, 0, 0, 1, 2, 12, 13, 14, 15, 16, 17, 22, 22]),
            example_win_tile: Tile(2),
            summary: format!(
                "标准型和牌，暗手含一整副未杠出的四张同牌（四归一/根），{} 番；{}{}",
                v("di_long"),
                combo,
                flush_note
            ),
            tips: "四归一必须留在手里当“根”——杠出去只算豆分、不再算地龙；七对含四归一走的则是龙七对 / 清龙背，两条路线互斥。".to_string(),
        });
    }
    if has("qing_yi_se") {
        out.push(PatternLesson {
            fan_id: "qing_yi_se",
            name: rules.fan_name("qing_yi_se").to_string(),
            value: v("qing_yi_se"),
            occurrence_pct: 0.08,
            difficulty: 5,
            example: tiles(&[0, 0, 1, 1, 2, 2, 3, 4, 5, 6, 7, 8, 4, 4]),
            example_win_tile: Tile(6),
            summary: format!(
                "全部牌同一花色，{} 番；常与七对 / 大对子 / 单钓叠加成大牌。",
                v("qing_yi_se")
            ),
            tips: "起手同花色 10 张以上才考虑改做，且专用向听须 ≤2 向听才可能微正（+1.5~2 分/局）；3 向听起转负，4 向听以上强做每局亏 6~11 分——对手会防守并抢速度，强做大牌比新手环境更亏。".to_string(),
        });
    }
    if has("long_qi_dui") {
        out.push(PatternLesson {
            fan_id: "long_qi_dui",
            name: rules.fan_name("long_qi_dui").to_string(),
            value: v("long_qi_dui"),
            occurrence_pct: 0.06,
            difficulty: 3,
            example: tiles(&[0, 0, 0, 0, 1, 1, 2, 2, 9, 9, 10, 10, 11, 11]),
            example_win_tile: Tile(0),
            summary: format!(
                "七对中含四归一（4 张同牌未杠未碰），{} 番。",
                v("long_qi_dui")
            ),
            tips: "已有 3 张同牌 + 多对子时最有希望；第 4 张可自摸或碰杠获得，注意别把四归一杠掉（杠了不再算七对）。".to_string(),
        });
    }
    if has("qing_qi_dui") {
        out.push(PatternLesson {
            fan_id: "qing_qi_dui",
            name: rules.fan_name("qing_qi_dui").to_string(),
            value: v("qing_qi_dui"),
            occurrence_pct: 0.002,
            difficulty: 5,
            example: tiles(&[9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 15, 15, 17, 17]),
            example_win_tile: Tile(17),
            summary: format!("清一色 + 七对，{} 番。", v("qing_qi_dui")),
            tips: "需要同花色对子密集，通常起手同花色 5–6 对才值得追；否则优先考虑七对或清一色单项。".to_string(),
        });
    }
    if has("qing_da_dui") {
        out.push(PatternLesson {
            fan_id: "qing_da_dui",
            name: rules.fan_name("qing_da_dui").to_string(),
            value: v("qing_da_dui"),
            occurrence_pct: 0.01,
            difficulty: 4,
            example: tiles(&[0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4]),
            example_win_tile: Tile(3),
            summary: format!("清一色 + 大对子，{} 番。", v("qing_da_dui")),
            tips: "同花色对子 / 刻子多时顺其自然；对子不够时不要为了大牌放弃两面搭子。".to_string(),
        });
    }
    if has("qing_dan_diao") {
        out.push(PatternLesson {
            fan_id: "qing_dan_diao",
            name: rules.fan_name("qing_dan_diao").to_string(),
            value: v("qing_dan_diao"),
            occurrence_pct: 0.01,
            difficulty: 5,
            example: tiles(&[0, 1, 2, 0, 1, 2, 0, 1, 2, 3, 4, 5, 6, 6]),
            example_win_tile: Tile(6),
            summary: format!("清一色 + 单钓将，{} 番。", v("qing_dan_diao")),
            tips: "清一色路线的自然衍生物；听牌时注意保持单钓将（暗手只剩将牌一张待和）。".to_string(),
        });
    }
    if has("qing_long_qi_dui") {
        out.push(PatternLesson {
            fan_id: "qing_long_qi_dui",
            name: rules.fan_name("qing_long_qi_dui").to_string(),
            value: v("qing_long_qi_dui"),
            occurrence_pct: 0.0,
            difficulty: 5,
            example: tiles(&[0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5]),
            example_win_tile: Tile(0),
            summary: format!(
                "清一色 + 龙七对，{} 番（本预设的大牌之一）。",
                v("qing_long_qi_dui")
            ),
            tips: "可遇不可求：需要同花色对子密集且有四归一。起手条件不满足时不要刻意追。".to_string(),
        });
    }
    if has("tian_hu") {
        out.push(PatternLesson {
            fan_id: "tian_hu",
            name: rules.fan_name("tian_hu").to_string(),
            value: v("tian_hu"),
            occurrence_pct: 0.004,
            difficulty: 5,
            example: tiles(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13]),
            example_win_tile: Tile(13),
            summary: format!("庄家起手 14 张即和牌，{} 番。", v("tian_hu")),
            tips: "纯运气，不可作为打法目标；记牌型图鉴即可。".to_string(),
        });
    }
    if has("di_hu") {
        out.push(PatternLesson {
            fan_id: "di_hu",
            name: rules.fan_name("di_hu").to_string(),
            value: v("di_hu"),
            occurrence_pct: 0.02,
            difficulty: 5,
            example: tiles(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13]),
            example_win_tile: Tile(9),
            summary: format!("闲家首巡自摸或胡庄家首张，{} 番。", v("di_hu")),
            tips: "同样属于运气牌；首巡听牌时留意自己是否满足地胡条件。".to_string(),
        });
    }
    out
}

fn build_wait_shapes(rules: &RuleConfig) -> Vec<WaitShapeLesson> {
    let dan_diao = rules.fan_display("dan_diao");
    let tanki_tip = match dan_diao {
        Some(ref d) if rules.requires_pass_for_ron() && rules.fan_value("dan_diao") >= rules.win_gate.min_fan_by_discard => {
            format!("单钓张数最少，但成牌即为{}；无豆时也能点胡，是高番与速度的取舍点。", d)
        }
        Some(ref d) => format!("单钓张数最少，但成牌即为{}，是速度与番值的取舍点。", d),
        None => "单钓张数最少，但成牌就是高番将牌，是速度与番值的取舍点。".to_string(),
    };
    let raw: Vec<WaitShapeLesson> = vec![
        WaitShapeLesson {
            id: "ryanmen",
            name: "两面听",
            example: tiles(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13]),
            description: "23 筒听 1 筒 / 4 筒：两种和牌张，理论最多 8 张，是最理想的好形听牌。",
            tip: "优先把搭子做成两面：理论张数约是嵌张 / 边张的两倍；但实战还要看番值与门槛——普通 4 张口约 30.0%，7–8 张约 36.9%，≤3 张的高番单钓口反而有 37.0%（见下叫数据）。".to_string(),
            waits: Vec::new(),
            total_remaining: 0,
        },
        WaitShapeLesson {
            id: "multi_three",
            name: "三面听（23456 形）",
            example: tiles(&[0, 1, 2, 3, 4, 5, 13, 13, 19, 20, 21, 22, 23]),
            description: "23456 条是经典连续形，可和 1 / 4 / 7 条三种牌，理论最多 11 张。",
            tip: "高手的标志：遇到连续形（23456、34567 等）不要急着拆，先算清多面听。".to_string(),
            waits: Vec::new(),
            total_remaining: 0,
        },
        WaitShapeLesson {
            id: "kanchan",
            name: "嵌张听",
            example: tiles(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 13, 13]),
            description: "13 筒嵌 2 筒：只有一种和牌张，理论最多 4 张。",
            tip: "嵌张比两面少一半和牌张；只有在大牌路线或别无选择时才保留。".to_string(),
            waits: Vec::new(),
            total_remaining: 0,
        },
        WaitShapeLesson {
            id: "penchan",
            name: "边张听",
            example: tiles(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 13, 13]),
            description: "12 筒只听 3 筒：一种和牌张，理论最多 4 张，且 3 筒常被别人需要。",
            tip: "12 与 89 是最差的搭子，早巡可拆；尽量改造成两面搭子。".to_string(),
            waits: Vec::new(),
            total_remaining: 0,
        },
        WaitShapeLesson {
            id: "shanpon",
            name: "双碰听",
            example: tiles(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 13, 14, 14]),
            description: "55 筒 + 66 筒双碰：看似两种和牌张，但各自已持 2 张，合计只剩 4 张。",
            tip: "双碰合计张数同嵌张；优点是碰牌后容易转大对子，缺点是听牌张数少。".to_string(),
            waits: Vec::new(),
            total_remaining: 0,
        },
        WaitShapeLesson {
            id: "tanki",
            name: "单钓听",
            example: tiles(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]),
            description: "4 组面子 + 单张 5 筒听 5 筒：只有一种和牌张，自己持 1 张，理论最多 3 张。",
            tip: tanki_tip,
            waits: Vec::new(),
            total_remaining: 0,
        },
    ];
    let mut out: Vec<WaitShapeLesson> = raw
        .into_iter()
        .map(|mut lesson| {
            let counts = TileCounts::of(&lesson.example);
            let hand = HandView::from_concealed(counts);
            let visible = hand.visible_counts();
            let ws = tenpai::waits(&hand, &visible, WinFlags::default(), rules);
            lesson.waits = ws
                .iter()
                .map(|w| WaitTileInfo {
                    tile: w.tile,
                    remaining: w.remaining,
                })
                .collect();
            lesson.total_remaining = ws.iter().map(|w| w.remaining as u16).sum();
            lesson
        })
        .collect();
    // 按和牌张数从多到少排序：三面 > 两面 > 嵌张/边张/双碰 > 单钓
    out.sort_by(|a, b| {
        b.total_remaining
            .cmp(&a.total_remaining)
            .then(a.id.cmp(b.id))
    });
    out
}

/// 打牌地基：先会看结构（五搭子 / 将 / 好形），再谈路线与高阶策略。
fn build_basics() -> Vec<StrategyLesson> {
    vec![
        StrategyLesson {
            id: "five_blocks",
            level: 1,
            level_name: "入门",
            title: "五搭子原理：先看清手牌结构",
            summary: "和牌 = 4 组面子 + 1 对将。把 13 张牌拆成 5 个“块”（4 个搭子 + 1 个对子），是全部牌效率的起点。",
            points: vec![
                "数一数手上有几组搭子：少于 4 组时优先补搭子，多于 4 组时拆掉最差的搭子。".to_string(),
                "搭子质量排序：两面 > 嵌张 > 边张 > 单张；对子既可做将也可碰。".to_string(),
                "每打一张牌之前问自己：打完后是几个搭子？少了还是更好了？".to_string(),
                "块数（面子 + 搭子）上限是 4：第 5 块起不算进向听，只是「富余块」——它摸到了也不让你更接近听牌，所以拆牌先从富余块下手。".to_string(),
                "取舍顺序：先数块数满没满 → 再比块贡献（面子 2 分、搭子 1 分）→ 同贡献比进张 → 再同进张比点位（靠中张的留）。".to_string(),
                "反例提醒：进张多 ≠ 更快。整手实测里，含成品面子的 5 张复合形（如 11234）向听降了 0.87 步，进张却反比随机散牌少 14.7 枚——它已经把 4 块预算占满了。".to_string(),
            ],
        },
        StrategyLesson {
            id: "pair_first",
            level: 1,
            level_name: "入门",
            title: "先定将，再处理孤张",
            summary: "有一对稳定的将牌，剩余 12 张才好规划成 4 组面子。",
            points: vec![
                "有两个对子时，保留更容易碰、更靠中间的对子做将。".to_string(),
                "孤张先打边张（1、9），中张孤张（3–7）保留价值更高，因为更容易组成两面。".to_string(),
                "不要为了“留着好看”而留三张不关联的孤张，它们会拖慢向听。".to_string(),
            ],
        },
        StrategyLesson {
            id: "good_shape",
            level: 2,
            level_name: "进阶",
            title: "好形与愚形：向听相同看进张",
            summary: "两手牌同样 1 向听，进张多的和牌率高出一大截。",
            points: vec![
                "两面听理论 8 张，嵌张/边张/双碰 4 张，单钓 3 张（未扣可见牌）。".to_string(),
                "同向听时优先选择进张更多的打法；不要只看“能不能听”，要看“听几张”。".to_string(),
                "保留 3–7 的中张搭子，它们更容易变成两面；1、2 与 8、9 的边搭价值最低。".to_string(),
                "但进张只在「块数没满」时才换得来速度：整手配对实测（40 万组）里，四连形是唯一既涨进张（+4.24 枚）又降向听（−0.52 步）的形状；三张的复合形进张再多（如 357 有 33 枚），向听也和随机三张持平。".to_string(),
                "所以先问“块数够不够”，再问“进张多不多”。块数够了还比进张，就会把已经成型的结构拆散。".to_string(),
            ],
        },
    ]
}

/// 高阶攻防：门槛 / 通行证、鸡牌、胡/过期望、读牌防守（按规则预设筛选与填数）。
fn build_strategies(rules: &RuleConfig) -> Vec<StrategyLesson> {
    let mut out = Vec::new();
    let gate = rules.win_gate.min_fan_by_discard;
    if rules.requires_pass_for_ron() {
        let da_dui_zi = rules.fan_value("da_dui_zi");
        let big = ["da_dui_zi", "dan_diao", "qi_dui"]
            .iter()
            .filter_map(|id| rules.fan_display(id))
            .collect::<Vec<_>>()
            .join("、");
        let title = if rules.gang.grants_pass {
            "通行证策略：本玩法的核心胜负手"
        } else {
            "点胡门槛策略：先够番再下叫"
        };
        let summary = if rules.gang.grants_pass {
            "无豆时平胡只能自摸；做杠不仅能拿豆分，还能让所有番型都能点胡。"
        } else {
            "点胡要求达到本预设的番数门槛；先规划能达标的牌型，再谈速度。"
        };
        out.push(StrategyLesson {
            id: "pass_strategy",
            level: 3,
            level_name: "高手",
            title,
            summary,
            points: vec![
                if rules.gang.grants_pass {
                    "手里有暗杠 / 补杠机会时，先算杠后手牌是否仍不劣化向听；不劣化就果断杠。".to_string()
                } else {
                    "做杠前先算杠后手牌是否仍不劣化向听；不劣化再杠。".to_string()
                },
                if rules.gang.grants_pass {
                    "对手打出你能杠的牌，优先评估点杠：拿到通行证 + 豆分，等于多一条点胡通路。".to_string()
                } else {
                    format!(
                        "杠分按点豆 {} / 闷豆 {} / 转弯豆 {} 倍结算，先算收益再决定。",
                        rules.gang.dian_dou, rules.gang.men_dou, rules.gang.zhuanwan_dou
                    )
                },
                if da_dui_zi >= gate {
                    format!(
                        "{} 本身就能点胡（门槛 ≥{} 番），是没豆时带牌型过渡的高性价比目标。",
                        rules.fan_display("da_dui_zi").unwrap_or_else(|| format!("大对子（{} 番）", da_dui_zi)),
                        gate
                    )
                } else {
                    format!(
                        "点胡门槛 ≥{} 番；可从 {} 里选最快成型的牌型凑够门槛。",
                        gate, big
                    )
                },
                format!(
                    "做牌优先级：早下叫保听 > {} ≥{} 番点胡 > 平胡单靠自摸；实测有豆下叫和牌率 51.2%（点胡率 39.2%），无豆仅 33.0%（点胡率 11.7%）。",
                    if rules.gang.grants_pass { "有豆 /" } else { "" },
                    gate
                ),
            ],
        });
    }
    if rules.has_chicken() {
        let cfg = &rules.chicken;
        let mut points = vec![format!(
            "留幺鸡 / 乌骨鸡 = 听牌后稳定鸡分（{} / {} 番每张），做将或搭子时优先保留。",
            cfg.yaoji_fan, cfg.wuguji_fan
        )];
        if cfg.chongfeng_yaoji > 0 || cfg.chongfeng_wuguji > 0 {
            points.push(format!(
                "本局首张幺鸡 / 乌骨鸡打出会触发冲锋鸡（+{} / +{} 番），但被碰杠会转责任鸡赔 {} / {} 番。",
                cfg.chongfeng_yaoji, cfg.chongfeng_wuguji, cfg.zeren_yaoji, cfg.zeren_wuguji
            ));
        }
        if cfg.reveal_after_win && cfg.next_tile_fan > 0 {
            points.push(format!(
                "胡牌后翻指示牌定翻牌鸡（每张 {} 番），金鸡按 {} / {} 番计——听牌时留鸡的收益更高。",
                cfg.next_tile_fan, cfg.gold_yaoji_fan, cfg.gold_wuguji_fan
            ));
        }
        points.push("无听牌把握时慎打首张鸡；已听牌或确定不和时再打，收益与风险更平衡。".to_string());
        if cfg.baoji {
            points.push("未听牌时亮出的鸡要赔给听牌者（包鸡），所以久听不下时先保听牌。".to_string());
        }
        out.push(StrategyLesson {
            id: "chicken_management",
            level: 3,
            level_name: "高手",
            title: "鸡牌管理：留鸡、打鸡与冲锋鸡风险",
            summary: "鸡分只有在听牌 / 和牌后生效；鸡牌既是收益，也可能是责任。",
            points,
        });
    }
    out.push(StrategyLesson {
        id: "win_or_pass",
        level: 3,
        level_name: "高手",
        title: "胡还是过：最终得分的期望对比",
        summary: if rules.has_chicken() {
            "能胡要不要立即胡？引擎枚举所有可能的翻牌鸡算出「现在胡」的期望净分，再与「过牌继续」的三路期望（自摸 / 流局保听 / 对手先和）做比较。"
        } else {
            "能胡要不要立即胡？引擎枚举所有可能的指示牌算出「现在胡」的期望净分，再与「过牌继续」的三路期望（自摸 / 流局保听 / 对手先和）做比较。"
        },
        points: vec![
            format!(
                "现在胡 = 确定净分：牌型分、豆分即时结算；{}引擎按牌墙剩余对每种可能指示牌加权求期望，不用猜。",
                if rules.has_chicken() { "鸡牌未翻，" } else { "" }
            ),
            "过牌继续要扣两笔损失：对手可能先和（副露越多概率越高，你连确定收益都拿不到）；多家听牌后流局查叫趋零。".to_string(),
            "竞技场实测（2 万+ 配对局）：放过点胡在快攻与专家环境中平均都是 -0.1~-0.6 分/局——除非你握着高番大口、且三家全门前、牌墙充足，否则直接胡就是最高分策略。".to_string(),
            "对局教练会展示完整算式：「现在胡 ≈ +X 分 vs 继续 ≈ +Y 分」，只有 Y 比 X 高出 5 分以上才建议过，其余情况一律拿分。".to_string(),
            "反向场景（点炮风险）：对手已报听时，危险度模型会把非现物直接判高风险；但实测把防守权重常态化扣在每一手上每局净亏约 0.5 分——只在威胁明确（已报听 / 多家副露成形）时，才值得退一步向听打现物 / 安全张。".to_string(),
            "一句话记法：胡牌是确定收益，过牌是在赌三路期望；赌局赢面不到 3:1，不赌。".to_string(),
        ],
    });
    out.push(StrategyLesson {
        id: "defense",
        level: 3,
        level_name: "高手",
        title: "读牌与防守：按威胁定价，别无条件保守",
        summary: "结算上点胡只赔一家（×1）、别人自摸三家各赔（×2）；放铳率经消融实测分辨不出实力。防守的价值在按威胁定价，而不是每张牌都拆牌。",
        points: vec![
            "现物明显更安全：对手牌河里出现过的同张最稳（实测现物／生张风险比约 0.28～0.55），但本玩法没有振听限制，赢家自己打过的牌照样能和——现物不是绝对安全。".to_string(),
            "对手碰杠后副露固定，手牌范围收窄；留意其花色倾向（清一色 / 大对子信号）。".to_string(),
            "中张生张危险度最高；离听牌还远且对手已报听 / 多家三副露时才优先打安全张——别把「残局」本身当收手信号。".to_string(),
            "对局演练的实时教练会把每张牌的放铳危险度算成 0–100 分：牌河长期回避某花色 + 副露集中在同一花色 = 该花色生张分数飙升；报听对手的所有生张按高分处理。".to_string(),
            "牌墙越薄，同样的生张越危险（危险度模型按巡目加权）；但实测把这份权重常态化扣在每一手上每局净亏约 0.5 分，教练只提示危险度，不鼓励无条件保守。".to_string(),
            "实战只需记三件事（对局页已替你列成清单）：① 谁已报听 / 接近听牌；② 每家几乎没打过的花色；③ 三家都打过的全场现物。牌墙张数、进张数、危险度分数都交给引擎实时计算，不必背。".to_string(),
            "每局结束后复盘三项：是否保持最小向听？是否选了最多进张？是否点了一炮本可避免的牌？".to_string(),
        ],
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decompose::decompose_all;
    use crate::fan::{score_win, ScoreLineKind};
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_and_content_non_empty() {
        let c = curriculum();
        assert!(c.terms.len() >= 20);
        assert!(c.patterns.len() >= 10);
        assert_eq!(c.wait_shapes.len(), 6);
        assert!(c.basics.len() >= 3);
        assert!(c.strategies.len() >= 4);

        let mut ids = HashSet::new();
        for t in &c.terms {
            assert!(ids.insert(("term", t.id)), "重复术语 id {}", t.id);
            assert!(!t.name.is_empty() && !t.definition.is_empty());
            assert!(
                t.example.iter().all(|x| (x.0 as usize) < crate::tile::KIND_COUNT),
                "术语 {} 的示例牌索引越界",
                t.id
            );
        }
        // 牌桌上的黑话必须进术语表，否则学员看不懂教练和读牌面板的用词
        let cats: HashSet<&str> = c.terms.iter().map(|t| t.category).collect();
        for cat in [
            "牌组基础",
            "向听与听牌",
            "对局与结算",
            "捉鸡特色",
            "牌桌行话",
            "防守黑话",
        ] {
            assert!(cats.contains(cat), "缺少术语分类 {cat}");
        }
        for name in ["暗手", "现物", "听口", "根（四归一）", "憨包豆"] {
            assert!(
                c.terms.iter().any(|t| t.name.contains(name)),
                "术语表缺少「{name}」"
            );
        }
        let mut pids = HashSet::new();
        for p in &c.patterns {
            assert!(pids.insert(p.fan_id), "重复牌型 {}", p.fan_id);
            assert!(p.difficulty >= 1 && p.difficulty <= 5);
        }
        // 牌型按实测出现率从高到低排列
        for w in c.patterns.windows(2) {
            assert!(
                w[0].occurrence_pct >= w[1].occurrence_pct,
                "牌型未按出现率降序: {} {} vs {} {}",
                w[0].fan_id,
                w[0].occurrence_pct,
                w[1].fan_id,
                w[1].occurrence_pct
            );
        }
        let mut wids = HashSet::new();
        for w in &c.wait_shapes {
            assert!(wids.insert(w.id), "重复听牌形态 {}", w.id);
        }
        let mut sids = HashSet::new();
        for s in c.basics.iter().chain(c.strategies.iter()) {
            assert!(sids.insert(s.id), "重复策略 {}", s.id);
            assert!(!s.points.is_empty());
        }
    }

    #[test]
    fn pattern_examples_are_valid_and_match_fan() {
        let rules = default_ruleset();
        let c = curriculum();
        for p in &c.patterns {
            let counts = TileCounts::of(&p.example);
            let hand = HandView::from_concealed(counts);
            assert!(
                !decompose_all(&hand).is_empty(),
                "牌型 {} 的示例不是和牌: {:?}",
                p.fan_id,
                p.example
            );
            let flags = match p.fan_id {
                "tian_hu" => WinFlags {
                    self_draw: true,
                    heavenly: true,
                    ..Default::default()
                },
                "di_hu" => WinFlags {
                    self_draw: true,
                    earthly: true,
                    ..Default::default()
                },
                _ => WinFlags::default(),
            };
            let sheet = score_win(&hand, p.example_win_tile, flags, rules)
                .unwrap_or_else(|| panic!("牌型 {} 无法算番", p.fan_id));
            let main_ids: Vec<&str> = sheet
                .lines
                .iter()
                .filter(|l| l.kind == ScoreLineKind::MainFan)
                .map(|l| l.id.as_str())
                .collect();
            assert!(
                main_ids.contains(&p.fan_id),
                "牌型 {} 示例未命中该番，实际 {:?}",
                p.fan_id,
                main_ids
            );
            assert_eq!(
                rules.fan_value(p.fan_id),
                p.value,
                "牌型 {} 番值应与规则一致",
                p.fan_id
            );
        }
    }

    #[test]
    fn wait_shape_examples_match_engine_counts() {
        let c = curriculum();
        let by_id = |id: &str| {
            c.wait_shapes
                .iter()
                .find(|w| w.id == id)
                .unwrap_or_else(|| panic!("缺少听牌形态 {id}"))
        };

        let ryanmen = by_id("ryanmen");
        assert_eq!(ryanmen.waits.len(), 2);
        assert_eq!(ryanmen.total_remaining, 8);

        let multi = by_id("multi_three");
        assert_eq!(multi.waits.len(), 3);
        assert_eq!(multi.total_remaining, 11);

        let kanchan = by_id("kanchan");
        assert_eq!(kanchan.waits.len(), 1);
        assert_eq!(kanchan.total_remaining, 4);

        let penchan = by_id("penchan");
        assert_eq!(penchan.waits.len(), 1);
        assert_eq!(penchan.total_remaining, 4);

        let shanpon = by_id("shanpon");
        assert_eq!(shanpon.waits.len(), 2);
        assert_eq!(shanpon.total_remaining, 4);

        let tanki = by_id("tanki");
        assert_eq!(tanki.waits.len(), 1);
        assert_eq!(tanki.total_remaining, 3);

        // 排序：和牌张数从多到少
        for w in c.wait_shapes.windows(2) {
            assert!(w[0].total_remaining >= w[1].total_remaining);
        }
    }

    #[test]
    fn tenpai_strategy_stats_are_internally_consistent() {
        let c = curriculum();
        let t = &c.tenpai_strategy;
        assert_eq!(t.sample_hands, 100_000);
        assert_eq!(t.sample_seats, 400_000);

        // 起手向听：样本数守恒，和牌率随向听变差单调下降
        let start_n: u64 = t.start_shanten.iter().map(|b| b.n).sum();
        assert_eq!(start_n, 400_000);
        for w in t.start_shanten.windows(2) {
            assert!(w[0].win_rate_pct >= w[1].win_rate_pct);
            assert!(w[0].avg_net >= w[1].avg_net);
            assert!(w[0].tenpai_rate_pct.unwrap_or(0.0) >= w[1].tenpai_rate_pct.unwrap_or(0.0));
        }

        // 听牌张数：专家口径下并非单调——4 张的普通嵌张/双碰（多为平胡口径）最差，
        // ≤3 张的高番口与 ≥9 张多面听都明显更好
        let worst_wait = t
            .wait_remaining
            .iter()
            .min_by(|a, b| a.win_rate_pct.total_cmp(&b.win_rate_pct))
            .unwrap();
        assert_eq!(worst_wait.label, "4 张（双碰 / 嵌边张）");
        assert!(t.wait_remaining[4].win_rate_pct > worst_wait.win_rate_pct);
        assert!(t.wait_remaining[0].win_rate_pct > worst_wait.win_rate_pct);
        for w in t.wait_kinds.windows(2) {
            assert!(w[0].win_rate_pct <= w[1].win_rate_pct);
        }
        // 下叫越晚，和牌率越低
        for w in t.tenpai_turn.windows(2) {
            assert!(w[0].win_rate_pct >= w[1].win_rate_pct);
        }
        // 有豆优于无豆
        let no_pass = &t.pass_stats[0];
        let with_pass = &t.pass_stats[1];
        assert!(with_pass.win_rate_pct > no_pass.win_rate_pct);
        assert!(with_pass.point_win_rate_pct > no_pass.point_win_rate_pct);

        // 三类座位样本守恒，听牌未和远优于未听牌
        let cat_n: u64 = t.category_net.iter().map(|c| c.n).sum();
        assert_eq!(cat_n, 400_000);
        assert!(t.category_net[1].avg_net > t.category_net[2].avg_net + 10.0);

        // 高番牌型平均净收益高于平胡
        let ping = t.fan_net.iter().find(|f| f.name == "平胡").unwrap();
        let dan = t.fan_net.iter().find(|f| f.name == "单钓").unwrap();
        assert!(dan.avg_net > ping.avg_net);
        assert_eq!(ping.count, 61701);

        // 三口径：账面上「剩 N 张」不等于墙里真有 N 张；天真必须明显高估，期望与真值贴近实测
        let wt = &t.wait_truth;
        assert_eq!(wt.sample_hands, 12_000);
        assert!(
            (wt.wall_factor - wt.avg_wall / wt.avg_face).abs() < 0.01,
            "系数 {} 应等于 墙内/账面 = {}",
            wt.wall_factor,
            wt.avg_wall / wt.avg_face
        );
        assert!(wt.naive_pct - wt.measured_pct > 20.0, "天真口径应高估 20pt 以上");
        assert!(
            (wt.expected_pct - wt.measured_pct).abs() < 1.5,
            "期望口径 {} 应贴近实测 {}",
            wt.expected_pct,
            wt.measured_pct
        );
        assert!(
            (wt.truth_pct - wt.measured_pct).abs() < 0.5,
            "真值口径 {} 应几乎等于实测 {}",
            wt.truth_pct,
            wt.measured_pct
        );
        assert!(wt.buckets.len() >= 10);
        let bucket_n: u64 = wt.buckets.iter().map(|b| b.n).sum();
        assert!(
            bucket_n <= wt.sample_hands as u64,
            "分档样本 {bucket_n} 不应超过总样本 {}",
            wt.sample_hands
        );
        for b in &wt.buckets {
            assert!(b.naive_pct > b.truth_pct, "{} 天真口径必须高于墙内真值", b.label);
            assert!(
                (b.measured_pct - b.truth_pct).abs() < 5.0,
                "{} 真值 {} 应贴近实测 {}",
                b.label,
                b.truth_pct,
                b.measured_pct
            );
        }

        // 结论非空，且必须把「账面 ×0.58」这条规律讲出来（不能只留数据）
        assert!(t.conclusions.len() >= 6);
        assert!(
            t.conclusions.iter().any(|c| c.contains("×0.58")),
            "听牌结论缺 0.58 系数"
        );
        let planning = &c.planning_lessons;
        assert!(planning.len() >= 3);
        assert!(planning.iter().all(|p| !p.points.is_empty()));
    }

    #[test]
    fn curriculum_is_variant_driven_and_ready_for_extensions() {
        let c = curriculum();
        assert_eq!(c.variant.kind, "zhuaji");
        assert_eq!(c.variant.status, "已支持");
        assert!(!c.variant.stance.is_empty());
        assert!(!c.variant.teaching_focus.is_empty());
        assert_eq!(c.variant.roadmap.len(), 2);
        assert!(c.variant.roadmap.iter().all(|r| r.status == "规划中"));
        let names: Vec<&str> = c.variant.roadmap.iter().map(|r| r.name.as_str()).collect();
        assert!(names.iter().any(|n| n.contains("四川")));
        assert!(names.iter().any(|n| n.contains("国标")));

        // 规划中玩法走同一套 Curriculum 管线：有自身策略课与路线图，但暂无统计
        let sichuan = variant::profile_by_key("sichuan_blood_battle").unwrap();
        let sc = curriculum_for(sichuan);
        assert_eq!(sc.variant.kind, "sichuan");
        assert_eq!(sc.variant.status, "规划中");
        assert!(!sc.planning_lessons.is_empty());
        assert!(sc.planning_lessons.iter().any(|l| l.title.contains("四川")));
        assert_eq!(sc.stats.sample_hands, 0);
        assert!(sc.variant.roadmap.iter().all(|r| r.kind != "sichuan"));
    }

    #[test]
    fn curriculum_follows_selected_ruleset() {
        let base = curriculum_for_ruleset("zhuaji_guiyang");
        let online = curriculum_for_ruleset("zhuaji_guiyang_online");
        assert_eq!(online.ruleset_id, "zhuaji_guiyang_online");
        assert_eq!(online.ruleset_name, "贵阳捉鸡（线上兼容）");
        assert_eq!(online.variant.name, "贵阳捉鸡（线上兼容）");
        // 番值来自预设：线上预设七对 7 番，教学卡片与总结必须跟着变
        let qd = online.patterns.iter().find(|p| p.fan_id == "qi_dui").unwrap();
        let qd_base = base.patterns.iter().find(|p| p.fan_id == "qi_dui").unwrap();
        assert_eq!(qd_base.value, 10);
        assert_eq!(qd.value, 7);
        assert!(qd.summary.contains("7 番"), "{}", qd.summary);
        assert!(online.variant.key_rules.iter().any(|r| r.contains("≥5 番")));
        // 实测统计采集自默认预设：换预设后必须写明出处，不能假装同一口径
        assert!(base.stats.method_note.starts_with("10 万局"));
        assert!(
            online.tenpai_strategy.method_note.contains("当前选择的预设"),
            "{}",
            online.tenpai_strategy.method_note
        );
        assert!(online
            .stats
            .method_note
            .contains("当前选择的预设"));

        // 规则开关驱动策略课程：关掉鸡牌 / 通行证后，对应课程与术语不再出现
        let mut custom = default_ruleset().clone();
        custom.id = "custom_test".to_string();
        custom.chicken = Default::default();
        custom.win_gate.pass_required_for_low_fan = false;
        custom.gang.grants_pass = false;
        let c = curriculum_for_rules(&custom);
        assert!(!c.strategies.iter().any(|s| s.id == "pass_strategy"));
        assert!(!c.strategies.iter().any(|s| s.id == "chicken_management"));
        assert!(c.strategies.iter().any(|s| s.id == "defense"));
        assert!(!c.terms.iter().any(|t| t.category == "捉鸡特色"));
        assert!(!c.terms.iter().any(|t| t.definition.contains("通行证")));
    }

    #[test]
    fn priority_rules_and_shape_case_are_consistent() {
        let c = curriculum();
        assert_eq!(c.priority_rules.len(), 8);
        for (i, r) in c.priority_rules.iter().enumerate() {
            assert_eq!(r.rank as usize, i + 1);
            assert!(!r.reason.is_empty() && !r.action.is_empty());
            assert!(
                r.play_meaning.contains("实战含义") && r.play_meaning.len() > 30,
                "#{} {} 缺实战含义",
                r.rank,
                r.name
            );
        }

        let case = &c.shape_case;
        assert_eq!(case.hand.len(), 14);
        assert_eq!(case.best_shanten, 0, "案例应能直接下叫");
        let best: Vec<Tile> = case.best_discards.clone();
        assert!(best.contains(&Tile(1)), "打 2m 是最优: {:?}", best);
        assert!(best.contains(&Tile(4)), "打 5m 是最优: {:?}", best);
        assert_eq!(case.best_discards.len(), 2, "最优应恰好是 2m / 5m");
        let best_ukeire = case
            .candidates
            .iter()
            .find(|x| x.is_best)
            .map(|x| x.ukeire_total)
            .unwrap();
        assert_eq!(best_ukeire, 8, "听 3p / 6p 共 8 张");
        // 拆中间张 3m / 4m、拆 45p 都应退成 1 向听
        for t in [Tile(2), Tile(3), Tile(12), Tile(13)] {
            let cand = case.candidates.iter().find(|x| x.tile == t).unwrap();
            assert!(
                !cand.is_best && cand.shanten_after == 1,
                "打 {} 应退成 1 向听",
                t.label()
            );
        }
    }
}
