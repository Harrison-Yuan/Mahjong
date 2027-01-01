//! 数进张题：指定弃牌后的有效牌枚数。

use super::types::{UkeireFeedback, UkeireQuestion};
use super::Strength;

use crate::decompose::decompose_all;
use crate::hand::HandView;
use crate::shanten;
use crate::tile::{Tile, TileCounts, KIND_COUNT};
use crate::ukeire;

use super::common::{compound_shape_notes, mixed_seed, numeric_options, sorted_first_tiles};

/// 对一手 14 张牌构造数进张题：只接受「最优弃牌后恰好 1 向听、有效牌 ≥2 种」的手牌。
/// `require_contrast` 要求存在同向听但进张更少的对照弃牌，避免题面无区分度。
fn build_ukeire(tiles: &[Tile], require_contrast: bool) -> Option<UkeireQuestion> {
    if tiles.len() != 14 {
        return None;
    }
    let counts = TileCounts::of(tiles);
    if !decompose_all(&HandView::from_concealed(counts)).is_empty() {
        return None; // 已和牌，不做弃牌题
    }
    let visible = counts;
    let mut rows: Vec<(Tile, i8, ukeire::Ukeire)> = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        let tile = Tile(kind);
        if counts.count(tile) == 0 {
            continue;
        }
        let mut after = counts;
        after.remove(tile);
        let hand_after = HandView::from_concealed(after);
        if hand_after.structural_tiles() != 13 {
            continue;
        }
        let s = shanten::shanten(&after, 0);
        let uk = ukeire::ukeire(&hand_after, &visible);
        rows.push((tile, s, uk));
    }
    if rows.is_empty() {
        return None;
    }
    let best_shanten = rows.iter().map(|r| r.1).min().unwrap();
    // 只出 1 向听：进张而不是直接和牌张
    if best_shanten != 1 {
        return None;
    }
    let best_total = rows
        .iter()
        .filter(|r| r.1 == best_shanten)
        .map(|r| r.2.total)
        .max()
        .unwrap();
    if best_total == 0 || best_total > 20 {
        return None;
    }
    if require_contrast {
        // 必须有同向听的对照弃牌，且最优比对照多 ≥2 张进张，答案才不含糊
        let max_other = rows
            .iter()
            .filter(|r| r.1 == best_shanten && r.2.total != best_total)
            .map(|r| r.2.total)
            .max();
        match max_other {
            Some(other) if best_total >= other + 2 => {}
            _ => return None,
        }
    }
    let best_discards: Vec<Tile> = rows
        .iter()
        .filter(|r| r.1 == best_shanten && r.2.total == best_total)
        .map(|r| r.0)
        .collect();
    let best_idx = rows
        .iter()
        .position(|r| r.1 == best_shanten && r.2.total == best_total)?;
    let discard = rows[best_idx].0;
    // 只出标准型路线清晰的题：打后七对不少于 2 向听，避免标准/七对双路线歧义
    let mut after_counts = counts;
    after_counts.remove(discard);
    if shanten::shanten_seven_pairs(&after_counts, 0).unwrap_or(8) < 2 {
        return None;
    }
    let effective: Vec<(Tile, u16)> = rows[best_idx]
        .2
        .tiles
        .iter()
        .map(|t| (t.tile, t.remaining as u16))
        .collect();
    if effective.len() < 2 {
        return None; // 只出多面进张，避免单张孤搭
    }
    // 明细必须自洽：不重（牌种互异）、不漏（求和等于总数）、无 0 张项
    if effective.iter().any(|&(_, r)| r == 0) {
        return None;
    }
    let mut kinds: Vec<u8> = effective.iter().map(|(t, _)| t.0).collect();
    kinds.sort_unstable();
    kinds.dedup();
    if kinds.len() != effective.len() {
        return None;
    }
    if effective.iter().map(|(_, r)| *r).sum::<u16>() != best_total {
        return None;
    }
    // 题型标签：按牌形与进张总量分类
    let pattern = if !compound_shape_notes(tiles).is_empty() {
        "复合形取舍".to_string()
    } else if best_total >= 8 {
        "好形一向听（两面进张）".to_string()
    } else if best_total >= 5 {
        "普通一向听".to_string()
    } else {
        "愚形一向听（嵌张/边张）".to_string()
    };
    let options = numeric_options(best_total as u32, &[2, 4, -2, 1, -1, 3], 4)
        .into_iter()
        .map(|v| v as u16)
        .collect();
    Some(UkeireQuestion {
        tiles: tiles.to_vec(),
        discard,
        shanten_after: best_shanten,
        answer_total: best_total,
        effective,
        options,
        best_discards,
        pattern,
    })
}

/// 进张题固定兜底手牌：123m 456m 789m + 23p + 5p + 5s + 9s（打 9s 后 1 向听）。
const UKEIRE_FALLBACK_TILES: [u8; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 22, 26];

/// 出数进张题：指定最优弃牌，问打完后还剩多少张有效牌。
pub fn generate_ukeire(seed: u64) -> UkeireQuestion {
    generate_ukeire_at(seed, Strength(4))
}

/// 强度版：低强度只出两面好形与普通一向听；高强度优先出复合形取舍与愚形；
/// 第 7 档只接受「复合形取舍」，搜不到才落固定兜底题。
pub fn generate_ukeire_at(seed: u64, s: Strength) -> UkeireQuestion {
    let accepts = |q: &UkeireQuestion| -> bool {
        if s.easy() {
            q.pattern == "好形一向听（两面进张）" || q.pattern == "普通一向听"
        } else if s.deep() {
            q.pattern == "复合形取舍"
        } else if s.hard() {
            q.pattern == "复合形取舍" || q.pattern == "愚形一向听（嵌张/边张）"
        } else {
            true
        }
    };
    // 两轮放宽：先按强度筛，筛不到再退回不限强度，保证一定出得了题（第 7 档不放宽）
    let rounds: [(bool, bool); 4] = [(true, true), (true, false), (false, true), (false, false)];
    for (require_contrast, strict) in rounds {
        if s.deep() && !strict {
            continue;
        }
        for offset in 0..20000u64 {
            let salt = if strict { 0 } else { 100_000 };
            let tiles = sorted_first_tiles(mixed_seed(seed, offset + salt), 14);
            if let Some(q) = build_ukeire(&tiles, require_contrast) {
                if strict && !accepts(&q) {
                    continue;
                }
                return q;
            }
        }
    }
    let fallback: Vec<Tile> = UKEIRE_FALLBACK_TILES.iter().map(|&i| Tile(i)).collect();
    build_ukeire(&fallback, false).expect("固定兜底进张题必须成立")
}

/// 数进张判分：选对总数即对，并列出每张有效牌与剩余枚数。
pub fn grade_ukeire(q: &UkeireQuestion, chosen: u16) -> UkeireFeedback {
    let correct = chosen == q.answer_total;
    let detail = q
        .effective
        .iter()
        .map(|(t, r)| format!("{}{}张", t.label(), r))
        .collect::<Vec<_>>()
        .join("、");
    let best_labels = q
        .best_discards
        .iter()
        .map(|t| t.label())
        .collect::<Vec<_>>()
        .join("、");
    let message = if correct {
        format!(
            "正确！打 {} 后还剩 {} 张有效牌：{}。",
            q.discard.label(),
            q.answer_total,
            detail
        )
    } else {
        format!(
            "打 {} 后实际有 {} 张有效牌（你选了 {} 张）：{}。算法：逐张试摸，看哪些牌能让向听从 {} 向听降到 0 向听；剩余枚数 = 4 − 已见张数（含自己手里和刚打出的这张）。同样最优的弃牌：{}。",
            q.discard.label(),
            q.answer_total,
            chosen,
            detail,
            q.shanten_after,
            best_labels
        )
    };
    UkeireFeedback {
        correct,
        chosen,
        answer_total: q.answer_total,
        effective: q.effective.clone(),
        best_discards: q.best_discards.clone(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ukeire_question_is_valid_and_grading_works() {
        let mut seen = std::collections::HashSet::new();
        for seed in 0..40u64 {
            let q = generate_ukeire(seed);
            assert_eq!(q.tiles.len(), 14);
            assert!(q.tiles.contains(&q.discard));
            assert_eq!(q.options.len(), 4);
            assert!(q.options.contains(&q.answer_total));
            assert!(q.answer_total > 0);
            assert!(q.effective.len() >= 2, "seed={seed} 应出多面进张");
            let sum: u16 = q.effective.iter().map(|(_, r)| *r).sum();
            assert_eq!(sum, q.answer_total, "有效牌明细求和应等于总数");
            assert!(!q.pattern.is_empty(), "seed={seed} 必须有题型标签");
            // 题干自洽：打掉 discard 后恰好 1 向听
            let mut after = TileCounts::of(&q.tiles);
            after.remove(q.discard);
            assert_eq!(
                shanten::shanten(&after, 0),
                1,
                "seed={seed} 打后应为 1 向听"
            );
            assert_eq!(q.shanten_after, 1);
            // 质量：标准型路线清晰（七对不少于 2 向听）
            assert!(
                shanten::shanten_seven_pairs(&after, 0).unwrap_or(8) >= 2,
                "seed={seed} 不应是七对/标准双路线歧义题"
            );
            // 质量：最优弃牌比同向听次优弃牌多 ≥2 张进张（答案明确）
            let counts = TileCounts::of(&q.tiles);
            let mut other_best: Option<u16> = None;
            for kind in 0..KIND_COUNT as u8 {
                let t = Tile(kind);
                if counts.count(t) == 0 || t == q.discard {
                    continue;
                }
                let mut c = counts;
                c.remove(t);
                if shanten::shanten(&c, 0) == 1 {
                    let uk = ukeire::ukeire(&HandView::from_concealed(c), &counts).total;
                    if uk != q.answer_total {
                        other_best = Some(other_best.map_or(uk, |b| b.max(uk)));
                    }
                }
            }
            if let Some(other) = other_best {
                assert!(
                    q.answer_total >= other + 2,
                    "seed={seed} 最优 {} 张应领先次优 {} 张 ≥2",
                    q.answer_total,
                    other
                );
            }
            // 暴力枚举：有效牌明细必须不漏（全部降低向听的牌）不重（牌种互异）
            let visible = TileCounts::of(&q.tiles);
            let mut expected: Vec<(Tile, u16)> = Vec::new();
            for kind in 0..KIND_COUNT as u8 {
                let t = Tile(kind);
                let remaining = 4u16 - visible.count(t) as u16;
                if remaining == 0 {
                    continue;
                }
                let mut next = after;
                next.add(t);
                if shanten::shanten(&next, 0) < 1 {
                    expected.push((t, remaining));
                }
            }
            let mut got = q.effective.clone();
            got.sort_unstable_by_key(|(t, _)| t.0);
            expected.sort_unstable_by_key(|(t, _)| t.0);
            assert_eq!(got, expected, "seed={seed} 有效牌明细必须与暴力枚举一致");
            // 选项不重
            let mut sorted = q.options.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), 4);
            assert!(grade_ukeire(&q, q.answer_total).correct);
            let wrong = q
                .options
                .iter()
                .copied()
                .find(|v| *v != q.answer_total)
                .unwrap();
            let fb = grade_ukeire(&q, wrong);
            assert!(!fb.correct);
            assert!(fb.message.contains("有效牌"));
            if seed < 10 {
                assert!(seen.insert(q.tiles.clone()), "相邻 seed 出题不应重复");
            }
        }
    }
}
