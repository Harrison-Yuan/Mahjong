//! 牌局时钟与座位压力的统一口径。
//!
//! 之前 `read.rs` 与 `bot.rs` 各自算了一遍巡目进度，阈值散落在 0.75 / 55 / 75 与
//! 弃牌数 8-14-20-26 两套互不相通的口径里，教练文案与 Bot 决策说的「中盘 / 后盘」
//! 并不对应同一个局面。本模块只保留一个时钟（牌墙剩余张数）与一张座位权重表，
//! 其余模块一律从这里取值，保证「引擎怎么想」和「教给用户什么」是同一件事。

use crate::state::TableState;
use crate::state::Seat;

/// 起手牌墙张数（108 张 − 本家 14 − 三家各 13）。
pub const WALL_AT_DEAL: usize = 55;
/// 进入中盘的牌墙线（约打完 6 巡）。
pub const MID_WALL: usize = 37;
/// 进入末盘的牌墙线（约剩 5 巡，教学口径「牌墙 < 20 张」）。
pub const LATE_WALL: usize = 19;
/// 中盘起点：`MID_WALL - 1` 张牌墙对应的进度（保证与 [`Stage::of_wall`] 同一分界）
pub const PROGRESS_MID: u8 = progress_of(MID_WALL - 1);
/// 末盘起点：`LATE_WALL - 1` 张牌墙对应的进度
pub const PROGRESS_LATE: u8 = progress_of(LATE_WALL - 1);

/// 牌局阶段：早 / 中 / 末盘。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 开局：以自建牌效率为主，几乎没有防守成本
    Early,
    /// 中盘：开始兼顾对手，副露与缺色成为主要线索
    Mid,
    /// 末盘：牌墙将尽，保住下叫优先；只在威胁明确时避铳
    /// （实测一味保守是净亏的，见 [`defense_lambda`]）
    Late,
}

impl Stage {
    /// 由牌墙剩余张数判定阶段（牌墙是唯一确定的物理时钟：每次摸牌少一张）。
    pub fn of_wall(wall_remaining: usize) -> Stage {
        if wall_remaining >= MID_WALL {
            Stage::Early
        } else if wall_remaining >= LATE_WALL {
            Stage::Mid
        } else {
            Stage::Late
        }
    }

    /// 由巡目进度 0..=100 反推阶段（与 [`Stage::of_wall`] 同一批分界线）。
    pub fn of_progress(progress: u8) -> Stage {
        if progress >= PROGRESS_LATE {
            Stage::Late
        } else if progress >= PROGRESS_MID {
            Stage::Mid
        } else {
            Stage::Early
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Stage::Early => "开局",
            Stage::Mid => "中盘",
            Stage::Late => "末盘",
        }
    }

    /// 一句话教学说明：这个阶段该把注意力放在哪里。
    pub const fn focus(self) -> &'static str {
        match self {
            Stage::Early => "只管自己最快下叫：别人还没副露，危险度基本是噪声，孤张和边张先打干净。",
            Stage::Mid => "效率优先、按威胁定价：开始按副露数和缺色读人，但不为小概率放铳牺牲进张。",
            Stage::Late => "保住自己的下叫优先：实测一味保守每局净亏；只有对手明确报听或快成形时才退让打现物。",
        }
    }

    /// 按当前规则预设补充的阶段说明（同一阶段在不同规则下重点不同）。
    pub fn focus_for(self, rules: &crate::rules::RuleConfig) -> String {
        let mut text = self.focus().to_string();
        if self == Stage::Late && rules.has_chicken() {
            text.push_str(" 未听牌时亮出的鸡要赔给听牌者，保听牌优先于贪鸡分。");
        }
        if self == Stage::Mid && rules.requires_pass_for_ron() && rules.gang.grants_pass {
            text.push_str(" 已有副露 / 能杠时留意通行证，它能让任意番型点胡。");
        }
        text
    }

    /// 牌墙剩余多少张以内算这个阶段的起点。
    pub const fn wall_note(self) -> &'static str {
        match self {
            Stage::Early => "牌墙 ≥ 37 张",
            Stage::Mid => "牌墙 19～36 张",
            Stage::Late => "牌墙 ≤ 18 张",
        }
    }
}

/// 全桌时钟：阶段 + 连续进度（供 UI 画进度条，保持与旧 `stage` 字段同口径）。
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub stage: Stage,
    /// 巡目进度 0..=100（越大越接近终盘）
    pub progress: u8,
    pub wall_remaining: usize,
}

impl Clock {
    pub fn of(state: &TableState) -> Clock {
        Clock {
            stage: Stage::of_wall(state.wall_remaining()),
            progress: progress_of(state.wall_remaining()),
            wall_remaining: state.wall_remaining(),
        }
    }
}

/// 巡目进度 0..=100：按起手 55 张牌墙折算（四舍五入，保证单调）。
pub const fn progress_of(wall_remaining: usize) -> u8 {
    let done = WALL_AT_DEAL.saturating_sub(wall_remaining);
    ((done * 100 + WALL_AT_DEAL / 2) / WALL_AT_DEAL) as u8
}

/// 相对本家的座位称谓（1 = 下家、2 = 对家、3 = 上家）。
pub fn seat_name_from(viewer: Seat, other: Seat) -> &'static str {
    match other.distance_from(viewer) {
        1 => "下家",
        2 => "对家",
        3 => "上家",
        _ => "本家",
    }
}

/// 座位防守权重：同样一张危险牌，点炮给下家的代价最大。
///
/// 依据（捉鸡只有碰 / 杠、没有吃，所以差别来自摸牌顺序与牌权）：
/// - 下家 1.15：你打完轮到他，若他已听牌，你既没有回手、别人也没有抢胡的机会；
///   末盘关键张按「你 → 下家 → 对家 → 上家」消耗，他总比你先摸到下一张。
/// - 对家 1.00：居中。
/// - 上家 0.90：他要等一整圈才摸牌，威胁最慢；而且上家是你碰牌的来源，
///   为他牺牲自己的进张最不划算。
pub fn seat_pressure(viewer: Seat, other: Seat) -> f32 {
    seat_pressure_scaled(viewer, other, 1.0)
}

/// 可调强度的座位压力：`scale = 0` 三家同权重，`scale = 2` 把差异放大一倍（标定用）。
pub fn seat_pressure_scaled(viewer: Seat, other: Seat, scale: f32) -> f32 {
    let base = match other.distance_from(viewer) {
        1 => 1.15,
        2 => 1.0,
        3 => 0.9,
        _ => return 0.0,
    };
    1.0 + (base - 1.0) * scale
}

/// 防守折价系数：有人报听最重；否则随巡目加深（开局几乎不防，末盘接近四分之一）。
///
/// 仅当 Bot 显式设 `defense_scale > 0` 的消融口径才会用到；默认 `ExpertBot::default()`
/// 已把 `defense_scale` 设为 0（实测防守权重单调越低越强：1.0 为基准时 0 → 每对 +0.99 分，
/// t=6.24；见 `examples/bot_arena.rs` 与 `ExpertBot` 文档）。
/// 数值保留原样，供消融脚本复现旧口径。
pub fn defense_lambda(progress: u8, any_ting: bool) -> f32 {
    if any_ting {
        0.22
    } else {
        0.06 + 0.10 * progress as f32 / 100.0
    }
}

/// 该阶段是否允许「弃胡收手」（向听落后时退一步打现物）。
/// 与 [`defense_lambda`] 同口径：只在 `defense_scale > 0` 的消融档生效。
pub fn fold_allowed(stage: Stage, min_shanten: i8, max_opp_melds: u8, any_ting: bool) -> bool {
    min_shanten >= 2 && (any_ting || (stage == Stage::Late && max_opp_melds >= 3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_boundaries_match_wall_lines() {
        assert_eq!(Stage::of_wall(55), Stage::Early);
        assert_eq!(Stage::of_wall(MID_WALL), Stage::Early);
        assert_eq!(Stage::of_wall(MID_WALL - 1), Stage::Mid);
        assert_eq!(Stage::of_wall(LATE_WALL), Stage::Mid);
        assert_eq!(Stage::of_wall(LATE_WALL - 1), Stage::Late);
        assert_eq!(Stage::of_wall(0), Stage::Late);
        assert_eq!(Stage::Late.label(), "末盘");
        assert!(Stage::Early.focus().contains("自己"));
    }

    #[test]
    fn progress_is_monotonic_and_bounded() {
        assert_eq!(progress_of(WALL_AT_DEAL), 0);
        assert_eq!(progress_of(0), 100);
        let mut last = 0u8;
        for wall in (0..=WALL_AT_DEAL).rev() {
            let p = progress_of(wall);
            assert!(p >= last, "wall={wall} 进度应随牌墙减少而增大");
            last = p;
        }
    }

    #[test]
    fn seat_pressure_orders_next_above_previous() {
        let me = Seat(0);
        assert_eq!(seat_name_from(me, Seat(1)), "下家");
        assert_eq!(seat_name_from(me, Seat(2)), "对家");
        assert_eq!(seat_name_from(me, Seat(3)), "上家");
        assert!(seat_pressure(me, Seat(1)) > seat_pressure(me, Seat(2)));
        assert!(seat_pressure(me, Seat(2)) > seat_pressure(me, Seat(3)));
        // 与观察座位无关：换座位后相对权重一致
        let other = Seat(2);
        assert_eq!(
            seat_pressure(other, Seat::next(other)),
            seat_pressure(me, Seat(1))
        );
        assert_eq!(seat_pressure(me, me), 0.0);
    }

    #[test]
    fn progress_lines_agree_with_wall_lines() {
        // 两套入口必须落在同一阶段，否则「教练说的中盘」和「Bot 做的中盘」会分叉
        for wall in 0..=WALL_AT_DEAL {
            let by_wall = Stage::of_wall(wall);
            let by_progress = Stage::of_progress(progress_of(wall));
            assert_eq!(by_wall, by_progress, "wall={wall} progress={}", progress_of(wall));
        }
    }

    #[test]
    fn defense_weight_rises_with_wall_and_declared_ting() {
        assert!(defense_lambda(progress_of(20), false) > defense_lambda(progress_of(50), false));
        assert!(defense_lambda(0, true) > defense_lambda(100, false));
    }

    #[test]
    fn fold_only_when_behind() {
        assert!(!fold_allowed(Stage::Early, 3, 4, false));
        assert!(fold_allowed(Stage::Early, 3, 0, true));
        assert!(fold_allowed(Stage::Late, 2, 3, false));
        assert!(!fold_allowed(Stage::Late, 1, 4, false));
        assert!(!fold_allowed(Stage::Late, 0, 4, true));
    }
}
