//! 向听判断题：13 张手牌的向听档位，以及面子 / 搭子 / 将的拆解说明。

use super::types::{ShantenFeedback, ShantenQuestion};
use super::Strength;

use crate::shanten;
use crate::tile::{Tile, TileCounts};

use super::common::{compound_shape_notes, group_text, sorted_first_tiles};

/// 出向听判断题：优先选择标准型路线更优的手牌（七对更优的留给进阶）。
pub fn generate_shanten(seed: u64) -> ShantenQuestion {
    generate_shanten_at(seed, Strength(4))
}

/// 强度版：低强度只出标准型明显更优、且牌型较整齐的题；高强度允许七对竞争的歧义形。
pub fn generate_shanten_at(seed: u64, s: Strength) -> ShantenQuestion {
    let mut fallback: Option<ShantenQuestion> = None;
    for offset in 0..5000u64 {
        let tiles = sorted_first_tiles(seed.wrapping_add(offset), 13);
        let counts = TileCounts::of(&tiles);
        let standard = shanten::standard_breakdown(&counts, 0);
        let seven = shanten::shanten_seven_pairs(&counts, 0).unwrap_or(8);
        let question = ShantenQuestion {
            tiles: tiles.clone(),
            answer_bucket: standard.shanten.clamp(0, 4) as u8,
            answer_exact: standard.shanten,
            breakdown: standard,
        };
        if fallback.is_none() && standard.shanten >= 0 {
            fallback = Some(question.clone());
        }
        if standard.shanten < 0 {
            continue;
        }
        // 低强度：牌型要整齐（≤3 向听）且标准型明显更优，避免新手遇到歧义拆法
        if s.easy() {
            if standard.shanten <= seven && standard.shanten <= 3 {
                return question;
            }
            continue;
        }
        // 高强度：优先出「两条路线同样快」的题（标准型与七对并列，考取低与拆法选择）。
        // 并列时答案仍唯一，不会像七对更优那样和判分口径冲突。
        if s.hard() {
            if standard.shanten == seven {
                return question;
            }
            continue;
        }
        // 常规：只出标准型不劣于七对的手牌，避免新手解释歧义
        if standard.shanten <= seven {
            return question;
        }
    }
    fallback.unwrap_or_else(|| generate_shanten_at(seed, Strength(4)))
}

/// 把具体拆解拼成中文说明（面子 / 搭子 / 将牌 / 富余块 / 未用牌）。
/// 「富余块」= 形状合格但没进公式的搭子，必须写明为什么不算（块数已满 / 将牌只算一对），
/// 否则用户会以为八筒九筒这种边张根本不算搭子。用词与 `plan_blocks::describe` 的「富余」一致。
pub fn describe_decomposition(d: &shanten::StandardDecomposition) -> String {
    let melds = if d.melds.is_empty() {
        "无".to_string()
    } else {
        d.melds
            .iter()
            .map(|g| format!("{}（{}）", group_text(g), shanten::meld_label(g)))
            .collect::<Vec<_>>()
            .join("、")
    };
    let taatsu = if d.taatsu.is_empty() {
        "无".to_string()
    } else {
        d.taatsu
            .iter()
            .map(|g| format!("{}（{}）", group_text(g), shanten::taatsu_label(g)))
            .collect::<Vec<_>>()
            .join("、")
    };
    let pair = d
        .pair
        .as_ref()
        .map(|g| group_text(g))
        .unwrap_or_else(|| "无".to_string());
    let mut surplus_pool: Vec<Tile> = d.surplus.iter().flatten().copied().collect();
    let floats: Vec<Tile> = d
        .leftovers
        .iter()
        .filter(|t| match surplus_pool.iter().position(|&u| u == **t) {
            Some(i) => {
                surplus_pool.remove(i);
                false
            }
            None => true,
        })
        .copied()
        .collect();
    let leftovers = if floats.is_empty() {
        "无".to_string()
    } else {
        floats
            .iter()
            .map(|t| t.label())
            .collect::<Vec<_>>()
            .join("、")
    };
    let surplus = if d.surplus.is_empty() {
        String::new()
    } else {
        let groups = d
            .surplus
            .iter()
            .map(|g| {
                let waits = shanten::group_waits(g);
                let wait = if waits.is_empty() {
                    String::new()
                } else {
                    format!(
                        "，等{}",
                        waits
                            .iter()
                            .map(|t| t.label())
                            .collect::<Vec<_>>()
                            .join("／")
                    )
                };
                format!("{}（{}{}）", group_text(g), shanten::taatsu_label(g), wait)
            })
            .collect::<Vec<_>>()
            .join("、");
        let blocks = d.open_melds as usize + d.melds.len() + d.taatsu.len();
        let why = format!(
            "面子 + 搭子已算满 {} 块，和牌只要 4 组 + 1 将，第 {} 块起不再计入公式",
            blocks,
            blocks + 1
        );
        format!("；富余块：{}——{}", groups, why)
    };
    format!(
        "面子：{}；搭子：{}；将牌：{}{}；未用牌：{}",
        melds, taatsu, pair, surplus, leftovers
    )
}

/// 向听题判分与解释。
pub fn grade_shanten(q: &ShantenQuestion, chosen_bucket: u8) -> ShantenFeedback {
    let correct = chosen_bucket == q.answer_bucket;
    let b = &q.breakdown;
    let decomposition = shanten::standard_decomposition(&TileCounts::of(&q.tiles), 0);
    let shape_notes = compound_shape_notes(&q.tiles);
    let answer_label = if q.answer_exact >= 4 {
        format!("4+ 向听（实际 {} 向听）", q.answer_exact)
    } else if q.answer_exact == 0 {
        "听牌（0 向听）".to_string()
    } else {
        format!("{} 向听", q.answer_exact)
    };
    let message = format!(
        "{}：{}。拆解方法：{}。计算：面子 {} 组、搭子 {} 组、将牌 {} 对 → 向听 = 8 − 2×{} − {} − {} = {}。",
        if correct { "回答正确" } else { "回答不正确" },
        answer_label,
        describe_decomposition(&decomposition),
        b.melds,
        b.taatsu,
        b.pair,
        b.melds,
        b.taatsu,
        b.pair,
        q.answer_exact
    );
    ShantenFeedback {
        correct,
        answer_bucket: q.answer_bucket,
        answer_exact: q.answer_exact,
        breakdown: *b,
        decomposition,
        shape_notes,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shanten_question_is_valid_and_deterministic() {
        for seed in 0..100u64 {
            let q1 = generate_shanten(seed);
            let q2 = generate_shanten(seed);
            assert_eq!(q1.tiles, q2.tiles);
            assert_eq!(q1.tiles.len(), 13);
            let mut sorted = q1.tiles.clone();
            sorted.sort_unstable();
            assert_eq!(q1.tiles, sorted);
            let counts = TileCounts::of(&q1.tiles);
            let standard = shanten::shanten_standard(&counts, 0);
            let seven = shanten::shanten_seven_pairs(&counts, 0).unwrap_or(8);
            assert!(standard <= seven, "seed={seed} 应只出标准型不劣于七对的题");
            assert_eq!(q1.answer_exact, standard);
            assert_eq!(q1.answer_bucket as i8, standard.clamp(0, 4));
            let b = q1.breakdown;
            assert!(b.melds + b.taatsu <= 4);
            assert!(b.pair <= 1);
            // 公式一致性：8 - 2m - t - p == 向听
            assert_eq!(
                8 - 2 * b.melds as i8 - b.taatsu as i8 - b.pair as i8,
                q1.answer_exact
            );
            let fb = grade_shanten(&q1, q1.answer_bucket);
            assert!(fb.correct, "seed={seed} 正确答案应判对");
            assert!(fb.message.contains("拆解方法"));
            assert!(fb.message.contains("面子"));
            assert!(fb.message.contains("搭子"));
            assert!(fb.message.contains("将牌"));
            // 具体拆解与计数一致
            let d = &fb.decomposition;
            assert_eq!(
                d.melds.len() + d.open_melds as usize,
                fb.breakdown.melds as usize
            );
            assert_eq!(d.taatsu.len(), fb.breakdown.taatsu as usize);
            assert_eq!(u8::from(d.pair.is_some()), fb.breakdown.pair);
            let used: usize = d.melds.iter().map(|g| g.len()).sum::<usize>()
                + d.taatsu.iter().map(|g| g.len()).sum::<usize>()
                + d.pair.as_ref().map(|g| g.len()).unwrap_or(0)
                + d.leftovers.len();
            assert_eq!(used, 13, "拆解牌张应覆盖 13 张");
            let wrong = (q1.answer_bucket + 1) % 5;
            assert!(!grade_shanten(&q1, wrong).correct);
        }
    }

    #[test]
    fn decomposition_names_surplus_block_and_its_reason() {
        // 一二万 六七万 + 一四八九筒 + 幺鸡二三四五条：
        // 边张搭子被块数上限挤出去时，说明必须点出「富余块」和原因，不能只说它是浮牌
        let indices = [0u8, 1, 5, 6, 9, 12, 16, 17, 18, 19, 20, 21, 22];
        let tiles: Vec<Tile> = indices.iter().map(|&i| Tile(i)).collect();
        let d = shanten::standard_decomposition(&TileCounts::of(&tiles), 0);
        let text = describe_decomposition(&d);
        assert!(d.surplus.len() == 1, "{:?}", d.surplus);
        assert!(text.contains("富余块"), "{text}");
        assert!(text.contains("边张"), "{text}");
        assert!(text.contains("已算满 4 块"), "{text}");
        assert!(text.contains("第 5 块起不再计入公式"), "{text}");
        // 富余块占用的牌不能再出现在「未用牌」里，否则同一张牌两处出现
        let surplus_tiles: Vec<Tile> = d.surplus.iter().flatten().copied().collect();
        for part in text.split('；') {
            if part.starts_with("未用牌：") {
                for t in &surplus_tiles {
                    assert!(
                        !part.contains(&t.label()),
                        "{} 已列为富余块，不该再算浮牌：{text}",
                        t.label()
                    );
                }
            }
        }
    }
}
