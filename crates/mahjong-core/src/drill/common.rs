//! 各题型共用的出题工具：固定牌序取样、seed 混淆、选项生成、牌组文本化与随机搭子构造。

use rand::Rng;
use rand_chacha::ChaCha8Rng;

use crate::shanten;
use crate::tile::{Tile, TileCounts, KIND_COUNT};
use crate::wall::shuffled_wall;

pub(super) fn sorted_first_tiles(seed: u64, n: usize) -> Vec<Tile> {
    let wall = shuffled_wall(seed);
    let mut tiles: Vec<Tile> = wall[..n].to_vec();
    tiles.sort_unstable();
    tiles
}

pub(super) fn group_text(tiles: &[Tile]) -> String {
    tiles.iter().map(|t| t.label()).collect::<Vec<_>>().join("")
}

/// 复合形提示：识别整手牌里的同花色局部复合形，给出角色徽标、拆法与取舍说明。
///
/// 每条提示都带三样教学信息（与图鉴同一套引擎口径，不另写说法）：
/// 1. 角色徽标 `【定海形｜已含成品面子，别拆】`——和「复合形策略图鉴」里的推荐标识同源；
/// 2. 引擎生成的拆法 / 进张说明（`ShapeGuide.note`）；
/// 3. 「进张多 ≠ 更快」的落地条件：块数已满（面子 + 搭子 ≥4 块，`plan_blocks` 的 `surplus > 0`）时，
///    潜力形 / 替补形的进张再多也不降向听，先拆它；块数没满时，潜力形的宽进张能直接开新块，值得留。
pub fn compound_shape_notes(tiles: &[Tile]) -> Vec<String> {
    use crate::shape::ShapeRole;
    let blocks_full = shanten::plan_blocks(&TileCounts::of(tiles), 0).surplus > 0;
    crate::shape::detect_hand_shapes(tiles)
        .into_iter()
        .map(|g| {
            let tail = match g.role {
                ShapeRole::Flex if blocks_full => {
                    "（手牌块数已满 4 块：这一档的进张再多也不降向听——进张多 ≠ 更快，先拆它。）"
                }
                ShapeRole::Flex => "（手牌块数没满：留着它开新块，宽进张能直接涨一块。）",
                ShapeRole::Reserve if blocks_full => {
                    "（手牌搭子过剩：进张多 ≠ 更快，先数块数再比进张，从它拆起。）"
                }
                _ => "",
            };
            format!("【{}｜{}】{}{}", g.role.name(), g.role.hint(), g.note, tail)
        })
        .collect()
}

pub(super) fn expand_counts(counts: &TileCounts) -> Vec<Tile> {
    let mut out = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        for _ in 0..counts.count(Tile(kind)) {
            out.push(Tile(kind));
        }
    }
    out
}

/// 把 (seed, 搜索偏移) 混成独立牌局号：避免相邻 seed 因收下同一偏移而重复出题。
pub(super) fn mixed_seed(seed: u64, offset: u64) -> u64 {
    let mut z = seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(offset.wrapping_mul(0x2545_F491_4F6C_DD1D));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 生成 4 个数字选项：正确答案 + 按 `deltas` 顺序取 3 个干扰值，去重后升序。
pub(super) fn numeric_options(answer: u32, deltas: &[i32], count: usize) -> Vec<u32> {
    let mut opts: Vec<u32> = vec![answer];
    for &d in deltas {
        let v = answer as i32 + d;
        if v <= 0 {
            continue;
        }
        let v = v as u32;
        if !opts.contains(&v) {
            opts.push(v);
        }
        if opts.len() >= count {
            break;
        }
    }
    let mut extra = 1i32;
    while opts.len() < count {
        let v = answer as i32 + extra;
        if v > 0 && !opts.contains(&(v as u32)) {
            opts.push(v as u32);
        }
        extra += 1;
    }
    opts.sort_unstable();
    opts
}

/// 在指定花色池里随机加一组顺子，保证任何牌种不超过 4 张。
pub(super) fn add_random_sequence(
    rng: &mut ChaCha8Rng,
    suits: &[u8],
    counts: &mut TileCounts,
) -> bool {
    for _ in 0..12 {
        let suit = suits[rng.gen_range(0..suits.len())];
        let base = suit * 9 + rng.gen_range(0..7u8);
        let set = [Tile(base), Tile(base + 1), Tile(base + 2)];
        let mut next = *counts;
        for &t in &set {
            next.add(t);
        }
        if next.0.iter().any(|&c| c > 4) {
            continue;
        }
        *counts = next;
        return true;
    }
    false
}

/// 在指定花色池里随机加一组刻子，保证任何牌种不超过 4 张。
pub(super) fn add_random_triplet(
    rng: &mut ChaCha8Rng,
    suits: &[u8],
    counts: &mut TileCounts,
) -> bool {
    for _ in 0..12 {
        let suit = suits[rng.gen_range(0..suits.len())];
        let t = Tile(suit * 9 + rng.gen_range(0..9u8));
        let mut next = *counts;
        for _ in 0..3 {
            next.add(t);
        }
        if next.0.iter().any(|&c| c > 4) {
            continue;
        }
        *counts = next;
        return true;
    }
    false
}

/// 在指定花色池里随机加一组面子（顺子或刻子），保证任何牌种不超过 4 张。
pub(super) fn add_random_meld(rng: &mut ChaCha8Rng, suits: &[u8], counts: &mut TileCounts) -> bool {
    if rng.gen_bool(0.5) {
        add_random_sequence(rng, suits, counts)
    } else {
        add_random_triplet(rng, suits, counts)
    }
}

/// 在指定花色池里随机加一对将牌，返回将牌牌种。
pub(super) fn add_random_pair(
    rng: &mut ChaCha8Rng,
    suits: &[u8],
    counts: &mut TileCounts,
) -> Option<Tile> {
    for _ in 0..12 {
        let suit = suits[rng.gen_range(0..suits.len())];
        let t = Tile(suit * 9 + rng.gen_range(0..9u8));
        let mut next = *counts;
        next.add(t);
        next.add(t);
        if next.0.iter().any(|&c| c > 4) {
            continue;
        }
        *counts = next;
        return Some(t);
    }
    None
}

pub(super) fn effective_shanten(counts: &TileCounts, melds: u8) -> i8 {
    let std = shanten::shanten(counts, melds);
    let sp = shanten::shanten_seven_pairs(counts, melds).unwrap_or(8);
    std.min(sp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compound_245_note_explains_ryanmen_over_kanchan() {
        // 123m 456m 789m + 5p + 2s4s5s（13 张）
        let indices = [0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 19, 21, 22];
        let tiles: Vec<Tile> = indices.iter().map(|&i| Tile(i)).collect();
        let counts = TileCounts::of(&tiles);
        let d = shanten::standard_decomposition(&counts, 0);
        assert_eq!(d.taatsu, vec![vec![Tile(21), Tile(22)]]);
        let notes = compound_shape_notes(&tiles);
        assert!(!notes.is_empty(), "应生成 245 复合形提示");
        let note = &notes[0];
        assert!(note.contains("两面"), "{note}");
        assert!(note.contains("嵌张"), "{note}");
        assert!(note.contains("少 4 张"), "{note}");
        assert!(note.contains("四连形"), "{note}");
    }

    #[test]
    fn compound_three_card_family_notes_cover_all_listed_forms() {
        // 134/245/356/467/578/689：用 3 组面子 + 该 3 张 + 1 张其他色牌组成 13 张题面
        for x in 1..=6u8 {
            let mut tiles: Vec<Tile> = Vec::new();
            for i in [0u8, 1, 2, 3, 4, 5, 6, 7, 8] {
                tiles.push(Tile(i));
            }
            // 筒子 5 作为单独浮牌
            tiles.push(Tile::from_suited(1, 5));
            for r in [x, x + 2, x + 3] {
                tiles.push(Tile::from_suited(2, r));
            }
            assert_eq!(tiles.len(), 13);
            let notes = compound_shape_notes(&tiles);
            assert_eq!(notes.len(), 1, "x={x}: {:?}", notes);
            let note = &notes[0];
            if x <= 5 {
                assert!(note.contains("两面") && note.contains("嵌张"), "{note}");
                assert!(note.contains("少 4 张"), "{note}");
            } else {
                assert!(note.contains("嵌张") && note.contains("边张"), "{note}");
                assert!(note.contains("进张数相同"), "{note}");
            }
        }
    }

    #[test]
    fn compound_five_run_note_explains_23456_three_improvements() {
        // 23456m + 123p + 456p + 77s（13 张）：听 1m/4m/7m 三种共 11 张
        let hand: Vec<Tile> = [2u8, 3, 4, 5, 6]
            .iter()
            .map(|&r| Tile::from_suited(0, r))
            .chain([1u8, 2, 3].iter().map(|&r| Tile::from_suited(1, r)))
            .chain([4u8, 5, 6].iter().map(|&r| Tile::from_suited(1, r)))
            .chain([7u8, 7].iter().map(|&r| Tile::from_suited(2, r)))
            .collect();
        assert_eq!(shanten::shanten(&TileCounts::of(&hand), 0), 0);
        let notes = compound_shape_notes(&hand);
        assert_eq!(notes.len(), 1, "{:?}", notes);
        let note = &notes[0];
        assert!(note.contains("五连形"), "{note}");
        assert!(note.contains("1 面子 + 1 搭子"), "{note}");
        assert!(note.contains("2×1 + 1 = 3"), "{note}");
        assert!(note.contains("进三张"), "{note}");
        assert!(
            note.contains("一万") && note.contains("四万") && note.contains("七万"),
            "{note}"
        );
        assert!(note.contains("11 张"), "{note}");
    }

    #[test]
    fn compound_shape_notes_carry_role_and_block_full_lesson() {
        // 块数已满：123条 + 357万（潜力形）+ 11/44/77/99筒四个对子 → 可拆 6 块，富余 1 块
        let hand: Vec<Tile> = [3u8, 5, 7]
            .iter()
            .map(|&r| Tile::from_suited(0, r))
            .chain([1u8, 2, 3].iter().map(|&r| Tile::from_suited(2, r)))
            .chain([1u8, 1, 4, 4, 7, 7, 9, 9].iter().map(|&r| Tile::from_suited(1, r)))
            .collect();
        assert_eq!(hand.len(), 14);
        assert!(
            shanten::plan_blocks(&TileCounts::of(&hand), 0).surplus > 0,
            "题面应超出 5 块预算"
        );
        let notes = compound_shape_notes(&hand);
        let n = notes
            .iter()
            .find(|n| n.contains("三万、五万、七万"))
            .expect("应提示 357 潜力形");
        assert!(n.starts_with("【潜力形｜块数没满才留，满了先拆】"), "{n}");
        assert!(n.contains("块数已满") && n.contains("进张多 ≠ 更快"), "{n}");
        // 富余块里的替补形（两组双对子）同样提示「进张多 ≠ 更快，从它拆起」
        assert!(
            notes.iter().any(|n| {
                n.starts_with("【替补形｜搭子过剩时先拆它】") && n.contains("进张多 ≠ 更快")
            }),
            "{notes:?}"
        );

        // 块数没满：123m456m789m + 5p + 245s（潜力形）→ 提示「块数没满，值得留」
        let indices = [0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 19, 21, 22];
        let tiles: Vec<Tile> = indices.iter().map(|&i| Tile(i)).collect();
        assert!(
            shanten::plan_blocks(&TileCounts::of(&tiles), 0).surplus <= 0,
            "3 面子 + 245 还没占满 5 块预算"
        );
        let notes = compound_shape_notes(&tiles);
        let n = &notes[0];
        assert!(n.starts_with("【潜力形｜块数没满才留，满了先拆】"), "{n}");
        assert!(n.contains("块数没满") && !n.contains("进张多 ≠ 更快"), "{n}");
    }

    #[test]
    fn numeric_options_are_distinct_and_contain_answer() {
        for ans in 1..=80u32 {
            let opts = numeric_options(ans, &[1, 2, 4, 5, -1, -2, -4], 4);
            assert_eq!(opts.len(), 4, "ans={ans} opts={opts:?}");
            assert!(opts.contains(&ans), "选项必须含正确答案 ans={ans}");
            let mut sorted = opts.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), 4, "选项不得重复 ans={ans} opts={opts:?}");
            assert!(opts.iter().all(|&v| v > 0));
        }
    }
}
