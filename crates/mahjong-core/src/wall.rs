//! 牌墙、洗牌与发牌。
//!
//! 全部随机性来自 `seed`（ChaCha8），同一 seed 必然产生同一牌局，便于出题、复盘与测试复现。

use crate::tile::{Tile, SUITED_KINDS, TILE_COPIES};
use rand::seq::SliceRandom;
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use rand::SeedableRng;

/// 固定 4 人。
pub const PLAYERS: usize = 4;
/// 起手张数（庄家多 1 张）。
pub const HAND_SIZE: usize = 13;

/// 构造一副 108 张牌（万/筒/条各 4 张）。
pub fn build_wall() -> Vec<Tile> {
    let mut wall = Vec::with_capacity(SUITED_KINDS * TILE_COPIES as usize);
    for kind in 0..SUITED_KINDS as u8 {
        for _ in 0..TILE_COPIES {
            wall.push(Tile(kind));
        }
    }
    wall
}

/// 用 seed 洗牌后的完整牌墙。
pub fn shuffled_wall(seed: u64) -> Vec<Tile> {
    let mut wall = build_wall();
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    wall.shuffle(&mut rng);
    wall
}

/// 一次发牌结果（贵阳捉鸡：牌墙 108，庄 14、闲 13，余 55）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dealt {
    pub seed: u64,
    /// 庄家座位（0..4）。
    pub dealer: u8,
    /// 各座位手牌（已按牌序排序，方便展示）。
    pub hands: [Vec<Tile>; PLAYERS],
    /// 牌墙剩余张数。
    pub wall_remaining: usize,
}

/// 按 seed 发牌：随机定庄；顺时针/逆时针依次各发 13 张，庄家补 1 张。
pub fn deal(seed: u64) -> Dealt {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut wall = build_wall();
    wall.shuffle(&mut rng);

    let dealer = rng.gen_range(0..PLAYERS as u8);

    let mut hands: [Vec<Tile>; PLAYERS] = std::array::from_fn(|_| Vec::with_capacity(HAND_SIZE + 1));
    let mut cursor = 0usize;
    for _ in 0..HAND_SIZE {
        for hand in hands.iter_mut() {
            hand.push(wall[cursor]);
            cursor += 1;
        }
    }
    hands[dealer as usize].push(wall[cursor]);
    cursor += 1;

    for hand in hands.iter_mut() {
        hand.sort();
    }

    Dealt {
        seed,
        dealer,
        hands,
        wall_remaining: wall.len() - cursor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_has_108_tiles_four_of_each_kind() {
        let wall = build_wall();
        assert_eq!(wall.len(), 108);
        for kind in 0..SUITED_KINDS as u8 {
            let count = wall.iter().filter(|&&t| t == Tile(kind)).count();
            assert_eq!(count, 4, "牌 {kind} 应有 4 张");
        }
    }

    #[test]
    fn deal_distributes_14_13_13_13_and_leaves_55() {
        for seed in 0..50u64 {
            let d = deal(seed);
            // 108 - (13×4 + 庄家补 1) = 55
            assert_eq!(d.wall_remaining, 55);
            assert!(d.dealer < 4);
            let mut total = 0;
            for (seat, hand) in d.hands.iter().enumerate() {
                let expected = if seat == d.dealer as usize { 14 } else { 13 };
                assert_eq!(hand.len(), expected, "seed={seed} seat={seat}");
                total += hand.len();
                // 排序且每张牌不超过 4 张
                let mut sorted = hand.clone();
                sorted.sort();
                assert_eq!(&sorted, hand);
                for &t in hand {
                    assert!(t.is_suited());
                }
            }
            assert_eq!(total, 53);
        }
    }

    #[test]
    fn deal_is_deterministic_per_seed() {
        let a = deal(20261229);
        let b = deal(20261229);
        assert_eq!(a, b);
    }

    #[test]
    fn different_seeds_give_different_hands() {
        let a = deal(1);
        let b = deal(2);
        assert_ne!(a.hands, b.hands);
    }

    #[test]
    fn no_tile_kind_exceeds_four_copies_across_hands() {
        for seed in 0..100u64 {
            let d = deal(seed);
            for kind in 0..SUITED_KINDS as u8 {
                let count: usize = d
                    .hands
                    .iter()
                    .flat_map(|h| h.iter())
                    .filter(|&&t| t == Tile(kind))
                    .count();
                assert!(count <= 4, "seed={seed} kind={kind} count={count}");
            }
        }
    }
}
