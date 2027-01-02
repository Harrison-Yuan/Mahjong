//! 算番与门槛题：和牌番数、能否点胡。

use super::types::{FanFeedback, FanQuestion};
use super::Strength;

use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::decompose::decompose_all;
use crate::fan::{self, ScoreLineKind, WinFlags};
use crate::hand::HandView;
use crate::rules::{default_ruleset, find_ruleset, RuleConfig};
use crate::tile::{Tile, TileCounts};

use super::common::{
    add_random_pair, add_random_sequence, add_random_triplet, expand_counts, numeric_options,
};

/// 按目标番型构造典型和牌手牌（14 张）与和牌张。
/// 每种番型用教科书式牌形构造（而非随机碰运气），保证题目贴近实战。
fn build_fan_hand(rng: &mut ChaCha8Rng, target: &str) -> Option<(Vec<Tile>, Tile)> {
    let s0 = rng.gen_range(0..3u8);
    let s1 = (s0 + 1) % 3;
    let s2 = (s0 + 2) % 3;
    let mut counts = TileCounts::default();
    let mut forced_win: Option<Tile> = None;
    match target {
        "ping_hu" => {
            // 两门各 2 组顺子 + 第三门将（非清一色、非大对子）
            for _ in 0..2 {
                if !add_random_sequence(rng, &[s0], &mut counts) {
                    return None;
                }
            }
            for _ in 0..2 {
                if !add_random_sequence(rng, &[s1], &mut counts) {
                    return None;
                }
            }
            add_random_pair(rng, &[s2], &mut counts)?;
        }
        "da_dui_zi" => {
            // 两门各 2 组刻子 + 第三门将（非清一色）
            for _ in 0..2 {
                if !add_random_triplet(rng, &[s0], &mut counts) {
                    return None;
                }
            }
            for _ in 0..2 {
                if !add_random_triplet(rng, &[s1], &mut counts) {
                    return None;
                }
            }
            add_random_pair(rng, &[s2], &mut counts)?;
        }
        "qing_yi_se" => {
            // 一门 4 组顺子 + 将
            for _ in 0..4 {
                if !add_random_sequence(rng, &[s0], &mut counts) {
                    return None;
                }
            }
            add_random_pair(rng, &[s0], &mut counts)?;
        }
        "dan_diao" => {
            // 3 顺子 + 1 刻子 + 将，和牌张 = 将牌（单钓）
            for _ in 0..2 {
                if !add_random_sequence(rng, &[s0], &mut counts) {
                    return None;
                }
            }
            if !add_random_sequence(rng, &[s1], &mut counts) {
                return None;
            }
            if !add_random_triplet(rng, &[s2], &mut counts) {
                return None;
            }
            let pair = add_random_pair(rng, &[s1], &mut counts)?;
            forced_win = Some(pair);
        }
        "qi_dui" => return make_seven_pairs_hand(rng, &[s0, s1], 7, 0),
        "long_qi_dui" => return make_seven_pairs_hand(rng, &[s0, s1], 5, 1),
        "qing_qi_dui" => return make_seven_pairs_hand(rng, &[s0], 7, 0),
        "qing_long_qi_dui" => return make_seven_pairs_hand(rng, &[s0], 5, 1),
        _ => return None,
    }
    let tiles = expand_counts(&counts);
    if tiles.len() != 14 {
        return None;
    }
    let win_tile = forced_win.unwrap_or_else(|| tiles[rng.gen_range(0..tiles.len())]);
    Some((tiles, win_tile))
}

/// 七对族典型手牌：`pairs` 对子 + `quads` 组四归一（`pairs + 2*quads == 7`）。
fn make_seven_pairs_hand(
    rng: &mut ChaCha8Rng,
    suits: &[u8],
    pairs: usize,
    quads: usize,
) -> Option<(Vec<Tile>, Tile)> {
    if pairs + quads * 2 != 7 {
        return None;
    }
    let mut pool: Vec<u8> = Vec::new();
    for &s in suits {
        for r in 0..9u8 {
            pool.push(s * 9 + r);
        }
    }
    if pool.len() < pairs + quads {
        return None;
    }
    pool.shuffle(rng);
    let mut tiles = Vec::with_capacity(14);
    for (i, &k) in pool.iter().take(pairs + quads).enumerate() {
        let copies = if i < quads { 4 } else { 2 };
        for _ in 0..copies {
            tiles.push(Tile(k));
        }
    }
    tiles.sort_unstable();
    let win_tile = tiles[rng.gen_range(0..tiles.len())];
    Some((tiles, win_tile))
}

/// 算番题覆盖面：按 seed 轮换目标主番，每种番型都能被练到。
const FAN_TARGETS: [&str; 8] = [
    "ping_hu",
    "da_dui_zi",
    "qi_dui",
    "long_qi_dui",
    "qing_yi_se",
    "dan_diao",
    "qing_qi_dui",
    "qing_long_qi_dui",
];

/// 出算番与门槛题：给一手和牌 + 和牌口径（点胡/自摸、有豆/无豆），算总番数。
/// 按 seed 轮换目标主番（平胡/大对子/七对/龙七对/清一色/单钓/清七对/清龙背）
/// 与两种口径，保证覆盖不重不漏。
pub fn generate_fan(seed: u64) -> FanQuestion {
    generate_fan_at(seed, Strength(4))
}

/// 强度版（兼容旧调用，使用默认规则预设）。
pub fn generate_fan_at(seed: u64, s: Strength) -> FanQuestion {
    generate_fan_at_with(seed, s, default_ruleset())
}

/// 强度版 + 指定规则预设：低强度只出四个常见主番（平胡 / 大对子 / 七对 / 清一色），
/// 高强度优先出龙七对、单钓、清七对、清龙七对这类容易算错合成规则的形，
/// 第 7 档只出这四个冷门番型；预设里没有的番种自动跳过。
pub fn generate_fan_at_with(seed: u64, s: Strength, rules: &RuleConfig) -> FanQuestion {
    const EASY: [usize; 4] = [0, 1, 2, 4];
    const HARD: [usize; 4] = [3, 5, 6, 7];
    let available: Vec<usize> = (0..FAN_TARGETS.len())
        .filter(|&i| rules.main_fan(FAN_TARGETS[i]).is_some())
        .collect();
    let pool: Vec<usize> = if available.is_empty() {
        vec![0]
    } else {
        available
    };
    let pick = |want: &[usize]| -> Vec<usize> {
        let hits: Vec<usize> = want.iter().copied().filter(|i| pool.contains(i)).collect();
        if hits.is_empty() {
            pool.clone()
        } else {
            hits
        }
    };
    let idx: Vec<usize> = if s.easy() {
        pick(&EASY)
    } else if s.deep() {
        pick(&HARD)
    } else if s.hard() {
        let mut v = pick(&HARD);
        for i in &pool {
            if !v.contains(i) {
                v.push(*i);
            }
        }
        v
    } else {
        pool.clone()
    };
    let n = idx.len() as u64;
    let want = FAN_TARGETS[idx[(seed % n) as usize]];
    let self_draw = (seed / n) % 2 == 1;
    let has_pass = (seed / (2 * n)) % 2 == 1;
    let pattern = rules.fan_name(want);
    let flags = WinFlags {
        self_draw,
        has_pass,
        ..Default::default()
    };
    for offset in 0..4000u64 {
        let mut rng = ChaCha8Rng::seed_from_u64(seed.wrapping_add(offset.wrapping_mul(104729)));
        let Some((tiles, win_tile)) = build_fan_hand(&mut rng, want) else {
            continue;
        };
        let hand = HandView::from_concealed(TileCounts::of(&tiles));
        if decompose_all(&hand).is_empty() {
            continue;
        }
        let Some(sheet) = fan::score_win(&hand, win_tile, flags, &rules) else {
            continue;
        };
        let answer_fan = sheet.fan_total;
        if answer_fan == 0 || answer_fan > 80 {
            continue;
        }
        // 覆盖：牌形与算番结果必须命中轮换目标主番
        if !sheet
            .lines
            .iter()
            .any(|l| l.kind == ScoreLineKind::MainFan && l.id == want)
        {
            continue;
        }
        // 选项围绕正确答案：±1（自摸差）/ ±2 / ±4 / ±5
        let options = numeric_options(answer_fan, &[1, 2, 4, 5, -1, -2, -4], 4);
        return FanQuestion {
            ruleset_id: rules.id.clone(),
            tiles,
            win_tile,
            self_draw,
            has_pass,
            answer_fan,
            options,
            sheet,
            pattern,
        };
    }
    // 兜底：平胡 123m 456m 789m 123p 55p（按 seed 口径定自摸/豆）
    let tiles: Vec<Tile> = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13]
        .iter()
        .map(|&i| Tile(i))
        .collect();
    let hand = HandView::from_concealed(TileCounts::of(&tiles));
    let sheet = fan::score_win(&hand, Tile(9), flags, &rules).expect("兜底和牌可算番");
    FanQuestion {
        ruleset_id: rules.id.clone(),
        tiles,
        win_tile: Tile(9),
        self_draw,
        has_pass,
        answer_fan: sheet.fan_total,
        options: numeric_options(sheet.fan_total, &[1, 2, 4], 4),
        sheet,
        pattern: rules.fan_name("ping_hu"),
    }
}

/// 算番题判分：总番数对即对，并给出番种明细与门槛结论（门槛数值 / 措辞读自题目绑定的规则预设）。
pub fn grade_fan(q: &FanQuestion, chosen: u32) -> FanFeedback {
    let rules = find_ruleset(&q.ruleset_id).unwrap_or_else(default_ruleset);
    let correct = chosen == q.answer_fan;
    let detail = q
        .sheet
        .lines
        .iter()
        .map(|l| format!("{}+{}", l.label, l.value))
        .collect::<Vec<_>>()
        .join("、");
    let gate_ron = rules.win_gate.min_fan_by_discard;
    let gate_self = rules.win_gate.min_fan_by_self_draw;
    let gate = if q.self_draw {
        format!(
            "自摸最低 {} 番即可和牌（本手 {} 番，{}）。",
            gate_self,
            q.answer_fan,
            if q.sheet.can_win_by_self_draw {
                "达标"
            } else {
                "未达标"
            }
        )
    } else if !rules.win_gate.pass_required_for_low_fan {
        if q.sheet.can_win_by_discard {
            format!(
                "本预设点胡最低 {} 番：这手 {} 番达标，可以点胡。",
                gate_ron, q.answer_fan
            )
        } else {
            format!(
                "本预设点胡最低 {} 番：这手只有 {} 番，不能点胡。",
                gate_ron, q.answer_fan
            )
        }
    } else if q.has_pass {
        if rules.has_chicken() {
            "有豆（通行证）：点胡不限番，任何番型都能胡。".to_string()
        } else {
            "已满足门槛豁免：点胡不限番，任何番型都能胡。".to_string()
        }
    } else if q.sheet.can_win_by_discard {
        format!(
            "无通行证点胡需 ≥{} 番：这手 {} 番达标，可以点胡。",
            gate_ron, q.answer_fan
        )
    } else {
        format!(
            "无通行证点胡需 ≥{} 番：这手只有 {} 番，不能点胡，{}。",
            gate_ron,
            q.answer_fan,
            if rules.gang.grants_pass {
                "只能自摸或先做杠拿通行证"
            } else {
                "只能自摸或把番数做够"
            }
        )
    };
    let message = if correct {
        format!("正确！番数 {}：{}。{}", q.answer_fan, detail, gate)
    } else {
        format!(
            "实际是 {} 番（你选了 {} 番）：{}。{}",
            q.answer_fan, chosen, detail, gate
        )
    };
    FanFeedback {
        correct,
        chosen,
        answer_fan: q.answer_fan,
        sheet: q.sheet.clone(),
        can_win_by_discard: q.sheet.can_win_by_discard,
        can_win_by_self_draw: q.sheet.can_win_by_self_draw,
        gate_reason: q.sheet.gate_reason.clone(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_question_covers_all_targets_and_modes() {
        let n = FAN_TARGETS.len() as u64;
        let mut seen_targets = std::collections::HashSet::new();
        let mut seen_modes = std::collections::HashSet::new();
        for seed in 0..(4 * n) {
            let q = generate_fan(seed);
            let want = FAN_TARGETS[(seed % n) as usize];
            assert!(
                q.sheet
                    .lines
                    .iter()
                    .any(|l| l.kind == ScoreLineKind::MainFan && l.id == want),
                "seed={seed} 应命中轮换目标番型 {want}，实际 {:?}",
                q.sheet
                    .lines
                    .iter()
                    .map(|l| l.id.as_str())
                    .collect::<Vec<_>>()
            );
            seen_targets.insert(want);
            seen_modes.insert((q.self_draw, q.has_pass));
            assert!(!q.pattern.is_empty(), "seed={seed} 必须有题型标签");
            // 牌张物理合法：每种最多 4 张
            let counts = TileCounts::of(&q.tiles);
            assert!(counts.0.iter().all(|&c| c <= 4), "seed={seed} 出现超发牌");
            // 番种明细合计 = 答案
            let sum: u32 = q.sheet.lines.iter().map(|l| l.value).sum();
            assert_eq!(sum, q.answer_fan, "seed={seed} 明细合计应等于答案");
            // 选项不重且含答案
            let mut sorted = q.options.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), 4, "seed={seed} 选项不得重复");
            assert!(q.options.contains(&q.answer_fan));
        }
        assert_eq!(seen_targets.len(), FAN_TARGETS.len(), "目标番型应全部覆盖");
        assert_eq!(seen_modes.len(), 4, "自摸/点胡 × 有豆/无豆 应全部覆盖");
    }

    #[test]
    fn fan_question_follows_selected_ruleset() {
        let online = find_ruleset("zhuaji_guiyang_online").unwrap();
        for seed in 0..24u64 {
            let q = generate_fan_at_with(seed, Strength(4), online);
            assert_eq!(q.ruleset_id, "zhuaji_guiyang_online");
            let hand = HandView::from_concealed(TileCounts::of(&q.tiles));
            let flags = WinFlags {
                self_draw: q.self_draw,
                has_pass: q.has_pass,
                ..Default::default()
            };
            let sheet = fan::score_win(&hand, q.win_tile, flags, online).expect("按线上预设应可算番");
            assert_eq!(sheet.fan_total, q.answer_fan, "seed={seed}");
            let fb = grade_fan(&q, q.answer_fan);
            assert!(fb.correct);
            assert!(fb.message.contains("番"));
        }
        // 同 seed 在通例 / 线上预设下七对番值不同（10 vs 7）
        let base = default_ruleset();
        let a = generate_fan_at_with(2, Strength(4), base);
        let b = generate_fan_at_with(2, Strength(4), online);
        assert_eq!(a.pattern, "七对");
        assert_eq!(b.pattern, "七对");
        assert_ne!(a.answer_fan, b.answer_fan, "番值应随预设变化");
    }

    #[test]
    fn fan_question_matches_score_sheet() {
        let rules = default_ruleset();
        for seed in 0..40u64 {
            let q = generate_fan(seed);
            assert_eq!(q.tiles.len(), 14);
            assert!(q.tiles.contains(&q.win_tile));
            assert_eq!(q.options.len(), 4);
            assert!(q.options.contains(&q.answer_fan));
            let hand = HandView::from_concealed(TileCounts::of(&q.tiles));
            let flags = WinFlags {
                self_draw: q.self_draw,
                has_pass: q.has_pass,
                ..Default::default()
            };
            let sheet = fan::score_win(&hand, q.win_tile, flags, &rules).expect("算番题必须可和");
            assert_eq!(sheet.fan_total, q.answer_fan);
            let fb = grade_fan(&q, q.answer_fan);
            assert!(fb.correct);
            assert!(fb.message.contains("番"));
            let wrong = q
                .options
                .iter()
                .copied()
                .find(|v| *v != q.answer_fan)
                .unwrap();
            assert!(!grade_fan(&q, wrong).correct);
        }
    }
}
