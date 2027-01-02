//! 新手专项练习出题与判分。
//!
//! 八类题型各自成模块，本文件只保留对外的统一入口：题型枚举、按强度分发的
//! `generate` / `generate_at`、档位说明 `profile_of`，以及全部公开类型的再导出。
//!
//! - 向听判断：13 张随机手牌，选择向听数，反馈给出 (面子, 搭子, 将) 公式拆解；
//! - 快速下叫：14 张手牌，选择要打出的牌，反馈是否保持最快向听 + 最大进张，并列出全部候选。
//!
//! 题型内部只依赖 [`common`] 里的共用出题工具，彼此不互相调用，改一类题型不必碰其他题型。

mod common;
mod defense;
mod discard;
mod fan;
mod read;
mod route;
mod shanten;
mod types;
mod ukeire;
mod waits;

/// 做牌目标路线与量化口径统一由 `route` 模块提供（单一实现）。
pub use crate::route::{RouteKind, RouteOption};
pub use common::compound_shape_notes;
pub use defense::{generate_defense, generate_defense_at, generate_defense_at_with, grade_defense};
pub use discard::{generate_discard, generate_discard_at, grade_discard};
pub use fan::{generate_fan, generate_fan_at, generate_fan_at_with, grade_fan};
pub use read::{generate_read, generate_read_at, generate_read_at_with, grade_read};
pub use route::{generate_route, generate_route_at, generate_route_at_with, grade_route};
pub use shanten::{describe_decomposition, generate_shanten, generate_shanten_at, grade_shanten};
pub use types::{
    DefenseCandidate, DefenseFeedback, DefenseOpponent, DefenseQuestion, DiscardCandidate,
    DiscardFeedback, DiscardQuestion, Drill, DrillKind, FanFeedback, FanQuestion, ReadFeedback,
    ReadOpponentInfo, ReadQuestion, ReadReveal, RouteFeedback, RouteQuestion, ShantenFeedback,
    ShantenQuestion, UkeireFeedback, UkeireQuestion, WaitsFeedback, WaitsQuestion,
};
pub use ukeire::{generate_ukeire, generate_ukeire_at, grade_ukeire};
pub use waits::{generate_waits, generate_waits_at, generate_waits_at_with, grade_waits};

use crate::rules::{default_ruleset, RuleConfig};

/// 按题型与 seed 生成一道题（同 seed 必然同一题），默认强度 4 档（不筛题型）。
pub fn generate(kind: DrillKind, seed: u64) -> Drill {
    generate_at(kind, seed, 4)
}

/// 出题强度 1..=7，与段位层级对齐（1～2 见习 / 青铜，3～4 白银 / 黄金，5～6 铂金 / 钻石，7 巅峰）。
/// 强度只改变「允许出现哪种牌形 / 哪种子题型」，不改变判分口径，因此同 seed 同强度必然同一题。
///
/// 各档的实际含义（`easy` ≤2 / 中间 3–4 / `hard` ≥5 / `deep` =7）：
/// - 1–2：最整齐的形（向听低、两面多、副露明显），子题型只留基础款
/// - 3–4：现状（全部形状按 seed 轮换）
/// - 5–6：优先出真正拉开水平的形状（多搭取舍、复合形、门清线索、收手判断）
/// - 7：只出最硬的一种子题型，搜索不放宽
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strength(pub u8);

impl Strength {
    pub fn clamp(self) -> u8 {
        self.0.clamp(1, 7)
    }
    /// 低强度：只要最基础的牌形
    pub fn easy(self) -> bool {
        self.clamp() <= 2
    }
    /// 高强度：优先出进阶形状
    pub fn hard(self) -> bool {
        self.clamp() >= 5
    }
    /// 最高强度：只出最硬的那一种子题型，搜索失败也不掺低档形状
    pub fn deep(self) -> bool {
        self.clamp() >= 7
    }
}

/// 按强度出题（兼容旧调用：使用默认规则预设）。
pub fn generate_at(kind: DrillKind, seed: u64, level: u8) -> Drill {
    generate_at_with(kind, seed, level, default_ruleset())
}

/// 按强度 + 指定规则预设出题：算番 / 听口 / 路线 / 读牌 / 防守都会按所选规则的
/// 番值、门槛与模拟对局生成，同 seed 同强度同规则必然同一题。
pub fn generate_at_with(kind: DrillKind, seed: u64, level: u8, rules: &RuleConfig) -> Drill {
    let s = Strength(level);
    match kind {
        DrillKind::Shanten => Drill::Shanten(generate_shanten_at(seed, s)),
        DrillKind::Discard => Drill::Discard(generate_discard_at(seed, s)),
        DrillKind::Route => Drill::Route(generate_route_at_with(seed, s, rules)),
        DrillKind::Ukeire => Drill::Ukeire(generate_ukeire_at(seed, s)),
        DrillKind::Waits => Drill::Waits(generate_waits_at_with(seed, s, rules)),
        DrillKind::Fan => Drill::Fan(generate_fan_at_with(seed, s, rules)),
        DrillKind::Read => Drill::Read(generate_read_at_with(seed, s, rules)),
        DrillKind::Defense => Drill::Defense(generate_defense_at_with(seed, s, rules)),
    }
}

/// 一档出题强度的「题目侧重」说明。文案与 `generate_*_at` 的筛选条件同源，
/// 改了筛选条件必须同时改这里，否则页面会承诺一套引擎没做的事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrengthProfile {
    pub level: u8,
    /// 这一档叫什么（页面标题用）
    pub label: &'static str,
    /// 这一档多出什么题
    pub focus: &'static str,
    /// 这一档先不碰什么
    pub skip: &'static str,
}

/// 强度档位的口径说明（1 最易，7 最难）。逐条对应 `generate_*_at` 里的实际筛选条件。
/// 段位基线见 `examples/calibration.rs`：同级专家四家和牌率 23.7～24.6%、放铳 1.15%／手、
/// 荒庄 3.26%、场均净分 ≈ 0（12000 局），1 个水准档 ≈ 2.6 分／局（t=33.02）——
/// 所以档位只按「能处理多复杂的牌形」划分，不代表实战胜率（胜率门槛另有对局判据，见前端 `useRank`）。
pub fn profile_of(level: u8) -> StrengthProfile {
    let level = Strength(level).clamp();
    let (label, focus, skip) = match level {
        1 => (
            "第 1 档 · 打地基",
            "只出整齐的牌形：向听题要求标准型明显更优且 ≤3 向听，切牌只出常规效率，进张只出两面好形，听口只练两面／双碰／嵌张／边张／单钓，算番只出平胡／大对子／七对／清一色，读牌只出副露领先，防守只练认现物",
            "多搭取舍、七对并列形、复合形进张、多面听、冷门番型、必须读牌河的局、收手判断",
        ),
        2 => (
            "第 2 档 · 看得懂结构",
            "与第 1 档同一筛选（1～2 档不分级）：把圈面子／半成品／将、数副露这些动作练成默认反应",
            "同第 1 档",
        ),
        3 => (
            "第 3 档 · 全形状轮换",
            "取消形状筛选：八类题型的各种牌形与子题型按 seed 轮换，练的是「每种形都见过」",
            "无（这一档起不再排除任何形状）",
        ),
        4 => (
            "第 4 档 · 常规（默认）",
            "与第 3 档同一口径（实测同 seed 分布一致），也是不传段位时的默认档",
            "无",
        ),
        5 => (
            "第 5 档 · 进阶形状",
            "优先出拉开水平的形状：切牌题先搜多搭取舍，进张题优先出复合形取舍与嵌边张，听口偏边张／单钓／七对单钓／三面／四面，算番偏四个冷门番型，读牌只出必须靠牌河推的局，防守不再出「选最安全的一张」",
            "仍会出现基础题（搜索放宽后的兜底），但优先级下调；路线题在这一档不筛选",
        ),
        6 => (
            "第 6 档 · 局面更紧",
            "同第 5 档，另外防守题的放宽轮把「最危险一家听牌分」下限从 20 提到 35——局面必须真的有人逼近听牌才出题",
            "同第 5 档",
        ),
        _ => (
            "第 7 档 · 全是硬判断",
            "只出最硬的一种：切牌必须六搭以上取舍，进张必须复合形取舍，听口只在七对单钓／三面／四面里出，算番只出龙七对／单钓／清七对／清龙背，读牌要求答案与次优只差 1 向听，路线题优先只出「该瞄准却不该锁死」的取舍，防守只练「该不该收手」",
            "无（第 7 档各题型不跨档放宽；路线题例外——搜不到 1.2 万张牌就退回常规口径，宁可题型普通也不要空题面）",
        ),
    };
    StrengthProfile {
        level,
        label,
        focus,
        skip,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::RouteKind;
    use crate::tile::TileCounts;

    #[test]
    fn strength_levels_restrict_shapes() {
        // 低强度：向听题必须牌型整齐（≤3 向听）且标准型不劣于七对
        for seed in 0..30u64 {
            let q = generate_shanten_at(seed, Strength(1));
            assert!(
                q.answer_exact <= 3,
                "seed={seed} 低强度应出整齐形，实际 {q:?}"
            );
            let counts = TileCounts::of(&q.tiles);
            let seven = crate::shanten::shanten_seven_pairs(&counts, 0).unwrap_or(8);
            assert!(
                q.answer_exact <= seven,
                "seed={seed} 低强度不该出现七对歧义"
            );
        }
        // 低强度切牌题以常规效率为主，高强度以多搭取舍为主
        let mut easy_multi = 0;
        let mut hard_multi = 0;
        for seed in 0..12u64 {
            if generate_discard_at(seed, Strength(1)).pattern == "多搭取舍" {
                easy_multi += 1;
            }
            if generate_discard_at(seed, Strength(7)).pattern == "多搭取舍" {
                hard_multi += 1;
            }
        }
        assert!(
            easy_multi * 2 <= hard_multi,
            "高强度应更多多搭题：低 {easy_multi} / 高 {hard_multi}"
        );
        // 低强度听口只出基础五型，高强度只出进阶形状（兜底题除外）
        let basic = ["两面听", "双碰听", "嵌张听", "边张听", "单钓听"];
        for seed in 0..24u64 {
            let q = generate_waits_at(seed, Strength(1));
            assert!(
                basic.contains(&q.pattern.as_str()),
                "seed={seed} 低强度听口越界：{}",
                q.pattern
            );
            let h = generate_waits_at(seed, Strength(7));
            assert!(
                !["两面听", "双碰听", "嵌张听"].contains(&h.pattern.as_str()),
                "seed={seed} 高强度应优先多面 / 冷门听口：{}",
                h.pattern
            );
        }
        // 低强度算番题只出四个常见主番
        for seed in 0..16u64 {
            let q = generate_fan_at(seed, Strength(1));
            assert!(
                ["平胡", "大对子", "七对", "清一色"].contains(&q.pattern.as_str()),
                "seed={seed} 低强度番型超纲：{}",
                q.pattern
            );
        }
        // 低强度进张题不出复合形 / 愚形
        for seed in 0..12u64 {
            let q = generate_ukeire_at(seed, Strength(1));
            assert!(
                q.pattern == "好形一向听（两面进张）" || q.pattern == "普通一向听",
                "seed={seed} 低强度进张题超纲：{}",
                q.pattern
            );
        }
        // 同 seed 同强度必须可复现
        let a = generate_waits_at(9, Strength(7));
        let b = generate_waits_at(9, Strength(7));
        assert_eq!(a.tiles, b.tiles);
        assert_eq!(a.pattern, b.pattern);
    }

    #[test]
    fn strength_levels_restrict_read_and_route() {
        // 低强度读牌只出「副露领先」（一眼可判断），高强度必须读牌河。
        // 读牌单题要跑一整局自对弈 + 蒙特卡洛采样，样本压到 6 个 seed。
        for seed in 0..6u64 {
            let q = generate_read_at(seed * 5 + 2, Strength(1));
            assert!(
                q.pattern.starts_with("副露领先"),
                "seed={seed} 低强度应出副露领先局：{}",
                q.pattern
            );
            let h = generate_read_at(seed * 5 + 2, Strength(5));
            assert!(
                !h.pattern.starts_with("副露领先"),
                "seed={seed} 高强度应出必须读牌河的局：{}",
                h.pattern
            );
        }
        // 高强度读牌答案仍须唯一（tight 只是收窄差距，不放宽判分）
        for seed in 0..3u64 {
            let q = generate_read_at(seed * 11 + 3, Strength(7));
            let best = q.reveals[q.answer_index].shanten;
            for (i, r) in q.reveals.iter().enumerate() {
                if i != q.answer_index {
                    assert!(
                        r.shanten > best,
                        "seed={seed} 答案应唯一最小：{:?}",
                        q.reveals
                    );
                }
            }
        }
        // 低强度路线题只出平胡 / 七对，且牌已经不远
        for seed in 0..10u64 {
            let q = generate_route_at(seed * 3 + 1, Strength(1));
            assert!(
                q.target == RouteKind::PingHu || q.target == RouteKind::QiDui,
                "seed={seed} 低强度路线超纲：{}",
                q.target.label()
            );
            assert!(
                q.best_shanten <= 1,
                "seed={seed} 低强度路线题向听过深：{}",
                q.best_shanten
            );
        }
        // 每一档都必须能出得了题（题面非空、四条路线齐）
        for level in 1..=7u8 {
            let q = generate_route_at(level as u64 + 40, Strength(level));
            assert_eq!(q.options.len(), 4, "强度 {level} 路线题缺选项");
        }
    }

    #[test]
    fn strength_profiles_are_distinct_and_match_gates() {
        // 档位说明是给前端直接显示的，必须逐档不同（1~2、3~4 允许同口径但文字要写明）
        for level in 1..=7u8 {
            let p = profile_of(level);
            assert_eq!(p.level, level, "强度 {level} 应回显自身档位");
            assert!(!p.label.is_empty() && !p.focus.is_empty() && !p.skip.is_empty());
        }
        assert_eq!(profile_of(0).level, 1, "越界强度应夹到 1");
        assert_eq!(profile_of(9).level, 7, "越界强度应夹到 7");
        assert_ne!(profile_of(1).focus, profile_of(5).focus);
        assert_ne!(profile_of(5).focus, profile_of(7).focus);
        // 文字承诺的筛选必须在代码里真的存在：低档不得出现高强度侧重点
        assert!(profile_of(1).skip.contains("多搭取舍"));
        assert!(profile_of(7).focus.contains("六搭"));
    }
}
