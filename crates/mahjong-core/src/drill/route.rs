//! 做牌路线题：四条目标路线的取舍与「该瞄准却不该锁死」的判断。

use super::types::{RouteFeedback, RouteQuestion};
use super::Strength;
use crate::route::{RouteKind, RouteOption};

use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::advisor;
use crate::fan::WinFlags;
use crate::hand::HandView;
use crate::route;
use crate::rules::{default_ruleset, RuleConfig};
use crate::tile::{Tile, TileCounts, KIND_COUNT};

use super::common::sorted_first_tiles;

/// 评估 13 张手牌的四条路线（不展示给答题前的用户）。
fn evaluate_route(
    tiles: &[Tile],
    rules: &RuleConfig,
) -> (i8, Vec<RouteOption>, route::RouteAdvice) {
    let hand = HandView::from_concealed(TileCounts::of(tiles));
    let analysis = advisor::analyze(&hand, WinFlags::default(), rules);
    // 起手题没有牌桌信息：无豆、牌墙按满墙折算（与标定口径一致）
    let ctx = route::RouteContext::default();
    let (options, advice) = route::plan(&hand, &hand.visible_counts(), &analysis, rules, &ctx);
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
    generate_route_at(seed, Strength(4))
}

/// 强度版（兼容旧调用，使用默认规则预设）。
pub fn generate_route_at(seed: u64, s: Strength) -> RouteQuestion {
    generate_route_at_with(seed, s, default_ruleset())
}

/// 低强度只练最容易看出的两条路线（平胡 / 七对），且要求手牌已经不远（≤1 向听）；
/// 第 7 档只出「该瞄准却不该锁死」的取舍局（target ≠ action）。
pub fn generate_route_at_with(seed: u64, s: Strength, rules: &RuleConfig) -> RouteQuestion {
    const ROUTE_POOL_EASY: [RouteKind; 2] = [RouteKind::PingHu, RouteKind::QiDui];
    let pool: &[RouteKind] = if s.easy() {
        &ROUTE_POOL_EASY
    } else {
        &RouteKind::ALL
    };
    let want = pool[(seed % pool.len() as u64) as usize];
    // 第 7 档先用小额预算专搜「目标≠改做」的取舍局；搜不到就退回常规口径，
    // 不要为了难度落到下面的随机手牌兜底（那种题面连目标路线都不保证命中）。
    let attempts: [(bool, u64); 2] = if s.deep() {
        [(true, 12_000), (false, 40_000)]
    } else {
        [(false, 40_000), (false, 0)]
    };
    for (strict, budget) in attempts {
        for offset in 0..budget {
            let variant = seed.wrapping_add(offset.wrapping_mul(7919));
            let mut rng = ChaCha8Rng::seed_from_u64(variant);
            let tiles = match want {
                RouteKind::PingHu => sorted_first_tiles(variant, 13),
                RouteKind::QiDui => make_qidui(&mut rng),
                RouteKind::DaDuiZi => make_daduizi(&mut rng),
                RouteKind::QingYiSe => make_qingyise(&mut rng),
            };
            let (best, options, advice) = evaluate_route(&tiles, rules);
            if advice.ambiguous || advice.target != want {
                continue;
            }
            // 平胡题避免初始已是 0 向听（太简单）
            if want == RouteKind::PingHu && best <= 0 {
                continue;
            }
            if s.easy() && best > 1 {
                continue; // 新手题：牌已经走了一大半才算得清
            }
            if strict && advice.action == advice.target {
                continue; // 只留「目标不等于改做」的取舍局
            }
            return RouteQuestion {
                tiles,
                best_shanten: best,
                target: advice.target,
                action: advice.action,
                options,
            };
        }
    }
    // 兜底：随机手牌
    let tiles = sorted_first_tiles(seed, 13);
    let (best, options, advice) = evaluate_route(&tiles, rules);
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
        q.options
            .iter()
            .find(|o| o.route == r)
            .expect("route option exists")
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(
            seen.iter().all(|&c| c > 0),
            "四条路线都应能出题: {:?}",
            seen
        );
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
}
