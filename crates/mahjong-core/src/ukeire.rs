//! 进张（有效牌）计算。
//!
//! `visible` 必须是"全局可见计数"（至少包含己方暗手与副露），剩余枚数 = 4 - 可见。

use crate::hand::HandView;
use crate::shanten::{self, WIN_SHANTEN};
use crate::tile::{Tile, TileCounts, KIND_COUNT, SUITED_KINDS, TILE_COPIES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UkeireTile {
    pub tile: Tile,
    pub remaining: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ukeire {
    /// 有效牌理论剩余总枚数
    pub total: u16,
    /// (有效牌, 剩余枚数)，按剩余枚数降序、牌序升序
    pub tiles: Vec<UkeireTile>,
}

/// 13 张结构手牌的进张：摸到后能降低向听的牌。
pub fn ukeire(hand: &HandView, visible: &TileCounts) -> Ukeire {
    let open = hand.meld_count();
    let current = shanten::shanten(&hand.concealed, open);
    if current == WIN_SHANTEN {
        return Ukeire::default();
    }
    let mut tiles = Vec::new();
    let mut total = 0u16;
    for kind in 0..KIND_COUNT as u8 {
        let tile = Tile(kind);
        let remaining = TILE_COPIES.saturating_sub(visible.count(tile));
        if remaining == 0 {
            continue;
        }
        let mut next = hand.concealed;
        next.add(tile);
        if shanten::shanten(&next, open) < current {
            tiles.push(UkeireTile { tile, remaining });
            total += remaining as u16;
        }
    }
    tiles.sort_by(|a, b| b.remaining.cmp(&a.remaining).then(a.tile.cmp(&b.tile)));
    Ukeire { total, tiles }
}

/// 13 张结构手牌的进张总枚数（只要总数、不收集明细；前瞻等热路径用）。
pub fn ukeire_total(counts: &TileCounts, open_melds: u8, visible: &TileCounts) -> u16 {
    let current = shanten::shanten(counts, open_melds);
    if current == WIN_SHANTEN {
        return 0;
    }
    // 手里没有字牌时，摸一张字牌不可能降低向听，跳过 7 种字牌
    let has_honors = counts.0[SUITED_KINDS..KIND_COUNT].iter().any(|&c| c > 0);
    let kinds = if has_honors { KIND_COUNT } else { SUITED_KINDS };
    let mut total = 0u16;
    for kind in 0..kinds as u8 {
        let tile = Tile(kind);
        let remaining = TILE_COPIES.saturating_sub(visible.count(tile));
        if remaining == 0 {
            continue;
        }
        let mut next = *counts;
        next.add(tile);
        if shanten::shanten(&next, open_melds) < current {
            total += remaining as u16;
        }
    }
    total
}

/// 以自定义向听函数评估的进张（用于大牌路线：清一色 / 七对 / 大对子）。
///
/// `eval` 接收"当前牌计数（仅允许的牌）"，返回该路线向听；
/// `allowed` 限定可摸的牌种（如清一色只允许目标花色）。
pub fn ukeire_with<E, A>(
    counts: &TileCounts,
    open_melds: u8,
    visible: &TileCounts,
    allowed: A,
    eval: E,
) -> Ukeire
where
    A: Fn(Tile) -> bool,
    E: Fn(&TileCounts, u8) -> i8,
{
    let current = eval(counts, open_melds);
    if current == WIN_SHANTEN {
        return Ukeire::default();
    }
    let mut tiles = Vec::new();
    let mut total = 0u16;
    for kind in 0..KIND_COUNT as u8 {
        let tile = Tile(kind);
        if !allowed(tile) {
            continue;
        }
        let remaining = TILE_COPIES.saturating_sub(visible.count(tile));
        if remaining == 0 {
            continue;
        }
        let mut next = *counts;
        next.add(tile);
        if eval(&next, open_melds) < current {
            tiles.push(UkeireTile { tile, remaining });
            total += remaining as u16;
        }
    }
    tiles.sort_by(|a, b| b.remaining.cmp(&a.remaining).then(a.tile.cmp(&b.tile)));
    Ukeire { total, tiles }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::Tile;

    fn hand_of(indices: &[u8]) -> HandView {
        let mut c = TileCounts::default();
        for &i in indices {
            c.add(Tile(i));
        }
        HandView::from_concealed(c)
    }

    #[test]
    fn tenpai_hand_ukeire_lists_winning_tiles() {
        // 123m 456m 789m 123p 5p 听 5p（还剩 3 张：己方 1 张）
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]);
        let visible = hand.visible_counts();
        let u = ukeire(&hand, &visible);
        assert_eq!(u.total, 3);
        assert_eq!(u.tiles.len(), 1);
        assert_eq!(u.tiles[0].tile, Tile(13));
        assert_eq!(u.tiles[0].remaining, 3);
    }

    #[test]
    fn one_shanten_hand_has_effective_tiles() {
        // 123m 456m 789m 1p 3p 5s 9s (13 张)
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 22, 26]);
        let visible = hand.visible_counts();
        let u = ukeire(&hand, &visible);
        assert!(u.total > 0);
        // 2p 是嵌张进张
        assert!(u.tiles.iter().any(|t| t.tile == Tile(10)));
    }

    #[test]
    fn ukeire_total_matches_ukeire_details() {
        // 123m 456m 789m 1p 3p 5s 9s
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 22, 26]);
        let visible = hand.visible_counts();
        assert_eq!(
            ukeire_total(&hand.concealed, 0, &visible),
            ukeire(&hand, &visible).total
        );
        // 听牌手牌：总数即和牌张剩余枚数
        let tenpai = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]);
        let visible = tenpai.visible_counts();
        assert_eq!(
            ukeire_total(&tenpai.concealed, 0, &visible),
            ukeire(&tenpai, &visible).total
        );
    }

    #[test]
    fn ukeire_with_restricts_to_suit() {
        // 清一色路线：万子 123456789 + 1p 3p，仅允许万子
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 13, 13]);
        let visible = hand.visible_counts();
        let mut restricted = TileCounts::default();
        for k in 0..9u8 {
            for _ in 0..hand.concealed.count(Tile(k)) {
                restricted.add(Tile(k));
            }
        }
        let u = ukeire_with(
            &restricted,
            0,
            &visible,
            |t| t.0 < 9,
            |c, open| shanten::shanten_standard(c, open),
        );
        assert!(u.tiles.iter().all(|x| x.tile.0 < 9));
    }
}
