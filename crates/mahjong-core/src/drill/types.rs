//! 题目与反馈的数据形状：八类题型各自的问题结构、候选与判分结果。

use crate::fan::ScoreSheet;
use crate::hand::MeldKind;
use crate::shanten::{self, StandardBreakdown};
use crate::state::Seat;
use crate::tile::Tile;

pub use crate::route::{RouteKind, RouteOption};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrillKind {
    /// 看向听数
    Shanten,
    /// 快速下叫：选择最优弃牌
    Discard,
    /// 做牌路线：选择目标牌型
    Route,
    /// 数进张：指定弃牌后有多少张有效牌
    Ukeire,
    /// 听口识别：听牌手牌的全部和牌张
    Waits,
    /// 算番与门槛：和牌番数与能否点胡
    Fan,
    /// 对手推测：三家谁最接近听牌
    Read,
    /// 防守与收手：按阶段与三家威胁选弃牌
    Defense,
}

#[derive(Clone, Debug)]
pub struct ShantenQuestion {
    /// 13 张手牌（已排序）
    pub tiles: Vec<Tile>,
    /// 0..=4（4 表示 4 向听及以上）
    pub answer_bucket: u8,
    /// 精确向听数
    pub answer_exact: i8,
    pub breakdown: StandardBreakdown,
}

#[derive(Clone, Debug)]
pub struct DiscardCandidate {
    pub tile: Tile,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    /// 打后保留五块的搭子质量分（面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1）
    pub quality: u16,
    /// 打后富余块里最好一块的分（0 = 没有富余块，即没有备用弹性）
    pub reserve: u16,
    /// 打后保留块之间的重叠等张种数（同一张牌被两副以上块等着）
    pub overlap: u8,
    pub is_best: bool,
}

#[derive(Clone, Debug)]
pub struct DiscardQuestion {
    /// 14 张手牌（已排序）
    pub tiles: Vec<Tile>,
    /// 最优弃牌后的向听（常规效率题为 0~1，多搭取舍题为 2~4）
    pub best_shanten: i8,
    /// 打前能拆出的块数（≥6 即搭子过剩）
    pub block_count: u8,
    /// 题型："常规效率" 只看向听与进张；"多搭取舍" 进张打平，要比搭子质量与重叠进张
    pub pattern: String,
    /// 全部可打牌候选（已按优到劣排序）
    pub candidates: Vec<DiscardCandidate>,
}

#[derive(Clone, Debug)]
pub struct RouteQuestion {
    /// 13 张手牌
    pub tiles: Vec<Tile>,
    pub best_shanten: i8,
    /// 目标牌型：不劣化最快向听里番值最高的路线
    pub target: RouteKind,
    /// 打法建议：只有实测溢价为正才建议为大牌改做，否则按最快向听打
    pub action: RouteKind,
    pub options: Vec<RouteOption>,
}

#[derive(Clone, Debug)]
pub struct RouteFeedback {
    pub correct: bool,
    pub chosen: RouteKind,
    pub target: RouteKind,
    pub action: RouteKind,
    pub best_shanten: i8,
    pub message: String,
    pub options: Vec<RouteOption>,
}

#[derive(Clone, Debug)]
pub struct UkeireQuestion {
    /// 14 张手牌（已排序）
    pub tiles: Vec<Tile>,
    /// 指定要打出的牌
    pub discard: Tile,
    pub shanten_after: i8,
    /// 正确答案：打完后有效牌剩余总枚数
    pub answer_total: u16,
    /// 有效牌明细（牌, 剩余枚数）
    pub effective: Vec<(Tile, u16)>,
    /// 4 个数字选项（含正确答案，升序）
    pub options: Vec<u16>,
    /// 同样最优（同向听且进张最多）的其他弃牌
    pub best_discards: Vec<Tile>,
    /// 题型标签（好形 / 普通 / 愚形 / 复合形取舍）
    pub pattern: String,
}

#[derive(Clone, Debug)]
pub struct UkeireFeedback {
    pub correct: bool,
    pub chosen: u16,
    pub answer_total: u16,
    pub effective: Vec<(Tile, u16)>,
    pub best_discards: Vec<Tile>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct WaitsQuestion {
    /// 13 张听牌手牌（已排序）
    pub tiles: Vec<Tile>,
    /// 全部和牌张及理论剩余枚数
    pub waits: Vec<(Tile, u16)>,
    /// 题型标签（两面听 / 双碰听 / 嵌张听 / 边张听 / 单钓听 / 七对单钓 / 三面听 / 四面听）
    pub pattern: String,
}

#[derive(Clone, Debug)]
pub struct WaitsFeedback {
    pub correct: bool,
    pub chosen: Vec<Tile>,
    pub waits: Vec<(Tile, u16)>,
    /// 漏选的正确和牌张
    pub missed: Vec<Tile>,
    /// 多选的非和牌张
    pub extra: Vec<Tile>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct FanQuestion {
    /// 出题时使用的规则预设 id（算番题按所选规则的番值 / 门槛判分，复习同 seed 也不会串）
    pub ruleset_id: String,
    /// 14 张和牌手牌（已排序）
    pub tiles: Vec<Tile>,
    pub win_tile: Tile,
    pub self_draw: bool,
    pub has_pass: bool,
    /// 正确答案：按题面口径的总番数
    pub answer_fan: u32,
    /// 4 个番数选项（含正确答案，升序）
    pub options: Vec<u32>,
    pub sheet: ScoreSheet,
    /// 题型标签（本手的主番名，如 平胡 / 清龙背）
    pub pattern: String,
}

#[derive(Clone, Debug)]
pub struct FanFeedback {
    pub correct: bool,
    pub chosen: u32,
    pub answer_fan: u32,
    pub sheet: ScoreSheet,
    pub can_win_by_discard: bool,
    pub can_win_by_self_draw: bool,
    pub gate_reason: Option<String>,
    pub message: String,
}

/// 读牌题：对手公开信息（牌河、副露、是否报听/有豆）。
#[derive(Clone, Debug)]
pub struct ReadOpponentInfo {
    pub seat: Seat,
    /// 相对本家的称呼：下家 / 对家 / 上家
    pub name: String,
    pub melds: Vec<(MeldKind, Tile)>,
    pub discards: Vec<Tile>,
    pub declared_ting: bool,
    pub has_pass: bool,
    /// 暗手张数（不展示手牌）
    pub hand_count: u8,
}

/// 作答后揭示的单家真实情况。
#[derive(Clone, Debug)]
pub struct ReadReveal {
    pub name: String,
    pub seat: Seat,
    pub hand: Vec<Tile>,
    pub melds: Vec<(MeldKind, Tile)>,
    /// 真实向听（标准型 / 七对取低）
    pub shanten: i8,
    pub declared_ting: bool,
    /// 公开信息启发式给出的听牌可能性 0..=100
    pub tenpai_score: u8,
    pub tenpai_label: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ReadQuestion {
    /// 本家 14 张手牌
    pub tiles: Vec<Tile>,
    /// 三家对手公开信息，按 下家 / 对家 / 上家 排列
    pub opponents: Vec<ReadOpponentInfo>,
    pub wall_remaining: u8,
    pub discards_total: u32,
    /// 正确答案：opponents 下标
    pub answer_index: usize,
    /// 隐藏信息：作答后揭示
    pub reveals: Vec<ReadReveal>,
    /// 题型标签（副露领先 / 牌河缺色 / 牌河线索，可带“已听牌”）
    pub pattern: String,
}

#[derive(Clone, Debug)]
pub struct ReadFeedback {
    pub correct: bool,
    pub chosen_index: usize,
    pub answer_index: usize,
    pub reveals: Vec<ReadReveal>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub enum Drill {
    Shanten(ShantenQuestion),
    Discard(DiscardQuestion),
    Route(RouteQuestion),
    Ukeire(UkeireQuestion),
    Waits(WaitsQuestion),
    Fan(FanQuestion),
    Read(ReadQuestion),
    Defense(DefenseQuestion),
}

/// 防守题的公开对手信息（题面只给可见信息）。
#[derive(Clone, Debug)]
pub struct DefenseOpponent {
    pub seat: Seat,
    /// 下家 / 对家 / 上家
    pub name: String,
    pub melds: Vec<(MeldKind, Tile)>,
    pub discards: Vec<Tile>,
    pub declared_ting: bool,
    pub has_pass: bool,
    pub hand_count: u8,
    /// 听牌可能性 0..=100（公开信息启发式）
    pub tenpai_score: u8,
    pub tenpai_label: String,
    /// 座位防守权重：下家 1.15 / 对家 1.0 / 上家 0.9
    pub pressure: f32,
}

/// 防守题的单个弃牌候选。
#[derive(Clone, Debug)]
pub struct DefenseCandidate {
    pub tile: Tile,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    /// 全桌危险度 0..=100
    pub danger: u8,
    /// 约束采样放铳率 0..=100
    pub deal_in_pct: u8,
    /// 分家放铳率：[下家, 对家, 上家]
    pub per_seat: [u8; 3],
    /// 是否为该家牌河里的现物
    pub genbutsu: [bool; 3],
    pub is_best: bool,
}

#[derive(Clone, Debug)]
pub struct DefenseQuestion {
    /// 本家 14 张暗手（已排序，无副露）
    pub tiles: Vec<Tile>,
    pub opponents: Vec<DefenseOpponent>,
    pub wall_remaining: u8,
    /// 开局 / 中盘 / 末盘
    pub stage_label: String,
    /// 该阶段的注意力重点
    pub stage_focus: String,
    /// 子题型："选最安全的一张" | "该不该收手" | "最容易点炮的一张"
    pub pattern: String,
    pub candidates: Vec<DefenseCandidate>,
    pub answer_tile: Tile,
    /// 答案牌的危险度依据（读牌理由）
    pub answer_reasons: Vec<String>,
    /// 作答后揭示的三家真实暗手与向听
    pub reveals: Vec<(String, Vec<Tile>, i8)>,
}

#[derive(Clone, Debug)]
pub struct DefenseFeedback {
    pub correct: bool,
    pub message: String,
    pub chosen: Option<DefenseCandidate>,
    pub answer_tile: Tile,
    pub answer_reasons: Vec<String>,
    pub candidates: Vec<DefenseCandidate>,
    pub reveals: Vec<(String, Vec<Tile>, i8)>,
    pub pattern: String,
    pub stage_label: String,
}

#[derive(Clone, Debug)]
pub struct ShantenFeedback {
    pub correct: bool,
    pub answer_bucket: u8,
    pub answer_exact: i8,
    pub breakdown: StandardBreakdown,
    /// 具体拆解：哪些是面子 / 搭子 / 将牌 / 未用牌
    pub decomposition: shanten::StandardDecomposition,
    /// 复合形取舍提示（如 245 为什么按 45 两面 + 未用 2，而不是 24 嵌张 + 未用 5）
    pub shape_notes: Vec<String>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct DiscardFeedback {
    /// "best" | "same_shanten" | "regress"
    pub quality: &'static str,
    pub correct: bool,
    pub message: String,
    pub chosen: DiscardCandidate,
    pub best_discards: Vec<Tile>,
    pub best_shanten: i8,
    pub candidates: Vec<DiscardCandidate>,
    /// 当前 14 张里的复合形与保留建议（拆哪张会损失形状）
    pub shape_notes: Vec<String>,
    /// 题型；"多搭取舍" 时给出打后的分块清单（面子 / 搭子 / 将 / 浮牌 / 多余块）
    pub pattern: String,
    pub block_plan: Vec<String>,
}
