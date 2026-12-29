//! 新手专项练习出题与判分：
//! - 向听判断：13 张随机手牌，选择向听数，反馈给出 (面子, 搭子, 将) 公式拆解；
//! - 快速下叫：14 张手牌，选择要打出的牌，反馈是否保持最快向听 + 最大进张，并列出全部候选。

use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::advisor;
use crate::decompose::decompose_all;
use crate::fan::WinFlags;
use crate::hand::HandView;
use crate::rules::{default_ruleset, RuleConfig};
use crate::route;
use crate::shanten::{self, StandardBreakdown};
use crate::tile::{Tile, TileCounts, KIND_COUNT};
use crate::ukeire;
use crate::wall::shuffled_wall;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrillKind {
    /// 看向听数
    Shanten,
    /// 快速下叫：选择最优弃牌
    Discard,
    /// 做牌路线：选择目标牌型
    Route,
}

#[derive(Clone, Debug)]
pub struct ShantenQuestion {
    /// 13 张手牌（已排序）
    pub tiles: Vec<Tile>,
    /// 0..=4（4 表示 4 向听及以上）
    pub answer_bucket: u8,
    /// 精确向听数
    pub answer_exact: i8,
    pub breakdown: StandardBreakdown,
}

#[derive(Clone, Debug)]
pub struct DiscardCandidate {
    pub tile: Tile,
    pub shanten_after: i8,
    pub ukeire_total: u16,
    pub is_best: bool,
}

#[derive(Clone, Debug)]
pub struct DiscardQuestion {
    /// 14 张手牌（已排序）
    pub tiles: Vec<Tile>,
    /// 最优弃牌后的向听（0 = 直接听牌，1 = 一向听）
    pub best_shanten: i8,
    /// 全部可打牌候选（已按优到劣排序）
    pub candidates: Vec<DiscardCandidate>,
}

/// 做牌目标路线与量化口径统一由 `route` 模块提供（单一实现）。
pub use crate::route::{RouteKind, RouteOption};

#[derive(Clone, Debug)]
pub struct RouteQuestion {
    /// 13 张手牌
    pub tiles: Vec<Tile>,
    pub best_shanten: i8,
    /// 目标牌型：不劣化最快向听里番值最高的路线
    pub target: RouteKind,
    /// 打法建议：只有实测溢价为正才建议为大牌改做，否则按最快向听打
    pub action: RouteKind,
    pub options: Vec<RouteOption>,
}

#[derive(Clone, Debug)]
pub struct RouteFeedback {
    pub correct: bool,
    pub chosen: RouteKind,
    pub target: RouteKind,
    pub action: RouteKind,
    pub best_shanten: i8,
    pub message: String,
    pub options: Vec<RouteOption>,
}

#[derive(Clone, Debug)]
pub enum Drill {
    Shanten(ShantenQuestion),
    Discard(DiscardQuestion),
    Route(RouteQuestion),
}

#[derive(Clone, Debug)]
pub struct ShantenFeedback {
    pub correct: bool,
    pub answer_bucket: u8,
    pub answer_exact: i8,
    pub breakdown: StandardBreakdown,
    /// 具体拆解：哪些是面子 / 搭子 / 将牌 / 未用牌
    pub decomposition: shanten::StandardDecomposition,
    /// 复合形取舍提示（如 245 为什么按 45 两面 + 未用 2，而不是 24 嵌张 + 未用 5）
    pub shape_notes: Vec<String>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct DiscardFeedback {
    /// "best" | "same_shanten" | "regress"
    pub quality: &'static str,
    pub correct: bool,
    pub message: String,
    pub chosen: DiscardCandidate,
    pub best_discards: Vec<Tile>,
    pub best_shanten: i8,
    pub candidates: Vec<DiscardCandidate>,
    /// 当前 14 张里的复合形与保留建议（拆哪张会损失形状）
    pub shape_notes: Vec<String>,
}

/// 按题型与 seed 生成一道题（同 seed 必然同一题）。
pub fn generate(kind: DrillKind, seed: u64) -> Drill {
    match kind {
        DrillKind::Shanten => Drill::Shanten(generate_shanten(seed)),
        DrillKind::Discard => Drill::Discard(generate_discard(seed)),
        DrillKind::Route => Drill::Route(generate_route(seed)),
    }
}

/// 评估 13 张手牌的四条路线（不展示给答题前的用户）。
fn evaluate_route(tiles: &[Tile], rules: &RuleConfig) -> (i8, Vec<RouteOption>, route::RouteAdvice) {
    let hand = HandView::from_concealed(TileCounts::of(tiles));
    let analysis = advisor::analyze(&hand, WinFlags::default(), rules);
    // 起手题没有牌桌信息：无豆、牌墙按满墙折算（与标定口径一致）
    let ctx = route::RouteContext::default();
    let (options, advice) = route::plan(
        &hand,
        &hand.visible_counts(),
        &analysis,
        rules,
        &ctx,
    );
    (analysis.shanten.best, options, advice)
}

fn make_qidui(rng: &mut ChaCha8Rng) -> Vec<Tile> {
    let pairs = if rng.gen_bool(0.5) { 6 } else { 5 };
    let mut kinds: Vec<u8> = (0..KIND_COUNT as u8).collect();
    kinds.shuffle(rng);
    let mut tiles = Vec::with_capacity(13);
    for &k in kinds.iter().take(pairs) {
        tiles.push(Tile(k));
        tiles.push(Tile(k));
    }
    for &k in kinds.iter().skip(pairs).take(13 - pairs * 2) {
        tiles.push(Tile(k));
    }
    tiles.sort_unstable();
    tiles
}

fn make_daduizi(rng: &mut ChaCha8Rng) -> Vec<Tile> {
    // 3 刻 + 1 对 + 2 孤张 = 13 张
    let mut kinds: Vec<u8> = (0..KIND_COUNT as u8).collect();
    kinds.shuffle(rng);
    let mut tiles = Vec::with_capacity(13);
    for &k in &kinds[0..3] {
        for _ in 0..3 {
            tiles.push(Tile(k));
        }
    }
    for _ in 0..2 {
        tiles.push(Tile(kinds[3]));
    }
    for &k in &kinds[4..6] {
        tiles.push(Tile(k));
    }
    tiles.sort_unstable();
    tiles
}

fn make_qingyise(rng: &mut ChaCha8Rng) -> Vec<Tile> {
    let suit = rng.gen_range(0..3u8);
    let mut pool: Vec<Tile> = (0..9u8)
        .flat_map(|r| std::iter::repeat(Tile(suit * 9 + r)).take(4))
        .collect();
    pool.shuffle(rng);
    let mut tiles: Vec<Tile> = pool.into_iter().take(13).collect();
    tiles.sort_unstable();
    tiles
}

/// 出做牌路线题：按 seed 轮换目标路线，保证每种路线都能练到。
pub fn generate_route(seed: u64) -> RouteQuestion {
    let rules = default_ruleset();
    let want = RouteKind::ALL[(seed % 4) as usize];
    for offset in 0..40000u64 {
        let variant = seed.wrapping_add(offset.wrapping_mul(7919));
        let mut rng = ChaCha8Rng::seed_from_u64(variant);
        let tiles = match want {
            RouteKind::PingHu => sorted_first_tiles(variant, 13),
            RouteKind::QiDui => make_qidui(&mut rng),
            RouteKind::DaDuiZi => make_daduizi(&mut rng),
            RouteKind::QingYiSe => make_qingyise(&mut rng),
        };
        let (best, options, advice) = evaluate_route(&tiles, &rules);
        if advice.ambiguous || advice.target != want {
            continue;
        }
        // 平胡题避免初始已是 0 向听（太简单）
        if want == RouteKind::PingHu && best <= 0 {
            continue;
        }
        return RouteQuestion {
            tiles,
            best_shanten: best,
            target: advice.target,
            action: advice.action,
            options,
        };
    }
    // 兜底：随机手牌
    let tiles = sorted_first_tiles(seed, 13);
    let (best, options, advice) = evaluate_route(&tiles, &rules);
    RouteQuestion {
        tiles,
        best_shanten: best,
        target: advice.target,
        action: advice.action,
        options,
    }
}

/// 做牌路线判分与讲解：答案是被瞄准的牌型，同时讲清「目标牌型」与「要不要改做」的区别。
pub fn grade_route(q: &RouteQuestion, chosen: RouteKind) -> RouteFeedback {
    let correct = chosen == q.target;
    let opt = |r: RouteKind| -> &RouteOption {
        q.options.iter().find(|o| o.route == r).expect("route option exists")
    };
    let t = opt(q.target);
    let c = opt(chosen);

    let detail = |o: &RouteOption| -> String {
        if !o.available {
            format!("{}：不成立", o.route.label())
        } else {
            format!(
                "{}：{} 番，专用 {} 向听，承诺溢价 {:+.1} 分/局",
                o.route.label(),
                o.value,
                o.distance,
                o.edge
            )
        }
    };
    let rec_reason = if q.target == RouteKind::PingHu {
        format!(
            "没有大牌路线能在不慢于最快向听（{} 向听）的前提下增值，应走平胡速攻。",
            q.best_shanten
        )
    } else if q.action == q.target {
        format!(
            "{} 只需 {} 向听（最快向听为 {}），{} 番，且实测承诺做它每局净赚 {:.1} 分，可以改做。",
            t.route.label(),
            t.distance,
            q.best_shanten,
            t.value,
            t.edge
        )
    } else {
        format!(
            "{} 只需 {} 向听（最快向听为 {}），确实该瞄准它；但目标不等于改做——实测锁死该路线每局要亏 {:.1} 分，而顺其自然已有 {}% 出现率，所以仍按最快向听打、不必拒绝碰牌。",
            t.route.label(),
            t.distance,
            q.best_shanten,
            t.edge.abs(),
            t.natural_pct
        )
    };
    let message = if correct {
        format!("回答正确！应瞄准「{}」。{}", q.target.label(), rec_reason)
    } else {
        let chosen_note = if !c.available {
            "该路线在这手牌中不成立".to_string()
        } else if c.distance > q.best_shanten {
            format!(
                "该路线需要 {} 向听，比最快路线（{} 向听）慢 {} 步",
                c.distance,
                q.best_shanten,
                c.distance - q.best_shanten
            )
        } else if c.edge < route::COMMIT_MARGIN && c.route != RouteKind::PingHu {
            format!(
                "该路线虽只 {} 向听，但顺其自然已有 {}% 出现率，锁死它每局要亏 {:.1} 分",
                c.distance,
                c.natural_pct,
                c.edge.abs()
            )
        } else {
            format!("该路线 {} 番，低于推荐路线的 {} 番", c.value, t.value)
        };
        format!(
            "应瞄准「{}」（{}）。你选择了「{}」：{}。{}",
            q.target.label(),
            detail(t),
            chosen.label(),
            chosen_note,
            rec_reason
        )
    };
    RouteFeedback {
        correct,
        chosen,
        target: q.target,
        action: q.action,
        best_shanten: q.best_shanten,
        message,
        options: q.options.clone(),
    }
}

fn sorted_first_tiles(seed: u64, n: usize) -> Vec<Tile> {
    let wall = shuffled_wall(seed);
    let mut tiles: Vec<Tile> = wall[..n].to_vec();
    tiles.sort_unstable();
    tiles
}

/// 出向听判断题：优先选择标准型路线更优的手牌（七对更优的留给进阶）。
pub fn generate_shanten(seed: u64) -> ShantenQuestion {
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
        // 只出标准型不劣于七对的手牌，避免新手解释歧义
        if standard.shanten >= 0 && standard.shanten <= seven {
            return question;
        }
    }
    fallback.unwrap_or_else(|| {
        let tiles = sorted_first_tiles(seed, 13);
        let counts = TileCounts::of(&tiles);
        let standard = shanten::standard_breakdown(&counts, 0);
        ShantenQuestion {
            tiles,
            answer_bucket: standard.shanten.clamp(0, 4) as u8,
            answer_exact: standard.shanten,
            breakdown: standard,
        }
    })
}

/// 出快速下叫题：只出最优弃牌后为 0 向听（直接听牌）或 1 向听的手牌。
pub fn generate_discard(seed: u64) -> DiscardQuestion {
    for offset in 0..20000u64 {
        let tiles = sorted_first_tiles(seed.wrapping_add(offset), 14);
        let counts = TileCounts::of(&tiles);
        if !decompose_all(&HandView::from_concealed(counts)).is_empty() {
            continue; // 已和牌，不做弃牌题
        }
        let visible = counts;
        let mut raw: Vec<(Tile, i8, u16)> = Vec::new();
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
            raw.push((tile, s, uk));
        }
        if raw.is_empty() {
            continue;
        }
        let best_shanten = raw.iter().map(|x| x.1).min().unwrap();
        if !(0..=1).contains(&best_shanten) {
            continue;
        }
        let best_ukeire = raw
            .iter()
            .filter(|x| x.1 == best_shanten)
            .map(|x| x.2)
            .max()
            .unwrap();
        let best_tiles: Vec<Tile> = raw
            .iter()
            .filter(|x| x.1 == best_shanten && x.2 == best_ukeire)
            .map(|x| x.0)
            .collect();
        // 最佳弃牌保持清晰（1~2 张），且必须有可辨别的次优选项
        if best_tiles.is_empty() || best_tiles.len() > 2 {
            continue;
        }
        if !raw
            .iter()
            .any(|x| !(x.1 == best_shanten && x.2 == best_ukeire))
        {
            continue;
        }
        let mut candidates: Vec<DiscardCandidate> = raw
            .into_iter()
            .map(|(tile, shanten_after, ukeire_total)| DiscardCandidate {
                tile,
                shanten_after,
                ukeire_total,
                is_best: shanten_after == best_shanten && ukeire_total == best_ukeire,
            })
            .collect();
        candidates.sort_by(|a, b| {
            b.is_best
                .cmp(&a.is_best)
                .then(a.shanten_after.cmp(&b.shanten_after))
                .then(b.ukeire_total.cmp(&a.ukeire_total))
                .then(a.tile.cmp(&b.tile))
        });
        return DiscardQuestion {
            tiles,
            best_shanten,
            candidates,
        };
    }
    // 极端兜底：不筛选直接出题
    let tiles = sorted_first_tiles(seed, 14);
    let counts = TileCounts::of(&tiles);
    let visible = counts;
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
        candidates.push(DiscardCandidate {
            tile,
            shanten_after: s,
            ukeire_total: uk,
            is_best: false,
        });
    }
    let best_shanten = candidates.iter().map(|c| c.shanten_after).min().unwrap_or(8);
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
        candidates,
    }
}

fn group_text(tiles: &[Tile]) -> String {
    tiles
        .iter()
        .map(|t| t.label())
        .collect::<Vec<_>>()
        .join("")
}

/// 把具体拆解拼成中文说明（面子 / 搭子 / 将牌 / 未用牌）。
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
    let leftovers = if d.leftovers.is_empty() {
        "无".to_string()
    } else {
        d.leftovers
            .iter()
            .map(|t| t.label())
            .collect::<Vec<_>>()
            .join("、")
    };
    format!(
        "面子：{}；搭子：{}；将牌：{}；未用牌：{}",
        melds, taatsu, pair, leftovers
    )
}

/// 复合形提示：识别整手牌里的同花色局部复合形，给出拆法、进张与取舍说明。
pub fn compound_shape_notes(tiles: &[Tile]) -> Vec<String> {
    crate::shape::detect_hand_shapes(tiles)
        .into_iter()
        .map(|g| g.note)
        .collect()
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

/// 弃牌题判分与解释。
pub fn grade_discard(q: &DiscardQuestion, chosen_tile: Tile) -> Option<DiscardFeedback> {
    let chosen = q
        .candidates
        .iter()
        .find(|c| c.tile == chosen_tile)?
        .clone();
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

    let (quality, correct, message) = if chosen.is_best {
        let msg = if q.best_shanten == 0 {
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

    Some(DiscardFeedback {
        quality,
        correct,
        message,
        chosen,
        best_discards,
        best_shanten: q.best_shanten,
        candidates: q.candidates.clone(),
        shape_notes: compound_shape_notes(&q.tiles),
    })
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
        assert!(note.contains("一万") && note.contains("四万") && note.contains("七万"), "{note}");
        assert!(note.contains("11 张"), "{note}");
    }

    #[test]
    fn route_question_generates_all_targets_and_grades() {
        // 轮换目标：seed % 4 覆盖四条路线
        let mut seen = [0u32; 4];
        for seed in 0..40u64 {
            let q = generate_route(seed);
            assert_eq!(q.tiles.len(), 13);
            assert_eq!(q.options.len(), 4);
            let counts = TileCounts::of(&q.tiles);
            let hand = HandView::from_concealed(counts);
            let analysis = advisor::analyze(&hand, WinFlags::default(), default_ruleset());
            assert_eq!(q.best_shanten, analysis.shanten.best);
            let rec_idx = RouteKind::ALL.iter().position(|r| *r == q.target).unwrap();
            assert_eq!(rec_idx, (seed % 4) as usize, "seed={seed} 应命中目标路线");
            seen[rec_idx] += 1;
            // 目标路线必须成立且不慢于最快向听；改做与否由实测溢价决定
            let rec_opt = q.options.iter().find(|o| o.route == q.target).unwrap();
            assert!(rec_opt.available);
            if q.target != RouteKind::PingHu {
                assert!(rec_opt.distance <= q.best_shanten);
                assert!(rec_opt.value > 1);
                if rec_opt.distance <= 0 || rec_opt.edge >= route::COMMIT_MARGIN {
                    // 已听该牌型（改做零成本）或实测有正溢价才建议锁死
                    assert_eq!(q.action, q.target, "{:?}", q.options);
                } else {
                    assert_eq!(q.action, RouteKind::PingHu, "{:?}", q.options);
                }
            } else {
                assert_eq!(q.action, RouteKind::PingHu, "{:?}", q.options);
            }
            let fb = grade_route(&q, q.target);
            assert!(fb.correct);
            assert!(fb.message.contains("应瞄准"), "{}", fb.message);
            let other = RouteKind::ALL[(rec_idx + 1) % 4];
            let fb_wrong = grade_route(&q, other);
            assert!(!fb_wrong.correct || other == q.target);
        }
        assert!(seen.iter().all(|&c| c > 0), "四条路线都应能出题: {:?}", seen);
    }

    #[test]
    fn route_feedback_explains_target_versus_commit() {
        // 5 对半的牌：目标是七对，但讲解必须说明「不必为它锁死牌型」
        for seed in 0..60u64 {
            let q = generate_route(seed * 4 + 1);
            if q.target != RouteKind::QiDui || q.action == q.target {
                continue;
            }
            let fb = grade_route(&q, RouteKind::QiDui);
            assert!(fb.message.contains("目标不等于改做"), "{}", fb.message);
            assert!(fb.message.contains("出现率"), "{}", fb.message);
            return;
        }
        panic!("未找到「目标七对但不建议改做」的样本手牌");
    }

    #[test]
    fn discard_question_is_valid_and_grading_works() {
        for seed in 0..150u64 {
            let q = generate_discard(seed);
            assert_eq!(q.tiles.len(), 14);
            assert!(!q.candidates.is_empty());
            assert!(q.best_shanten <= 1, "seed={seed} 应只出可直接听牌或一向听的题");
            let best: Vec<_> = q.candidates.iter().filter(|c| c.is_best).collect();
            assert!(!best.is_empty() && best.len() <= 2);
            for c in &q.candidates {
                if c.is_best {
                    assert_eq!(c.shanten_after, q.best_shanten);
                } else if c.shanten_after == q.best_shanten {
                    assert!(c.ukeire_total < best[0].ukeire_total);
                } else {
                    assert!(c.shanten_after > q.best_shanten);
                }
            }
            let best_tile = best[0].tile;
            let fb = grade_discard(&q, best_tile).unwrap();
            assert!(fb.correct && fb.quality == "best");
            if let Some(worse) = q.candidates.iter().find(|c| !c.is_best) {
                let fb_worse = grade_discard(&q, worse.tile).unwrap();
                assert!(!fb_worse.correct);
                let expected = if worse.shanten_after > q.best_shanten {
                    "regress"
                } else {
                    "same_shanten"
                };
                assert_eq!(fb_worse.quality, expected);
                assert!(!fb_worse.best_discards.is_empty());
            }
        }
    }
}
