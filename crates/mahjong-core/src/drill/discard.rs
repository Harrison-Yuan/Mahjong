//! 快速下叫题：14 张手牌选弃牌，兼顾向听、进张、搭子质量与重叠。

use super::types::{DiscardCandidate, DiscardFeedback, DiscardQuestion};
use super::Strength;

use crate::decompose::decompose_all;
use crate::hand::HandView;
use crate::shanten;
use crate::tile::{Tile, TileCounts, KIND_COUNT};
use crate::ukeire;

use super::common::{compound_shape_notes, group_text, mixed_seed, sorted_first_tiles};

/// 出切牌题：常规效率题只出最优弃牌后 0~1 向听的手牌；
/// 「多搭取舍」题（约一半）要求块价值 ≥6、最优向听落在 2~4，且至少两个候选进张打平，
/// 这时胜负要看次级判据——留下的搭子质量与重叠等张。
pub fn generate_discard(seed: u64) -> DiscardQuestion {
    generate_discard_at(seed, Strength(4))
}

/// 强度版：低强度只出常规效率题；高强度优先出多搭取舍题；第 7 档只出多搭取舍题。
pub fn generate_discard_at(seed: u64, s: Strength) -> DiscardQuestion {
    if s.deep() {
        if let Some(q) = scan_discard(seed, true) {
            return q;
        }
        return fallback_discard(seed);
    }
    let order: [bool; 2] = if s.easy() {
        [false, true]
    } else if s.hard() {
        [true, false]
    } else if seed % 2 == 0 {
        [true, false]
    } else {
        [false, true]
    };
    for multi in order {
        if let Some(q) = scan_discard(seed, multi) {
            return q;
        }
    }
    fallback_discard(seed)
}

/// 单个弃牌的分块指标（质量分越高越好，重叠等张越低越好）。
#[derive(Clone, Copy, Debug)]
struct DiscardStats {
    tile: Tile,
    shanten: i8,
    ukeire: u16,
    quality: u16,
    reserve: u16,
    overlap: u8,
}

fn scan_discard(seed: u64, multi: bool) -> Option<DiscardQuestion> {
    for offset in 0..20000u64 {
        let tiles = sorted_first_tiles(mixed_seed(seed, offset), 14);
        let counts = TileCounts::of(&tiles);
        if !decompose_all(&HandView::from_concealed(counts)).is_empty() {
            continue; // 已和牌，不做弃牌题
        }
        let before = shanten::plan_blocks(&counts, 0);
        if multi && before.surplus < 1 {
            continue; // 拆不出第 6 块，不算多搭题
        }
        let visible = counts;
        let mut raw: Vec<DiscardStats> = Vec::new();
        for kind in 0..KIND_COUNT as u8 {
            let tile = Tile(kind);
            if counts.count(tile) == 0 {
                continue;
            }
            let mut after = counts;
            after.remove(tile);
            let after_hand = HandView::from_concealed(after);
            if after_hand.structural_tiles() != 13 {
                continue;
            }
            let s = shanten::shanten(&after, 0);
            let uk = ukeire::ukeire(&after_hand, &visible).total;
            let plan = shanten::plan_blocks(&after, 0);
            raw.push(DiscardStats {
                tile,
                shanten: s,
                ukeire: uk,
                quality: plan.quality,
                reserve: plan.reserve,
                overlap: plan.overlap,
            });
        }
        if raw.is_empty() {
            continue;
        }
        let best_shanten = raw.iter().map(|x| x.shanten).min().unwrap();
        let shanten_ok = if multi {
            (2..=4).contains(&best_shanten)
        } else {
            (0..=1).contains(&best_shanten)
        };
        if !shanten_ok {
            continue;
        }
        let best_ukeire = raw
            .iter()
            .filter(|x| x.shanten == best_shanten)
            .map(|x| x.ukeire)
            .max()
            .unwrap();
        // 同向听同进张的候选：多搭题靠搭子质量、富余块与重叠等张在这里分胜负
        let tied: Vec<DiscardStats> = raw
            .iter()
            .filter(|x| x.shanten == best_shanten && x.ukeire == best_ukeire)
            .copied()
            .collect();
        if multi && tied.len() < 2 {
            continue; // 进张没打平，考不到次级判据
        }
        let rank = |x: &DiscardStats| (x.quality, x.reserve, std::cmp::Reverse(x.overlap));
        let best_rank = tied.iter().map(rank).max().unwrap();
        if multi && tied.iter().map(rank).min().unwrap() == best_rank {
            continue; // 次级判据也全一样，没有可教的取舍点
        }
        let best_tiles: Vec<Tile> = tied
            .iter()
            .filter(|x| rank(x) == best_rank)
            .map(|x| x.tile)
            .collect();
        // 最佳弃牌保持清晰（1~2 张），且必须有可辨别的次优选项
        if best_tiles.is_empty() || best_tiles.len() > 2 {
            continue;
        }
        if !raw.iter().any(|x| !best_tiles.contains(&x.tile)) {
            continue;
        }
        let mut candidates: Vec<DiscardCandidate> = raw
            .into_iter()
            .map(|x| DiscardCandidate {
                tile: x.tile,
                shanten_after: x.shanten,
                ukeire_total: x.ukeire,
                quality: x.quality,
                reserve: x.reserve,
                overlap: x.overlap,
                is_best: best_tiles.contains(&x.tile),
            })
            .collect();
        candidates.sort_by(|a, b| {
            b.is_best
                .cmp(&a.is_best)
                .then(a.shanten_after.cmp(&b.shanten_after))
                .then(b.ukeire_total.cmp(&a.ukeire_total))
                .then(b.quality.cmp(&a.quality))
                .then(b.reserve.cmp(&a.reserve))
                .then(a.overlap.cmp(&b.overlap))
                .then(a.tile.cmp(&b.tile))
        });
        return Some(DiscardQuestion {
            tiles,
            best_shanten,
            block_count: before.count,
            pattern: if multi {
                "多搭取舍".into()
            } else {
                "常规效率".into()
            },
            candidates,
        });
    }
    None
}

fn fallback_discard(seed: u64) -> DiscardQuestion {
    // 极端兜底：不筛选直接出题
    let tiles = sorted_first_tiles(seed, 14);
    let counts = TileCounts::of(&tiles);
    let visible = counts;
    let before = shanten::plan_blocks(&counts, 0);
    let mut candidates: Vec<DiscardCandidate> = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        let tile = Tile(kind);
        if counts.count(tile) == 0 {
            continue;
        }
        let mut after = counts;
        after.remove(tile);
        let after_hand = HandView::from_concealed(after);
        let s = shanten::shanten(&after, 0);
        let uk = ukeire::ukeire(&after_hand, &visible).total;
        let plan = shanten::plan_blocks(&after, 0);
        candidates.push(DiscardCandidate {
            tile,
            shanten_after: s,
            ukeire_total: uk,
            quality: plan.quality,
            reserve: plan.reserve,
            overlap: plan.overlap,
            is_best: false,
        });
    }
    let best_shanten = candidates
        .iter()
        .map(|c| c.shanten_after)
        .min()
        .unwrap_or(8);
    let best_ukeire = candidates
        .iter()
        .filter(|c| c.shanten_after == best_shanten)
        .map(|c| c.ukeire_total)
        .max()
        .unwrap_or(0);
    for c in candidates.iter_mut() {
        c.is_best = c.shanten_after == best_shanten && c.ukeire_total == best_ukeire;
    }
    DiscardQuestion {
        tiles,
        best_shanten,
        block_count: before.count,
        pattern: "常规效率".into(),
        candidates,
    }
}

/// 打某张后「计入向听的保留块」清单（类型 + 牌），用于解释同向听同进张时的取舍。
/// 只按第一次出现删一张（对子打一张还剩一张），与判分口径一致。
fn kept_blocks(tiles: &[Tile], drop: Tile) -> Vec<(&'static str, Vec<Tile>)> {
    let Some(idx) = tiles.iter().position(|&t| t == drop) else {
        return Vec::new();
    };
    let after: Vec<Tile> = tiles
        .iter()
        .copied()
        .enumerate()
        .filter(|&(i, _)| i != idx)
        .map(|(_, t)| t)
        .collect();
    let plan = shanten::plan_blocks(&TileCounts::of(&after), 0);
    plan.blocks
        .iter()
        .filter(|b| b.kept)
        .map(|b| (b.kind, b.tiles.clone()))
        .collect()
}

/// 两种打法保留块的差异：各自独有的块（含类型与质量分），用来指认「差在哪一块」。
fn kept_block_gap(tiles: &[Tile], best: Tile, chosen: Tile) -> Option<(String, String)> {
    let a = kept_blocks(tiles, best);
    let b = kept_blocks(tiles, chosen);
    let fmt = |items: &[(&'static str, Vec<Tile>)]| -> String {
        items
            .iter()
            .map(|(kind, ts)| {
                format!(
                    "{} {}（{} 分）",
                    kind,
                    group_text(ts),
                    shanten::block_score(kind)
                )
            })
            .collect::<Vec<_>>()
            .join("、")
    };
    let only_a: Vec<_> = a.iter().filter(|x| !b.contains(*x)).cloned().collect();
    let only_b: Vec<_> = b.iter().filter(|x| !a.contains(*x)).cloned().collect();
    if only_a.is_empty() || only_b.is_empty() || only_a.len() > 2 || only_b.len() > 2 {
        return None;
    }
    Some((fmt(&only_a), fmt(&only_b)))
}

/// 弃牌题判分与解释。
pub fn grade_discard(q: &DiscardQuestion, chosen_tile: Tile) -> Option<DiscardFeedback> {
    let chosen = q.candidates.iter().find(|c| c.tile == chosen_tile)?.clone();
    let best_discards: Vec<Tile> = q
        .candidates
        .iter()
        .filter(|c| c.is_best)
        .map(|c| c.tile)
        .collect();
    let best_ukeire = q
        .candidates
        .iter()
        .filter(|c| c.is_best)
        .map(|c| c.ukeire_total)
        .max()
        .unwrap_or(0);
    let best_labels: String = best_discards
        .iter()
        .map(|t| t.label())
        .collect::<Vec<_>>()
        .join("、");
    let multi = q.pattern == "多搭取舍";
    let best_one = q.candidates.iter().find(|c| c.is_best).cloned();
    // 进张打平（同向听同枚数）时，多搭题的分差来自搭子质量与重叠等张
    let tie = best_one.as_ref().is_some_and(|b| {
        b.shanten_after == chosen.shanten_after && b.ukeire_total == chosen.ukeire_total
    });

    let (quality, correct, message) = if chosen.is_best {
        let msg = if multi {
            format!(
                "拆对了！打 {} 后仍是 {} 向听、有效牌 {} 张最多，保留五块的质量分 {}、还留着 {} 分的富余块、重叠等张只有 {} 种：该拆的正是那块最差的愚形。",
                chosen.tile.label(),
                chosen.shanten_after,
                chosen.ukeire_total,
                chosen.quality,
                chosen.reserve,
                chosen.overlap
            )
        } else if q.best_shanten == 0 {
            format!(
                "最佳选择！打 {} 后直接听牌，有效牌还剩 {} 张。",
                chosen.tile.label(),
                chosen.ukeire_total
            )
        } else {
            format!(
                "最佳选择！打 {} 后仍是 1 向听，有效牌 {} 张最多，离下叫最近。",
                chosen.tile.label(),
                chosen.ukeire_total
            )
        };
        ("best", true, msg)
    } else if chosen.shanten_after > q.best_shanten {
        let msg = format!(
            "打 {} 后变成 {} 向听，比最优打法慢了一步。应打 {}（打后 {} 向听，有效牌 {} 张）。",
            chosen.tile.label(),
            chosen.shanten_after,
            best_labels,
            q.best_shanten,
            best_ukeire
        );
        ("regress", false, msg)
    } else if multi && tie {
        let b = best_one.expect("多搭题必有最佳候选");
        let extra = q.block_count.saturating_sub(5);
        let msg = format!(
            "打 {} 与打 {} 同为 {} 向听、有效牌都是 {} 张，但这手牌能拆 {} 块、比五搭子多 {} 块：打 {} 保留五块质量分 {}（富余块 {} 分、重叠等张 {} 种），打 {} 只有 {} 分（富余块 {} 分、重叠 {} 种）。搭子过剩先拆最差的愚形，别拆掉还能两头等的富余块。",
            chosen.tile.label(),
            b.tile.label(),
            chosen.shanten_after,
            chosen.ukeire_total,
            q.block_count,
            extra,
            b.tile.label(),
            b.quality,
            b.reserve,
            b.overlap,
            chosen.tile.label(),
            chosen.quality,
            chosen.reserve,
            chosen.overlap,
        );
        ("same_shanten", false, msg)
    } else if tie {
        // 非多搭题也会打平：向听与进张都一样时，分差来自保留块质量，不能谎报「有效牌更少」
        let b = best_one.expect("打平必有最佳候选");
        // 先说清是哪一项次级判据分出胜负（与出题排序同序：质量分 → 富余块 → 重叠等张）
        let why = if b.quality != chosen.quality {
            format!("保留五块质量分 {} 比 {} 高", b.quality, chosen.quality)
        } else if b.reserve != chosen.reserve {
            format!(
                "还留有 {} 分的富余块当弹性（另一打法只留 {}）",
                b.reserve, chosen.reserve
            )
        } else {
            format!(
                "重叠等张只有 {} 种（另一打法 {} 种，同一张牌被两处等只算一副）",
                b.overlap, chosen.overlap
            )
        };
        let blocks = match kept_block_gap(&q.tiles, b.tile, chosen.tile) {
            Some((only_best, only_chosen)) => Some(format!(
                "打 {} 留下 {}，打 {} 留下 {}",
                b.tile.label(),
                only_best,
                chosen.tile.label(),
                only_chosen
            )),
            None => None,
        };
        let msg = match blocks {
            Some(gap) => format!(
                "打 {} 与打 {} 同为 {} 向听、有效牌都是 {} 张，快慢没差别，差别在留下的块：{}——{}。次级判据依次是保留块质量（面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1）、富余块弹性、重叠等张。更推荐打 {}。",
                chosen.tile.label(),
                b.tile.label(),
                chosen.shanten_after,
                chosen.ukeire_total,
                gap,
                why,
                best_labels
            ),
            None => format!(
                "打 {} 与打 {} 同为 {} 向听、有效牌都是 {} 张，快慢没差别，差别在{}。次级判据依次是保留块质量（面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1）、富余块弹性、重叠等张。更推荐打 {}。",
                chosen.tile.label(),
                b.tile.label(),
                chosen.shanten_after,
                chosen.ukeire_total,
                why,
                best_labels
            ),
        };
        ("same_shanten", false, msg)
    } else {
        let msg = format!(
            "打 {} 后同样保持 {} 向听，但有效牌只有 {} 张（最优 {} 张）。更推荐打 {}。",
            chosen.tile.label(),
            chosen.shanten_after,
            chosen.ukeire_total,
            best_ukeire,
            best_labels
        );
        ("same_shanten", false, msg)
    };

    // 多搭题给出题面 14 张的分块清单：哪五块计入向听、哪块是多余的富余块
    let mut block_plan = Vec::new();
    if multi {
        block_plan = shanten::plan_blocks(&TileCounts::of(&q.tiles), 0).describe();
    }

    Some(DiscardFeedback {
        quality,
        correct,
        message,
        chosen,
        best_discards,
        best_shanten: q.best_shanten,
        candidates: q.candidates.clone(),
        shape_notes: compound_shape_notes(&q.tiles),
        pattern: q.pattern.clone(),
        block_plan,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discard_question_is_valid_and_grading_works() {
        let mut multi_count = 0usize;
        let mut normal_count = 0usize;
        let mut tie_count = 0usize;
        for seed in 0..150u64 {
            let q = generate_discard(seed);
            assert_eq!(q.tiles.len(), 14);
            assert!(!q.candidates.is_empty());
            let multi = q.pattern == "多搭取舍";
            if multi {
                multi_count += 1;
                assert!(q.block_count >= 6, "seed={seed} 多搭题应能拆出 ≥6 块");
                assert!(
                    (2..=4).contains(&q.best_shanten),
                    "seed={seed} 多搭题应出 2~4 向听，实际 {}",
                    q.best_shanten
                );
            } else {
                normal_count += 1;
                assert!(
                    (0..=1).contains(&q.best_shanten),
                    "seed={seed} 常规题应只出可直接听牌或一向听的题"
                );
            }
            let best: Vec<_> = q.candidates.iter().filter(|c| c.is_best).collect();
            assert!(!best.is_empty() && best.len() <= 2);
            let b0 = best[0];
            let rank = |c: &DiscardCandidate| (c.quality, c.reserve, std::cmp::Reverse(c.overlap));
            for c in &q.candidates {
                if c.is_best {
                    assert_eq!(c.shanten_after, q.best_shanten);
                } else if c.shanten_after == q.best_shanten && c.ukeire_total == b0.ukeire_total {
                    assert!(
                        rank(c) < rank(b0),
                        "seed={seed} 进张打平的候选次级判据必须劣于最佳"
                    );
                } else {
                    assert!(
                        c.shanten_after > q.best_shanten || c.ukeire_total < b0.ukeire_total,
                        "seed={seed} 非最佳候选必须向听更慢或进张更少"
                    );
                }
            }
            let best_tile = b0.tile;
            let fb = grade_discard(&q, best_tile).unwrap();
            assert!(fb.correct && fb.quality == "best");
            assert_eq!(fb.pattern, q.pattern);
            if multi {
                assert!(fb.block_plan.iter().any(|l| l.contains("富余")));
                assert!(fb.message.contains("富余块"), "{}", fb.message);
            } else {
                assert!(fb.block_plan.is_empty());
            }
            // 优先挑「向听与进张都打平」的非最佳候选：那正是次级判据在分胜负的情形
            let worse = q
                .candidates
                .iter()
                .find(|c| {
                    !c.is_best
                        && c.shanten_after == q.best_shanten
                        && c.ukeire_total == b0.ukeire_total
                })
                .or_else(|| q.candidates.iter().find(|c| !c.is_best))
                .cloned();
            if let Some(worse) = worse {
                let fb_worse = grade_discard(&q, worse.tile).unwrap();
                assert!(!fb_worse.correct);
                let expected = if worse.shanten_after > q.best_shanten {
                    "regress"
                } else {
                    "same_shanten"
                };
                assert_eq!(fb_worse.quality, expected);
                assert!(!fb_worse.best_discards.is_empty());
                if worse.shanten_after == q.best_shanten && worse.ukeire_total == b0.ukeire_total {
                    // 打平时不许谎报「有效牌更少」，必须点出是哪条次级判据分出胜负
                    assert!(
                        !fb_worse.message.contains("但有效牌只有"),
                        "seed={seed} 进张相同却谎报枚数：{}",
                        fb_worse.message
                    );
                    assert!(
                        fb_worse.message.contains("质量分")
                            || fb_worse.message.contains("富余块")
                            || fb_worse.message.contains("重叠等张"),
                        "seed={seed} 打平却没讲次级判据：{}",
                        fb_worse.message
                    );
                    if multi {
                        assert!(
                            fb_worse.message.contains("比五搭子多"),
                            "多搭题进张打平时应讲清块数差：{}",
                            fb_worse.message
                        );
                    } else {
                        assert!(
                            fb_worse.message.contains("差别在"),
                            "常规题打平时应说明差别落在哪：{}",
                            fb_worse.message
                        );
                        tie_count += 1;
                    }
                }
            }
        }
        assert!(
            multi_count > 0 && normal_count > 0,
            "两种题型都应出现：常规 {normal_count}、多搭 {multi_count}"
        );
        assert!(
            tie_count > 0,
            "样本里没出现常规题进张打平的取舍，无法验证次级判据文案"
        );
    }
}
