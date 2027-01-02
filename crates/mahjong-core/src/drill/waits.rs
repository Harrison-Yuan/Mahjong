//! 听口识别题：听牌手牌的全部和牌张与听口形状。

use super::types::{WaitsFeedback, WaitsQuestion};
use super::Strength;

use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::decompose::decompose_all;
use crate::fan::WinFlags;
use crate::hand::HandView;
use crate::rules::{default_ruleset, RuleConfig};
use crate::shanten;
use crate::tenpai;
use crate::tile::{Tile, TileCounts, SUITED_KINDS};

use super::common::{
    add_random_meld, add_random_pair, expand_counts, mixed_seed, sorted_first_tiles,
};

/// 对一手 13 张牌构造听口题：只接受「已听牌、和牌张 1~4 种」的手牌，并按形状标注题型。
fn build_waits(tiles: &[Tile], rules: &RuleConfig) -> Option<WaitsQuestion> {
    if tiles.len() != 13 {
        return None;
    }
    let hand = HandView::from_concealed(TileCounts::of(tiles));
    let std = shanten::shanten(&hand.concealed, 0);
    let sp = shanten::shanten_seven_pairs(&hand.concealed, 0).unwrap_or(8);
    if std != 0 && sp != 0 {
        return None;
    }
    let ws = tenpai::waits(&hand, &hand.visible_counts(), WinFlags::default(), rules);
    if ws.is_empty() || ws.len() > 4 {
        return None;
    }
    let waits: Vec<(Tile, u16)> = ws.iter().map(|w| (w.tile, w.remaining as u16)).collect();
    // 明细必须不重不漏：牌种互异、剩余 ≥1
    let mut kinds: Vec<u8> = waits.iter().map(|(t, _)| t.0).collect();
    kinds.sort_unstable();
    kinds.dedup();
    if kinds.len() != waits.len() || waits.iter().any(|&(_, r)| r == 0) {
        return None;
    }
    // 按牌序输出，题面稳定
    let mut waits = waits;
    waits.sort_unstable_by_key(|(t, _)| t.0);
    let wait_tiles: Vec<Tile> = waits.iter().map(|(t, _)| *t).collect();
    let pattern = wait_pattern(tiles, &wait_tiles).to_string();
    Some(WaitsQuestion {
        tiles: tiles.to_vec(),
        waits,
        pattern,
    })
}

/// 听口题固定兜底手牌：123m 456m 789m 23p 55p，听 1p / 4p。
const WAITS_FALLBACK_TILES: [u8; 13] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13];

/// 听口题型标签（按 seed 轮换，覆盖典型听牌形状）。
const WAIT_PATTERNS: [&str; 8] = [
    "两面听",
    "双碰听",
    "嵌张听",
    "边张听",
    "单钓听",
    "七对单钓",
    "三面听",
    "四面听",
];

/// 判定听牌手牌的典型听口形状（用于分类标注与轮换出题）。
fn wait_pattern(tiles: &[Tile], waits: &[Tile]) -> &'static str {
    let counts = TileCounts::of(tiles);
    let std_shanten = shanten::shanten_standard(&counts, 0);
    if waits.len() == 1 {
        let w = waits[0];
        let sp = shanten::shanten_seven_pairs(&counts, 0).unwrap_or(8);
        if sp == 0 && std_shanten != 0 {
            return "七对单钓";
        }
        let mut with = counts;
        with.add(w);
        for d in decompose_all(&HandView::from_concealed(with)) {
            if d.is_seven_pairs() && std_shanten != 0 {
                return "七对单钓";
            }
            if d.pair == Some(w) {
                return "单钓听";
            }
            for s in &d.sets {
                if let crate::decompose::Set::Sequence { start, .. } = *s {
                    let r = w.rank();
                    if r >= start && r < start + 3 {
                        if r == start + 1 {
                            return "嵌张听";
                        }
                        if (start == 1 && r == 3) || (start == 7 && r == 7) {
                            return "边张听";
                        }
                        return "两面听";
                    }
                }
            }
        }
        return "单钓听";
    }
    if waits.len() == 2 {
        // 双碰：两枚和牌张都在手里成对（刻子+对子复合形里对子可能已有 3 张，取 >= 2）
        if waits.iter().all(|&w| counts.count(w) >= 2) {
            return "双碰听";
        }
        return "两面听";
    }
    if waits.len() == 3 {
        "三面听"
    } else {
        "四面听"
    }
}

/// 模板构造典型听口手牌：听口形状放在一个花色，其余面子/将牌放在另两个花色，互不干扰。
fn shaped_multi_wait(rng: &mut ChaCha8Rng, kind: &str) -> Option<Vec<Tile>> {
    let suit = rng.gen_range(0..3u8);
    let others: Vec<u8> = (0..3u8).filter(|&s| s != suit).collect();
    let base = suit * 9;
    let mut counts = TileCounts::default();
    match kind {
        "两面听" => {
            // 3 面子 + 将 + 同花连张（中间张，听 2 种）
            for _ in 0..3 {
                if !add_random_meld(rng, &others, &mut counts) {
                    return None;
                }
            }
            add_random_pair(rng, &others, &mut counts)?;
            let r = rng.gen_range(1..=6u8);
            counts.add(Tile(base + r));
            counts.add(Tile(base + r + 1));
        }
        "双碰听" => {
            // 3 面子 + 2 对不同牌（听两张对子牌）
            for _ in 0..3 {
                if !add_random_meld(rng, &others, &mut counts) {
                    return None;
                }
            }
            let p1 = add_random_pair(rng, &others, &mut counts)?;
            let mut placed = false;
            for _ in 0..24 {
                let s = others[rng.gen_range(0..others.len())];
                let t = Tile(s * 9 + rng.gen_range(0..9u8));
                if t == p1 {
                    continue;
                }
                let mut next = counts;
                next.add(t);
                next.add(t);
                if next.0.iter().any(|&c| c > 4) {
                    continue;
                }
                counts = next;
                placed = true;
                break;
            }
            if !placed {
                return None;
            }
        }
        "嵌张听" => {
            // 3 面子 + 将 + 同花嵌张（间隔 2）
            for _ in 0..3 {
                if !add_random_meld(rng, &others, &mut counts) {
                    return None;
                }
            }
            add_random_pair(rng, &others, &mut counts)?;
            let a = rng.gen_range(0..=6u8);
            counts.add(Tile(base + a));
            counts.add(Tile(base + a + 2));
        }
        "边张听" => {
            // 3 面子 + 将 + 同花 12 或 89（边张）
            for _ in 0..3 {
                if !add_random_meld(rng, &others, &mut counts) {
                    return None;
                }
            }
            add_random_pair(rng, &others, &mut counts)?;
            let a = if rng.gen_bool(0.5) { 0u8 } else { 7u8 };
            counts.add(Tile(base + a));
            counts.add(Tile(base + a + 1));
        }
        "单钓听" => {
            // 4 组面子（另两门）+ 单张：听单张成将
            for _ in 0..4 {
                if !add_random_meld(rng, &others, &mut counts) {
                    return None;
                }
            }
            counts.add(Tile(base + rng.gen_range(0..9u8)));
        }
        "七对单钓" => {
            // 6 对 + 单张（7 种互异牌，跨门避免清一色）
            let mut pool: Vec<u8> = (0..27u8).collect();
            pool.shuffle(rng);
            let mut tiles = Vec::with_capacity(13);
            for (i, &k) in pool.iter().take(7).enumerate() {
                let copies = if i < 6 { 2 } else { 1 };
                for _ in 0..copies {
                    tiles.push(Tile(k));
                }
            }
            tiles.sort_unstable();
            return Some(tiles);
        }
        "三面听" => {
            // 五连形（如 23456）：2 面子 + 将 + 5 连张，听 3 种
            for _ in 0..2 {
                if !add_random_meld(rng, &others, &mut counts) {
                    return None;
                }
            }
            add_random_pair(rng, &others, &mut counts)?;
            let start = rng.gen_range(1..=3u8);
            for i in 0..5u8 {
                counts.add(Tile(base + start + i));
            }
        }
        _ => {
            // 七张四听形状（已由引擎校验）+ 2 组面子
            const TEMPLATES: [[u8; 7]; 10] = [
                [6, 7, 7, 7, 8, 8, 8],
                [6, 6, 7, 7, 8, 8, 8],
                [5, 6, 6, 6, 6, 7, 8],
                [5, 6, 6, 6, 6, 7, 7],
                [5, 6, 6, 6, 7, 7, 7],
                [0, 0, 0, 1, 1, 1, 2],
                [0, 0, 0, 1, 1, 2, 2],
                [0, 1, 2, 2, 2, 2, 3],
                [1, 1, 2, 2, 2, 2, 3],
                [1, 1, 1, 2, 2, 2, 3],
            ];
            let shape = TEMPLATES[rng.gen_range(0..TEMPLATES.len())];
            for &r in &shape {
                counts.add(Tile(base + r));
            }
            for _ in 0..2 {
                if !add_random_meld(rng, &others, &mut counts) {
                    return None;
                }
            }
        }
    }
    Some(expand_counts(&counts))
}

/// 出听口识别题：13 张听牌手牌，选出全部和牌张。
/// 按 seed 轮换 8 种典型听口形状（两面/双碰/嵌张/边张/单钓/七对单钓/三面/四面），
/// 用模板构造常见牌形，避免“为出题而出题”的畸形手牌。
pub fn generate_waits(seed: u64) -> WaitsQuestion {
    generate_waits_at(seed, Strength(4))
}

/// 强度版（兼容旧调用，使用默认规则预设）。
pub fn generate_waits_at(seed: u64, s: Strength) -> WaitsQuestion {
    generate_waits_at_with(seed, s, default_ruleset())
}

/// 强度版 + 指定规则预设：低强度只出基础五型（两面 / 双碰 / 嵌张 / 边张 / 单钓），
/// 高强度优先出多面听与七对单钓这类容易漏听的形状，第 7 档只出后三种。
pub fn generate_waits_at_with(seed: u64, s: Strength, rules: &RuleConfig) -> WaitsQuestion {
    let pool: &[&str] = if s.easy() {
        &WAIT_PATTERNS[0..5]
    } else if s.deep() {
        &WAIT_PATTERNS[5..]
    } else if s.hard() {
        &WAIT_PATTERNS[3..]
    } else {
        &WAIT_PATTERNS[..]
    };
    let want = pool[(seed % pool.len() as u64) as usize];
    for attempt in 0..200u64 {
        let mut rng = ChaCha8Rng::seed_from_u64(
            seed.wrapping_mul(7919)
                .wrapping_add(attempt)
                .wrapping_add(1),
        );
        let Some(tiles) = shaped_multi_wait(&mut rng, want) else {
            continue;
        };
        if let Some(q) = build_waits(&tiles, rules) {
            if q.pattern == want {
                return q;
            }
        }
    }
    // 兜底：随机听牌手牌，题型按实际形状标注
    for offset in 0..20000u64 {
        let tiles = sorted_first_tiles(mixed_seed(seed, offset + 200_000), 13);
        if let Some(q) = build_waits(&tiles, rules) {
            return q;
        }
    }
    let fallback: Vec<Tile> = WAITS_FALLBACK_TILES.iter().map(|&i| Tile(i)).collect();
    build_waits(&fallback, rules).expect("固定兜底听口题必须成立")
}

/// 听口识别判分：`chosen_mask` 为 27 位牌种位图（bit i = Tile(i)）。
pub fn grade_waits(q: &WaitsQuestion, chosen_mask: u32) -> WaitsFeedback {
    let chosen: Vec<Tile> = (0..SUITED_KINDS as u8)
        .filter(|&i| chosen_mask & (1u32 << i) != 0)
        .map(Tile)
        .collect();
    let wait_tiles: Vec<Tile> = q.waits.iter().map(|(t, _)| *t).collect();
    let missed: Vec<Tile> = wait_tiles
        .iter()
        .copied()
        .filter(|t| !chosen.contains(t))
        .collect();
    let extra: Vec<Tile> = chosen
        .iter()
        .copied()
        .filter(|t| !wait_tiles.contains(t))
        .collect();
    let correct = !chosen.is_empty() && missed.is_empty() && extra.is_empty();
    let wait_desc = q
        .waits
        .iter()
        .map(|(t, r)| format!("{}({}张)", t.label(), r))
        .collect::<Vec<_>>()
        .join("、");
    let labels = |ts: &[Tile]| ts.iter().map(|t| t.label()).collect::<Vec<_>>().join("、");
    let message = if correct {
        format!(
            "全对！这手牌听 {}（剩余张数已扣除自己手里的牌）。",
            wait_desc
        )
    } else if chosen.is_empty() {
        format!("先选至少一张和牌张。正确答案：{}。", wait_desc)
    } else if !extra.is_empty() {
        format!(
            "多选了 {} 张不成和的牌（{}）。正确答案：{}。",
            extra.len(),
            labels(&extra),
            wait_desc
        )
    } else {
        format!(
            "漏听了 {} 张（{}）。正确答案：{}。多面听记得把连形、对子、七对两条拆法都试一遍。",
            missed.len(),
            labels(&missed),
            wait_desc
        )
    };
    WaitsFeedback {
        correct,
        chosen,
        waits: q.waits.clone(),
        missed,
        extra,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_question_lists_all_winning_tiles() {
        for seed in 0..40u64 {
            let q = generate_waits(seed);
            assert_eq!(q.tiles.len(), 13);
            assert!(
                (1..=4).contains(&q.waits.len()),
                "seed={seed} 应出典型听口题"
            );
            // 按 seed 轮换 8 种典型听口形状，题型标签与形状一致
            let want = WAIT_PATTERNS[(seed % WAIT_PATTERNS.len() as u64) as usize];
            assert_eq!(q.pattern, want, "seed={seed} 题型标签应为 {want}");
            // 暴力枚举 27 种数牌：能和当且仅当在 waits 列表里（不漏不重）
            let mut expected: Vec<(Tile, u16)> = Vec::new();
            for kind in 0..SUITED_KINDS as u8 {
                let t = Tile(kind);
                let mut counts = TileCounts::of(&q.tiles);
                let have = counts.count(t);
                if have >= 4 {
                    continue;
                }
                counts.add(t);
                if !decompose_all(&HandView::from_concealed(counts)).is_empty() {
                    expected.push((t, 4 - have as u16));
                }
            }
            assert_eq!(
                q.waits, expected,
                "seed={seed} 和牌张必须与暴力枚举完全一致"
            );
            let mask: u32 = q.waits.iter().map(|(t, _)| 1u32 << t.0).sum();
            let fb = grade_waits(&q, mask);
            assert!(fb.correct, "{}", fb.message);
            let first_bit = 1u32 << (q.waits[0].0).0;
            let partial = mask & !first_bit;
            assert!(!grade_waits(&q, partial).correct);
            let decoy = (0..27u8)
                .find(|&i| mask & (1u32 << i) == 0)
                .map(|i| mask | (1u32 << i))
                .unwrap();
            assert!(!grade_waits(&q, decoy).correct);
            // 空选必须判错
            assert!(!grade_waits(&q, 0).correct);
        }
    }
}
