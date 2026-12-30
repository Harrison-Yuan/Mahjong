//! 一层前瞻（1-ply lookahead）：对「打出一张后的手牌」模拟下一摸，
//! 对每种可能的摸牌取最优的再打一张，按剩余枚数加权得到期望局面评分，
//! 并找出「改良牌」（摸到后不降向听、但能通过再打一张让进张变多的牌）。
//!
//! 为什么只做一层：每多一层分支约为 27 种摸牌 × 最多 14 种再打 ≈ 378 倍，
//! 两层就需要约 14 万次向听/进张评估，既超出实时建议的性能预算，
//! 也会把静态评估的误差层层放大；一层已能覆盖「有效牌质量（两面 / 嵌张 / 单钓）」
//! 与「改良牌」这两个同向听、同进张时最关键的差异。

use crate::hand::HandView;
use crate::shanten;
use crate::tile::{Tile, TileCounts, KIND_COUNT, SUITED_KINDS, TILE_COPIES};
use crate::ukeire;

/// 只对 1~2 向听做前瞻：更高向听时进张基数大、形状差异对胜率影响小，也省算力。
pub const MAX_SHANTEN: i8 = 2;
/// 一次决策最多对几个「同进张」候选做前瞻。
pub const MAX_CANDIDATES: usize = 4;

/// 一张改良牌：摸到它以后虽然向听不变，但换打一张能让进张变多。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImprovementTile {
    pub tile: Tile,
    pub remaining: u8,
    /// 摸到并换打一张后，同向听下的最优进张枚数
    pub ukeire_after: u16,
}

/// 一层前瞻结果。
#[derive(Clone, Debug, Default)]
pub struct Lookahead {
    /// 下一摸按剩余枚数加权的期望局面评分（与弃牌评分同口径：向听层级 + 进张）
    pub expected_value: f32,
    /// 去掉「进张带来的向听推进」后，只反映下一手形状 / 改良的评分增量
    pub bonus: f32,
    /// 改良牌（按剩余枚数降序、牌序升序）
    pub improvement_tiles: Vec<ImprovementTile>,
    pub improvement_total: u16,
}

/// 局面静态评分（和牌率的粗略代理，0~65）：
/// 听牌看等牌枚数，未听牌看向听层级与进张，量纲统一以便跨向听比较。
fn state_value(shanten: i8, ukeire_total: u16) -> f32 {
    match shanten {
        s if s <= 0 => (20.0 + 4.0 * ukeire_total as f32).min(65.0),
        1 => 10.0 + ukeire_total as f32,
        2 => 8.0 + 0.7 * ukeire_total as f32,
        _ => 5.0 + 0.4 * ukeire_total as f32,
    }
}

/// 对「打出一张后的 13 张结构手牌」做一层前瞻。
///
/// `base_shanten` / `base_ukeire` 是该 13 张手牌当前的向听与进张总枚数。
pub fn evaluate(
    hand: &HandView,
    visible: &TileCounts,
    base_shanten: i8,
    base_ukeire: u16,
) -> Lookahead {
    if base_shanten <= 0 || base_shanten > MAX_SHANTEN {
        return Lookahead::default();
    }
    let open = hand.meld_count();
    let baseline = state_value(base_shanten, base_ukeire);
    // 手里没有字牌时（贵阳捉鸡 108 张），摸牌面只需遍历 27 种数牌
    let has_honors = hand.concealed.0[SUITED_KINDS..KIND_COUNT].iter().any(|&c| c > 0);
    let draw_kinds = if has_honors { KIND_COUNT } else { SUITED_KINDS };
    let mut weight_sum = 0u32;
    let mut weighted = 0.0f32;
    let mut improvements: Vec<ImprovementTile> = Vec::new();
    let mut improvement_total = 0u16;

    for kind in 0..draw_kinds as u8 {
        let t = Tile(kind);
        let remaining = TILE_COPIES.saturating_sub(visible.count(t));
        if remaining == 0 {
            continue;
        }
        // 摸到的牌若和手里任何牌都不沾边（同花色点数差 > 2），只能当孤张再打出去，
        // 局面回到原样：不必逐个再打试探。
        let related = hand.concealed.count(t) > 0
            || (t.is_suited()
                && (0..SUITED_KINDS as u8).any(|k| {
                    let s = Tile(k);
                    hand.concealed.count(s) > 0
                        && s.suit_index() == t.suit_index()
                        && (s.rank() as i8 - t.rank() as i8).abs() <= 2
                }));
        if !related {
            weighted += remaining as f32 * baseline;
            weight_sum += remaining as u32;
            continue;
        }
        let mut drawn = hand.concealed;
        drawn.add(t);
        let s_t = shanten::shanten(&drawn, open);
        // 摸到 t 后 t 已进入己方可见牌，后续进张扣减要算上这一张
        let mut visible_t = *visible;
        visible_t.add(t);

        let mut best_v = f32::NEG_INFINITY;
        let mut best_u = 0u16;
        for k2 in 0..draw_kinds as u8 {
            let d2 = Tile(k2);
            if drawn.count(d2) == 0 {
                continue;
            }
            let mut after2 = drawn;
            after2.remove(d2);
            let s2 = shanten::shanten(&after2, open);
            if s2 > s_t {
                continue;
            }
            let u2 = ukeire::ukeire_total(&after2, open, &visible_t);
            let v = state_value(s2, u2);
            if v > best_v {
                best_v = v;
                best_u = u2;
            }
        }
        if !best_v.is_finite() {
            continue;
        }
        weighted += remaining as f32 * best_v;
        weight_sum += remaining as u32;
        if s_t == base_shanten && best_u > base_ukeire {
            improvements.push(ImprovementTile {
                tile: t,
                remaining,
                ukeire_after: best_u,
            });
            improvement_total += remaining as u16;
        }
    }

    if weight_sum == 0 {
        return Lookahead::default();
    }
    let expected_value = weighted / weight_sum as f32;
    // 前瞻增量 = 下一摸后的期望局面评分 − 当前局面评分。
    // 只会在「同向听、同进张」的候选之间参与排序（此时基数相同，差值纯粹来自
    // 有效牌摸到后的听牌宽度与改良牌收益）；再缩放到 ±6 分以内，
    // 足以打破平局，又不会压过安全度 / 大牌路线等考量。
    let bonus = ((expected_value - baseline) * 0.5).clamp(-6.0, 6.0);
    improvements.sort_by(|a, b| b.remaining.cmp(&a.remaining).then(a.tile.cmp(&b.tile)));
    Lookahead {
        expected_value,
        bonus,
        improvement_tiles: improvements,
        improvement_total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::TileCounts;

    fn hand_of(indices: &[u8]) -> HandView {
        let mut c = TileCounts::default();
        for &i in indices {
            c.add(Tile(i));
        }
        HandView::from_concealed(c)
    }

    fn hand_of_tiles(tiles: &[Tile]) -> HandView {
        let mut c = TileCounts::default();
        for &t in tiles {
            c.add(t);
        }
        HandView::from_concealed(c)
    }

    #[test]
    fn kanchan_improvement_tiles_are_found() {
        // 123m 456m 789m 46p 78s：1 向听，46p 嵌张可被 3p / 7p 改良成两面
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 14, 24, 25]);
        let visible = hand.visible_counts();
        let s = shanten::shanten(&hand.concealed, 0);
        let uk = ukeire::ukeire(&hand, &visible).total;
        assert_eq!(s, 1);
        let la = evaluate(&hand, &visible, s, uk);
        let tiles: Vec<Tile> = la.improvement_tiles.iter().map(|x| x.tile).collect();
        assert!(tiles.contains(&Tile::from_suited(1, 3)), "应识别 3 筒改良: {:?}", tiles);
        assert!(tiles.contains(&Tile::from_suited(1, 7)), "应识别 7 筒改良: {:?}", tiles);
        assert!(!tiles.contains(&Tile::from_suited(0, 1)), "无关牌不算改良: {:?}", tiles);
        assert!(la.improvement_total > 0);
        assert!(la.improvement_tiles.iter().all(|x| x.ukeire_after > uk));
        assert!(la.bonus.is_finite());
    }

    #[test]
    fn visible_exhaustion_removes_improvement_tiles() {
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 14, 24, 25]);
        let mut visible = hand.visible_counts();
        for _ in 0..4 {
            visible.add(Tile::from_suited(1, 3));
        }
        let s = shanten::shanten(&hand.concealed, 0);
        let uk = ukeire::ukeire(&hand, &visible).total;
        let la = evaluate(&hand, &visible, s, uk);
        assert!(
            !la.improvement_tiles
                .iter()
                .any(|x| x.tile == Tile::from_suited(1, 3)),
            "已见光 4 张的牌不应作为改良牌"
        );
    }

    #[test]
    fn tenpai_and_deep_shanten_skip_lookahead() {
        let tenpai = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]);
        let visible = tenpai.visible_counts();
        assert!(evaluate(&tenpai, &visible, 0, 3).improvement_tiles.is_empty());
        let far = hand_of(&[0, 2, 4, 6, 8, 9, 11, 13, 15, 17, 18, 20, 22]);
        let visible = far.visible_counts();
        let s = shanten::shanten(&far.concealed, 0);
        assert!(s > MAX_SHANTEN);
        let la = evaluate(&far, &visible, s, 20);
        assert!(la.improvement_tiles.is_empty());
        assert_eq!(la.bonus, 0.0);
    }

    #[test]
    fn better_shape_has_higher_expected_value() {
        // 同为 1 向听：46 筒嵌张 vs 45 筒两面，后者的下一手进张更宽
        let kanchan = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 14, 24, 25]);
        let ryanmen = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 13, 24, 25]);
        let mk = |h: &HandView| {
            let v = h.visible_counts();
            let s = shanten::shanten(&h.concealed, 0);
            let uk = ukeire::ukeire(h, &v).total;
            evaluate(h, &v, s, uk)
        };
        let a = mk(&kanchan);
        let b = mk(&ryanmen);
        assert!(
            b.expected_value > a.expected_value,
            "两面手牌的期望评分应更高: ryanmen={:.2} kanchan={:.2}",
            b.expected_value,
            a.expected_value
        );
    }

    #[test]
    fn bonus_separates_tied_hands_with_different_future() {
        // 同一 14 张手牌分别打掉一万 / 九筒后的 13 张：都是 2 向听、15 张进张，
        // 但下一手形状不同，一层前瞻应能区分
        let a = hand_of_tiles(&[
            Tile::from_suited(0, 5),
            Tile::from_suited(0, 7),
            Tile::from_suited(1, 3),
            Tile::from_suited(1, 4),
            Tile::from_suited(1, 8),
            Tile::from_suited(1, 8),
            Tile::from_suited(1, 9),
            Tile::from_suited(2, 1),
            Tile::from_suited(2, 6),
            Tile::from_suited(2, 7),
            Tile::from_suited(2, 8),
            Tile::from_suited(2, 8),
            Tile::from_suited(2, 9),
        ]);
        let b = hand_of_tiles(&[
            Tile::from_suited(0, 1),
            Tile::from_suited(0, 5),
            Tile::from_suited(0, 7),
            Tile::from_suited(1, 3),
            Tile::from_suited(1, 4),
            Tile::from_suited(1, 8),
            Tile::from_suited(1, 8),
            Tile::from_suited(2, 1),
            Tile::from_suited(2, 6),
            Tile::from_suited(2, 7),
            Tile::from_suited(2, 8),
            Tile::from_suited(2, 8),
            Tile::from_suited(2, 9),
        ]);
        let mk = |h: &HandView| {
            let v = h.visible_counts();
            let s = shanten::shanten(&h.concealed, 0);
            let uk = ukeire::ukeire(h, &v).total;
            (s, uk, evaluate(h, &v, s, uk))
        };
        let (sa, uka, la) = mk(&a);
        let (sb, ukb, lb) = mk(&b);
        assert_eq!(sa, sb);
        assert_eq!(uka, ukb);
        assert!(
            (la.bonus - lb.bonus).abs() > 0.05,
            "同向听同进张应能由前瞻区分: a={:.2} b={:.2}",
            la.bonus,
            lb.bonus
        );
        // 前瞻增量与期望评分同向（同一基数下）
        assert_eq!(la.bonus > lb.bonus, la.expected_value > lb.expected_value);
    }

    #[test]
    fn lookahead_is_deterministic() {
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 14, 24, 25]);
        let visible = hand.visible_counts();
        let a = evaluate(&hand, &visible, 1, 24);
        let b = evaluate(&hand, &visible, 1, 24);
        assert_eq!(a.improvement_tiles, b.improvement_tiles);
        assert_eq!(a.improvement_total, b.improvement_total);
        assert_eq!(a.expected_value, b.expected_value);
    }
}
