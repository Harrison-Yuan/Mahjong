//! 防守与收手题：按阶段与三家威胁选弃牌。

use super::types::{DefenseCandidate, DefenseFeedback, DefenseOpponent, DefenseQuestion};
use super::Strength;

use crate::bot::{Bot, ExpertBot};
use crate::hand::HandView;
use crate::read;
use crate::rules::{default_ruleset, RuleConfig};
use crate::shanten;
use crate::state::{apply_trusted, start_hand, Phase, Seat, TableState};
use crate::tile::{Tile, KIND_COUNT};
use crate::ukeire;

use super::common::{effective_shanten, expand_counts, mixed_seed, sorted_first_tiles};

/// 防守题的三种子题型（按 seed 轮换，保证都练到）。
const DEFENSE_PATTERNS: [&str; 3] = ["选最安全的一张", "该不该收手", "最容易点炮的一张"];

/// 出防守题：用专家 Bot 推进到中盘 / 末盘的真实局面，本家 14 张暗手无副露，
/// 题面只给三家公开信息（牌河、副露、报听、有豆）＋ 阶段，问该打哪张。
pub fn generate_defense(seed: u64) -> DefenseQuestion {
    generate_defense_at(seed, Strength(4))
}

/// 强度版（兼容旧调用，使用默认规则预设）。
pub fn generate_defense_at(seed: u64, s: Strength) -> DefenseQuestion {
    generate_defense_at_with(seed, s, default_ruleset())
}

/// 强度版 + 指定规则预设：低强度只练「选最安全的一张」，高强度练收手判断与危险牌识别，第 7 档只练「该不该收手」。
pub fn generate_defense_at_with(seed: u64, s: Strength, rules: &RuleConfig) -> DefenseQuestion {
    let pool: &[&str] = if s.easy() {
        &DEFENSE_PATTERNS[0..1]
    } else if s.deep() {
        &DEFENSE_PATTERNS[1..2]
    } else if s.hard() {
        &DEFENSE_PATTERNS[1..]
    } else {
        &DEFENSE_PATTERNS[..]
    };
    let want = pool[(seed % pool.len() as u64) as usize];
    let level = s.clamp();
    // 低档允许「换个子题型也行」，第 7 档不允许——否则页面承诺的难度是假的
    let allow_alt = !s.deep();
    // 两轮（先严后宽）；同一局面顺手试其他子题型，避免为rare题型反复重跑自对弈。
    // 第 6 档起第二轮不再放宽到 20 分——局面必须真的有人逼近听牌才出题。
    for round in 0..2u64 {
        let min_threat = if round == 0 {
            45
        } else if level >= 6 {
            35
        } else {
            20
        };
        let mut alt: Option<DefenseQuestion> = None;
        for offset in 0..200u64 {
            let mixed = mixed_seed(seed, offset + round * 5_000);
            let Some(st) = advance_to_defense(mixed, rules) else {
                continue;
            };
            if let Some(q) = try_defense_on(&st, want, min_threat) {
                return q;
            }
            if allow_alt && alt.is_none() {
                for other in DEFENSE_PATTERNS.iter().filter(|p| **p != want) {
                    if let Some(q) = try_defense_on(&st, other, min_threat) {
                        alt = Some(q);
                        break;
                    }
                }
            }
        }
        // 目标题型这一轮没搜到，就先发一道其他子题型，别让用户干等
        if let Some(q) = alt {
            return q;
        }
    }
    // 兜底（概率极低）：给出空对手提示前端换一题
    DefenseQuestion {
        tiles: sorted_first_tiles(seed, 14),
        opponents: Vec::new(),
        wall_remaining: 0,
        stage_label: "中盘".into(),
        stage_focus: String::new(),
        pattern: want.into(),
        candidates: Vec::new(),
        answer_tile: Tile(0),
        answer_reasons: Vec::new(),
        reveals: Vec::new(),
    }
}

/// 推进一个牌局到「可出防守题」的局面：轮到本家、牌河 ≥8 张、已进入中盘或末盘，
/// 且本家 14 张暗手无副露（题面不用额外展示本家副露）。
fn advance_to_defense(seed: u64, rules: &RuleConfig) -> Option<TableState> {
    let bot = ExpertBot::default();
    let mut st = start_hand(rules.id.as_str(), seed, None, 0);
    let mut steps = 0;
    let mut ready = false;
    while st.phase != Phase::Settled && steps < 400 {
        let clock = crate::phase::Clock::of(&st);
        if matches!(st.phase, Phase::Discard)
            && st.current == Seat(0)
            && st.discards_total >= 8
            && clock.stage != crate::phase::Stage::Early
        {
            ready = true;
            break;
        }
        let Some(seat) = st.acting_seat() else { break };
        let action = bot.choose(&st, rules, seat);
        if apply_trusted(&mut st, rules, seat, action).is_err() {
            break;
        }
        steps += 1;
    }
    if !ready {
        return None;
    }
    let own = st.player(Seat(0));
    if !own.melds.is_empty() || own.hand_view().structural_tiles() != 14 {
        return None;
    }
    Some(st)
}

/// 在给定局面上构造某一种子题型的防守题。`min_threat` 是最危险一家的听牌分下限。
fn try_defense_on(st: &TableState, pattern: &str, min_threat: i64) -> Option<DefenseQuestion> {
    let own = st.player(Seat(0));
    let clock = crate::phase::Clock::of(st);
    // 粗筛用轻量读牌（不做蒙特卡洛采样）；命中后才付完整采样的代价
    let read = read::read_table_with(st, Seat(0), 0);
    let top_score = read
        .opponents
        .iter()
        .map(|o| o.tenpai_score as i64)
        .max()
        .unwrap_or(0);
    let any_ting = read.opponents.iter().any(|o| o.declared_ting);
    if top_score < min_threat && !any_ting {
        return None;
    }
    let max_melds = read
        .opponents
        .iter()
        .map(|o| o.meld_count as i64)
        .max()
        .unwrap_or(0);
    let visible = read::table_visible(st, Seat(0));
    let mut candidates: Vec<DefenseCandidate> = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        let tile = Tile(kind);
        if own.hand.count(tile) == 0 {
            continue;
        }
        let mut after = own.hand;
        after.remove(tile);
        let after_hand = HandView::from_concealed(after);
        if after_hand.structural_tiles() != 13 {
            continue;
        }
        let d = read.danger_of(tile);
        let mut per_seat = [0u8; 3];
        let mut genbutsu = [false; 3];
        for (i, o) in read.opponents.iter().enumerate().take(3) {
            per_seat[i] = o.deal_in_pct.get(kind as usize).copied().unwrap_or(0);
            genbutsu[i] = o.discards.contains(&tile);
        }
        candidates.push(DefenseCandidate {
            tile,
            shanten_after: shanten::shanten(&after, 0),
            ukeire_total: ukeire::ukeire(&after_hand, &visible).total,
            danger: d.score,
            deal_in_pct: d.deal_in_pct,
            per_seat,
            genbutsu,
            is_best: false,
        });
    }
    if candidates.len() < 3 {
        return None;
    }
    let min_shanten = candidates.iter().map(|c| c.shanten_after).min().unwrap();
    let fastest: Vec<&DefenseCandidate> = candidates
        .iter()
        .filter(|c| c.shanten_after == min_shanten)
        .collect();
    let rank = |c: &DefenseCandidate| (std::cmp::Reverse(c.danger), c.tile);
    let answer: Tile = match pattern {
        // 效率不亏的前提下，挑危险度明显最低的一张
        "选最安全的一张" => {
            if fastest.len() < 2 {
                return None;
            }
            let mut sorted: Vec<&DefenseCandidate> = fastest.clone();
            sorted.sort_by_key(|c| rank(c));
            let best = sorted[0];
            let second = sorted[1];
            // 必须真有危险可选，且答案明显更安全
            if best.danger + 12 > second.danger || second.danger < 30 {
                return None;
            }
            if sorted[1..].iter().any(|c| c.danger == best.danger) {
                return None; // 并列太多，答案不含糊不了
            }
            Some(best.tile)
        }
        // 明显落后 + 对手逼近：退一步向听换现物才是对的
        "该不该收手" => {
            if !crate::phase::fold_allowed(clock.stage, min_shanten, max_melds as u8, any_ting) {
                return None;
            }
            let pool: Vec<&DefenseCandidate> = candidates
                .iter()
                .filter(|c| c.shanten_after <= min_shanten + 1)
                .collect();
            let best = *pool.iter().min_by_key(|c| rank(c))?;
            if best.shanten_after <= min_shanten {
                return None; // 不收手也一样，考不到取舍
            }
            let fastest_safe = fastest.iter().map(|c| c.danger).min().unwrap();
            if fastest_safe <= best.danger + 25 {
                return None; // 退让换来的安全不够明显
            }
            if pool.iter().filter(|c| c.danger == best.danger).count() > 1 {
                return None;
            }
            Some(best.tile)
        }
        // 认危险牌：手里最容易点炮的那张
        _ => {
            let best = candidates.iter().max_by_key(|c| (c.danger, c.tile))?;
            let second = candidates
                .iter()
                .filter(|c| c.tile != best.tile)
                .map(|c| c.danger)
                .max()
                .unwrap_or(0);
            if best.danger < 50 || best.danger < second + 20 {
                return None;
            }
            if candidates
                .iter()
                .filter(|c| c.danger == best.danger)
                .count()
                > 1
            {
                return None;
            }
            Some(best.tile)
        }
    }?;
    for c in candidates.iter_mut() {
        c.is_best = c.tile == answer;
    }
    let answer_tile = answer;
    // 命中后才付完整采样的代价：危险度与粗筛一致，这里补的是分家放铳率与采样口径
    let full = read::read_table(st, Seat(0));
    for c in candidates.iter_mut() {
        let d = full.danger_of(c.tile);
        c.deal_in_pct = d.deal_in_pct;
        for (i, o) in full.opponents.iter().enumerate().take(3) {
            c.per_seat[i] = o.deal_in_pct.get(c.tile.0 as usize).copied().unwrap_or(0);
        }
    }
    let answer_reasons = full.danger_of(answer_tile).reasons.clone();
    let opponents: Vec<DefenseOpponent> = read
        .opponents
        .iter()
        .map(|o| {
            let p = st.player(o.seat);
            DefenseOpponent {
                seat: o.seat,
                name: o.name.clone(),
                melds: p.melds.iter().map(|m| (m.kind, m.tile)).collect(),
                discards: p.discards.iter().map(|d| d.tile).collect(),
                declared_ting: p.declared_ting,
                has_pass: p.has_pass,
                hand_count: p.hand.total() as u8,
                tenpai_score: o.tenpai_score,
                tenpai_label: o.tenpai_label.to_string(),
                pressure: o.pressure,
            }
        })
        .collect();
    let reveals: Vec<(String, Vec<Tile>, i8)> = read
        .opponents
        .iter()
        .map(|o| {
            let p = st.player(o.seat);
            (
                o.name.clone(),
                expand_counts(&p.hand),
                effective_shanten(&p.hand, p.meld_count()),
            )
        })
        .collect();
    candidates.sort_by(|a, b| {
        b.is_best
            .cmp(&a.is_best)
            .then(a.danger.cmp(&b.danger))
            .then(a.shanten_after.cmp(&b.shanten_after))
            .then(a.tile.cmp(&b.tile))
    });
    Some(DefenseQuestion {
        tiles: expand_counts(&own.hand),
        opponents,
        wall_remaining: st.wall_remaining().min(255) as u8,
        stage_label: clock.stage.label().to_string(),
        stage_focus: clock.stage.focus_for(st.rules()),
        pattern: pattern.to_string(),
        candidates,
        answer_tile,
        answer_reasons,
        reveals,
    })
}

/// 防守题判分：讲清阶段、按家危险度、现物与座位差异。
pub fn grade_defense(q: &DefenseQuestion, chosen_tile: Tile) -> Option<DefenseFeedback> {
    let chosen = q.candidates.iter().find(|c| c.tile == chosen_tile)?.clone();
    let answer = q
        .candidates
        .iter()
        .find(|c| c.tile == q.answer_tile)?
        .clone();
    let correct = chosen.tile == q.answer_tile;
    let seat_desc = |c: &DefenseCandidate| -> String {
        c.per_seat
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{}{}%", ["下家", "对家", "上家"][i], p))
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let gen_note = |c: &DefenseCandidate| -> String {
        let safe: Vec<&str> = c
            .genbutsu
            .iter()
            .enumerate()
            .filter(|(_, g)| **g)
            .map(|(i, _)| ["下家", "对家", "上家"][i])
            .collect();
        if safe.is_empty() {
            "对三家都是生张".to_string()
        } else {
            format!("对{}是现物", safe.join("、"))
        }
    };
    let head = format!(
        "{}（牌墙剩 {} 张）· 题型「{}」",
        q.stage_label, q.wall_remaining, q.pattern
    );
    let message = if correct {
        format!(
            "{}判对了！打 {} 危险度只有 {}/100（{}），{}。依据：{}。{}",
            head,
            chosen.tile.label(),
            chosen.danger,
            seat_desc(&chosen),
            gen_note(&chosen),
            if q.answer_reasons.is_empty() {
                "各家牌河里都见过这张".to_string()
            } else {
                q.answer_reasons.join("；")
            },
            q.stage_focus
        )
    } else {
        let delta = answer.shanten_after - chosen.shanten_after;
        let cost = if delta > 0 {
            format!("代价是慢 {} 步向听", delta)
        } else if delta < 0 {
            format!("还能快 {} 步向听", -delta)
        } else {
            "向听一步不差".to_string()
        };
        format!(
            "{}应打 {}（危险度 {}/100，{}，{}）。你打的 {} 危险度 {}/100（{}，{}），{}。依据：{}。",
            head,
            answer.tile.label(),
            answer.danger,
            seat_desc(&answer),
            gen_note(&answer),
            chosen.tile.label(),
            chosen.danger,
            seat_desc(&chosen),
            gen_note(&chosen),
            cost,
            if q.answer_reasons.is_empty() {
                "答案牌是各家牌河里的现物".to_string()
            } else {
                q.answer_reasons.join("；")
            }
        )
    };
    Some(DefenseFeedback {
        correct,
        message,
        chosen: Some(chosen),
        answer_tile: q.answer_tile,
        answer_reasons: q.answer_reasons.clone(),
        candidates: q.candidates.clone(),
        reveals: q.reveals.clone(),
        pattern: q.pattern.clone(),
        stage_label: q.stage_label.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::TileCounts;

    #[test]
    fn defense_question_covers_patterns_and_grades() {
        let mut seen: std::collections::HashMap<&'static str, u32> =
            std::collections::HashMap::new();
        let mut stages: std::collections::HashSet<String> = std::collections::HashSet::new();
        // 每题都要跑一局自对弈，debug 口径下单题 ~2.5s；样本压到 18 保证覆盖三种子题型即可
        for seed in 0..18u64 {
            let q = generate_defense(seed);
            assert_eq!(q.tiles.len(), 14, "seed={seed} 本家应有 14 张暗手");
            let counts = TileCounts::of(&q.tiles);
            assert!(counts.0.iter().all(|&c| c <= 4), "seed={seed} 出现超发牌");
            assert!(
                DEFENSE_PATTERNS.contains(&q.pattern.as_str()),
                "seed={seed} 非法子题型 {}",
                q.pattern
            );
            seen.insert(Box::leak(q.pattern.clone().into_boxed_str()), 1);
            stages.insert(q.stage_label.clone());
            assert!(
                ["中盘", "末盘"].contains(&q.stage_label.as_str()),
                "seed={seed} 开局不该出防守题：{}",
                q.stage_label
            );
            if q.opponents.is_empty() {
                continue; // 兜底题面
            }
            assert_eq!(q.opponents.len(), 3);
            assert_eq!(q.reveals.len(), 3);
            for o in &q.opponents {
                assert!(!o.discards.is_empty(), "三家都应有牌河可读");
                assert!(o.hand_count <= 13);
                assert!(o.pressure > 0.8 && o.pressure < 1.2);
            }
            assert_eq!(
                q.opponents
                    .iter()
                    .map(|o| o.name.as_str())
                    .collect::<Vec<_>>(),
                vec!["下家", "对家", "上家"]
            );
            assert!(!q.candidates.is_empty());
            let answer = q
                .candidates
                .iter()
                .find(|c| c.is_best)
                .expect("答案必须在候选里");
            assert_eq!(answer.tile, q.answer_tile);
            assert_eq!(
                q.candidates.iter().filter(|c| c.is_best).count(),
                1,
                "seed={seed} 答案必须唯一"
            );
            // 答案与候选表自洽：危险度 / 分家放铳率 / 现物标记
            for c in &q.candidates {
                assert!(c.danger <= 100 && c.deal_in_pct <= 100);
                assert!(c.per_seat.iter().all(|p| *p <= 100));
                if c.genbutsu.iter().any(|g| *g) {
                    assert!(c.danger < 100, "现物不该被判成一票否决");
                }
            }
            let fb = grade_defense(&q, q.answer_tile).unwrap();
            assert!(fb.correct, "{}", fb.message);
            assert!(fb.message.contains("危险度"), "{}", fb.message);
            assert!(fb.message.contains("现物") || fb.message.contains("生张"));
            let worse = q.candidates.iter().find(|c| !c.is_best).unwrap();
            let fb_worse = grade_defense(&q, worse.tile).unwrap();
            assert!(!fb_worse.correct);
            assert!(fb_worse.message.contains("应打"), "{}", fb_worse.message);
            if q.pattern == "该不该收手" {
                assert!(
                    answer.shanten_after
                        > q.candidates.iter().map(|c| c.shanten_after).min().unwrap(),
                    "收手题的答案必须退一步向听"
                );
            }
            if q.pattern == "选最安全的一张" {
                assert_eq!(
                    answer.shanten_after,
                    q.candidates.iter().map(|c| c.shanten_after).min().unwrap(),
                    "安全牌题的答案不该退向听"
                );
            }
            // 同 seed 同题（可复现）
            if seed == 0 && !q.opponents.is_empty() {
                let q2 = generate_defense(seed);
                assert_eq!(q2.tiles, q.tiles);
                assert_eq!(q2.answer_tile, q.answer_tile);
            }
        }
        assert_eq!(
            seen.len(),
            DEFENSE_PATTERNS.len(),
            "三种子题型都应出现：{:?}",
            seen
        );
        assert!(!stages.is_empty());
    }

    #[test]
    fn defense_reveals_are_physically_legal_and_explainable() {
        let mut checked = 0;
        for seed in 0..9u64 {
            let q = generate_defense(seed);
            if q.opponents.is_empty() {
                continue;
            }
            for (name, hand, shanten) in &q.reveals {
                let counts = TileCounts::of(hand);
                assert!(counts.0.iter().all(|&c| c <= 4), "{name} 超发牌");
                assert!(-1 <= *shanten && *shanten <= 8, "{name} 向听越界 {shanten}");
                checked += 1;
            }
        }
        assert!(checked > 0, "应至少校验过一批揭示手牌");
    }
}
