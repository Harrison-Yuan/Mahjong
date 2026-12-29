//! 听牌集合：对 13 张结构手牌枚举所有和牌张，给出每张的番型、番数与门槛。
//!
//! 门槛区分点胡 / 自摸（无豆点胡需 ≥5 番、自摸不限），由 `fan::score_win` 统一判定。

use crate::decompose::decompose_all;
use crate::fan::{score_win, ScoreSheet, WinFlags};
use crate::hand::HandView;
use crate::rules::RuleConfig;
use crate::tile::{Tile, TileCounts, KIND_COUNT, TILE_COPIES};

#[derive(Clone, Debug)]
pub struct Wait {
    pub tile: Tile,
    /// 该和牌张的理论剩余枚数（4 - 可见）
    pub remaining: u8,
    /// 点胡口径的算番结果（含门槛判断）
    pub by_discard: ScoreSheet,
    /// 自摸口径的算番结果（含自摸 +1 与门槛判断）
    pub by_self_draw: ScoreSheet,
}

impl Wait {
    /// 是否至少有一种和牌方式可行（点胡满足门槛，或自摸满足门槛）
    pub fn winnable(&self) -> bool {
        self.by_discard.can_win_by_discard || self.by_discard.can_win_by_self_draw
    }
}

/// 枚举手牌的全部听牌张。仅当手牌为 13 张结构（等待和牌张）时有意义。
pub fn waits(
    hand: &HandView,
    visible: &TileCounts,
    flags: WinFlags,
    rules: &RuleConfig,
) -> Vec<Wait> {
    if hand.structural_tiles() != 13 {
        return Vec::new();
    }
    let base_flags = WinFlags {
        has_pass: flags.has_pass || hand.has_gang(),
        ..flags
    };
    let mut out = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        let tile = Tile(kind);
        if hand.concealed.count(tile) >= TILE_COPIES {
            continue;
        }
        let mut next = hand.concealed;
        next.add(tile);
        let hand_with_win = HandView::new(next, hand.melds.clone());
        if decompose_all(&hand_with_win).is_empty() {
            continue;
        }
        let discard_flags = WinFlags {
            self_draw: false,
            ..base_flags
        };
        let self_flags = WinFlags {
            self_draw: true,
            ..base_flags
        };
        let Some(by_discard) = score_win(&hand_with_win, tile, discard_flags, rules) else {
            continue;
        };
        let Some(by_self_draw) = score_win(&hand_with_win, tile, self_flags, rules) else {
            continue;
        };
        let remaining = TILE_COPIES.saturating_sub(visible.count(tile));
        out.push(Wait {
            tile,
            remaining,
            by_discard,
            by_self_draw,
        });
    }
    // 剩余枚数多的张在前，便于展示
    out.sort_by(|a, b| {
        b.remaining
            .cmp(&a.remaining)
            .then(b.by_discard.fan_total.cmp(&a.by_discard.fan_total))
            .then(a.tile.cmp(&b.tile))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::default_ruleset;

    fn hand_of(indices: &[u8]) -> HandView {
        let mut c = TileCounts::default();
        for &i in indices {
            c.add(Tile(i));
        }
        HandView::from_concealed(c)
    }

    #[test]
    fn ping_hu_tenpai_waits_are_flagged_gate() {
        // 123m 456m 789m 23p 55p：听 1p / 4p，均为平胡（非单钓）
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13]);
        let visible = hand.visible_counts();
        let ws = waits(&hand, &visible, WinFlags::default(), default_ruleset());
        assert_eq!(ws.len(), 2, "应听 1p 与 4p，实际 {:?}", ws.iter().map(|w| w.tile).collect::<Vec<_>>());
        assert!(ws.iter().any(|w| w.tile == Tile(9)));
        assert!(ws.iter().any(|w| w.tile == Tile(12)));
        for w in &ws {
            assert!(!w.by_discard.can_win_by_discard, "无豆平胡点胡不可行");
            assert!(w.by_discard.can_win_by_self_draw);
            assert!(w.by_self_draw.can_win_by_self_draw);
            assert_eq!(w.by_discard.main_fan_total, 1);
        }
    }

    #[test]
    fn qing_qi_dui_tenpai_can_win_by_discard() {
        // 清七对听牌：1p1p 2p2p 3p3p 5p5p 6p6p 8p8p 9p 听 9p
        let hand = hand_of(&[9, 9, 10, 10, 11, 11, 13, 13, 14, 14, 16, 16, 17]);
        let visible = hand.visible_counts();
        let ws = waits(&hand, &visible, WinFlags::default(), default_ruleset());
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].tile, Tile(17));
        assert!(ws[0].by_discard.can_win_by_discard, "清七对 ≥5 番可点胡");
        assert_eq!(ws[0].by_discard.fan_total, 20);
    }

    #[test]
    fn multi_wait_hand_lists_all_waits() {
        // 123m 456m 789m 55p 56s → 两面听 4s / 7s
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 13, 22, 23]);
        let visible = hand.visible_counts();
        let ws = waits(&hand, &visible, WinFlags::default(), default_ruleset());
        let tiles: Vec<u8> = ws.iter().map(|w| w.tile.0).collect();
        assert!(tiles.contains(&21), "应听 5 条，实际 {:?}", tiles);
        assert!(tiles.contains(&24), "应听 8 条，实际 {:?}", tiles);
    }
}
