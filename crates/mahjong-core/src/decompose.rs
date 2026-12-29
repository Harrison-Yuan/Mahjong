//! 和牌拆解：标准型（含副露）与七对（含四归一，用于龙七对）。
//!
//! 同手牌可能有多种拆法（对应不同番型），返回全部合法拆解，由算番层取最优。

use crate::hand::HandView;
use crate::tile::{Tile, TileCounts, KIND_COUNT, SUITED_KINDS};

/// 一组面子。副露统一按刻子参与结构（杠的第 4 张不占结构位）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Set {
    /// 顺子：`suit` 0..3，`start` 为起始点数 1..7。
    Sequence { suit: u8, start: u8 },
    /// 刻子（含碰/杠）。
    Triplet(Tile),
}

impl Set {
    /// 该面子包含的牌（3 张）。
    pub fn tiles(&self) -> [Tile; 3] {
        match *self {
            Set::Sequence { suit, start } => {
                let base = suit * 9 + (start - 1);
                [Tile(base), Tile(base + 1), Tile(base + 2)]
            }
            Set::Triplet(t) => [t, t, t],
        }
    }

    pub fn contains(&self, tile: Tile) -> bool {
        self.tiles().contains(&tile)
    }
}

/// 和牌形态。
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum HandForm {
    /// 标准型：4 组面子 + 将（副露计入 `sets`）。
    Standard,
    /// 七对；`quad_kinds` 记录四归一的牌种（非空即龙七对）。
    SevenPairs { quad_kinds: Vec<Tile> },
}

/// 一种完整拆解。
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Decomposition {
    /// 4 组面子（含副露）。
    pub sets: Vec<Set>,
    /// 将牌（标准型才有）。
    pub pair: Option<Tile>,
    pub form: HandForm,
}

impl Decomposition {
    pub fn is_seven_pairs(&self) -> bool {
        matches!(self.form, HandForm::SevenPairs { .. })
    }

    pub fn quad_kinds(&self) -> &[Tile] {
        match &self.form {
            HandForm::SevenPairs { quad_kinds } => quad_kinds,
            HandForm::Standard => &[],
        }
    }

    /// 是否全部由刻子/杠组成（大对子）。
    pub fn is_all_triplets(&self) -> bool {
        matches!(self.form, HandForm::Standard)
            && self.sets.iter().all(|s| matches!(s, Set::Triplet(_)))
    }
}

/// 返回手牌的全部合法拆解（标准型 + 七对）。
pub fn decompose_all(hand: &HandView) -> Vec<Decomposition> {
    let mut out = Vec::new();

    // 七对：无副露、14 张、所有牌种计数为偶数且恰好 7 对
    if hand.melds.is_empty() && hand.concealed.total() == 14 {
        let mut all_even = true;
        let mut pairs = 0u8;
        let mut quads = Vec::new();
        for kind in 0..KIND_COUNT as u8 {
            let c = hand.concealed.count(Tile(kind));
            if c % 2 != 0 {
                all_even = false;
                break;
            }
            pairs += c / 2;
            if c == 4 {
                quads.push(Tile(kind));
            }
        }
        if all_even && pairs == 7 {
            out.push(Decomposition {
                sets: Vec::new(),
                pair: None,
                form: HandForm::SevenPairs { quad_kinds: quads },
            });
        }
    }

    // 标准型
    let open_sets: Vec<Set> = hand.melds.iter().map(|m| Set::Triplet(m.tile)).collect();
    let needed_sets = 4usize.saturating_sub(open_sets.len());
    let expected_concealed = needed_sets * 3 + 2;
    if hand.concealed.total() as usize == expected_concealed {
        for pair_kind in 0..KIND_COUNT as u8 {
            let pair_tile = Tile(pair_kind);
            if hand.concealed.count(pair_tile) < 2 {
                continue;
            }
            let mut remaining = hand.concealed;
            remaining.remove(pair_tile);
            remaining.remove(pair_tile);

            let mut acc: Vec<Set> = Vec::new();
            collect_standard(remaining, needed_sets, &mut acc, &open_sets, pair_tile, &mut out);
        }
    }

    // 去重并保持确定性顺序（标准型在前，七对在后）
    out.sort_by(|a, b| {
        let key_a = sort_key(a);
        let key_b = sort_key(b);
        key_a.cmp(&key_b)
    });
    out.dedup();
    out
}

fn sort_key(d: &Decomposition) -> (u8, Option<Tile>, Vec<Set>) {
    let form_rank = if d.is_seven_pairs() { 1 } else { 0 };
    let mut sets = d.sets.clone();
    sets.sort();
    (form_rank, d.pair, sets)
}

fn collect_standard(
    remaining: TileCounts,
    needed_sets: usize,
    acc: &mut Vec<Set>,
    open_sets: &[Set],
    pair: Tile,
    out: &mut Vec<Decomposition>,
) {
    if acc.len() == needed_sets {
        if remaining.total() == 0 {
            let mut sets = open_sets.to_vec();
            sets.extend(acc.iter().copied());
            sets.sort();
            out.push(Decomposition {
                sets,
                pair: Some(pair),
                form: HandForm::Standard,
            });
        }
        return;
    }
    let Some(first) = (0..KIND_COUNT as u8).find(|&k| remaining.count(Tile(k)) > 0) else {
        return;
    };

    // 刻子
    if remaining.count(Tile(first)) >= 3 {
        let mut next = remaining;
        for _ in 0..3 {
            next.remove(Tile(first));
        }
        acc.push(Set::Triplet(Tile(first)));
        collect_standard(next, needed_sets, acc, open_sets, pair, out);
        acc.pop();
    }

    // 顺子（仅数牌，且同花色内起始点数 <= 7）
    if (first as usize) < SUITED_KINDS && (first % 9) <= 6 {
        let t1 = Tile(first);
        let t2 = Tile(first + 1);
        let t3 = Tile(first + 2);
        if remaining.count(t1) > 0 && remaining.count(t2) > 0 && remaining.count(t3) > 0 {
            let mut next = remaining;
            next.remove(t1);
            next.remove(t2);
            next.remove(t3);
            acc.push(Set::Sequence {
                suit: first / 9,
                start: first % 9 + 1,
            });
            collect_standard(next, needed_sets, acc, open_sets, pair, out);
            acc.pop();
        }
    }
}

/// 是否为一手完整的和牌（标准型或七对）。
pub fn is_winning_hand(hand: &HandView) -> bool {
    !decompose_all(hand).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hand::{Meld, MeldKind};

    fn counts_of(indices: &[u8]) -> TileCounts {
        let mut c = TileCounts::default();
        for &i in indices {
            c.add(Tile(i));
        }
        c
    }

    #[test]
    fn standard_hand_decomposes_to_one() {
        // 123m 456m 789m 123p 55p
        let hand = HandView::from_concealed(counts_of(&[
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13,
        ]));
        let decomps = decompose_all(&hand);
        assert_eq!(decomps.len(), 1);
        assert_eq!(decomps[0].form, HandForm::Standard);
        assert_eq!(decomps[0].pair, Some(Tile(13)));
        assert_eq!(decomps[0].sets.len(), 4);
    }

    #[test]
    fn ambiguous_hand_returns_all_decompositions() {
        // 111 222 333m 456p 99s → 既可三刻子，也可三组 123m 顺子
        let hand = HandView::from_concealed(counts_of(&[
            0, 0, 0, 1, 1, 1, 2, 2, 2, 12, 13, 14, 26, 26,
        ]));
        let decomps = decompose_all(&hand);
        assert_eq!(decomps.len(), 2, "应得到刻子拆法与顺子拆法");
        // 刻子拆法：111m 222m 333m 456p + 99s
        let triplet_form = decomps.iter().find(|d| {
            d.sets
                .iter()
                .filter(|s| matches!(s, Set::Triplet(_)))
                .count()
                == 3
        });
        // 顺子拆法：123m ×3 + 456p + 99s
        let seq_form = decomps.iter().find(|d| {
            d.sets
                .iter()
                .filter(|s| matches!(s, Set::Sequence { .. }))
                .count()
                == 4
        });
        assert!(triplet_form.is_some());
        assert!(seq_form.is_some());
    }

    #[test]
    fn seven_pairs_and_dragon_seven_pairs() {
        let hand = HandView::from_concealed(counts_of(&[
            0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6,
        ]));
        let decomps = decompose_all(&hand);
        assert!(decomps.iter().any(|d| d.is_seven_pairs()));
        let sp = decomps.iter().find(|d| d.is_seven_pairs()).unwrap();
        assert!(sp.quad_kinds().is_empty());

        // 龙七对：含四归一
        let hand = HandView::from_concealed(counts_of(&[
            0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5,
        ]));
        let decomps = decompose_all(&hand);
        let sp = decomps.iter().find(|d| d.is_seven_pairs()).unwrap();
        assert_eq!(sp.quad_kinds(), &[Tile(0)]);
    }

    #[test]
    fn melds_are_included_in_decomposition() {
        // 碰 1m + 暗手 456m 789m 123p 55p (11 张)
        let hand = HandView::new(
            counts_of(&[3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13]),
            vec![Meld::new(MeldKind::Peng, Tile(0))],
        );
        let decomps = decompose_all(&hand);
        assert_eq!(decomps.len(), 1);
        assert_eq!(decomps[0].sets.len(), 4);
        assert!(decomps[0].sets.contains(&Set::Triplet(Tile(0))));
    }

    #[test]
    fn non_winning_hand_has_no_decomposition() {
        let hand = HandView::from_concealed(counts_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]));
        assert!(decompose_all(&hand).is_empty());
    }
}
