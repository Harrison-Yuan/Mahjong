//! 对手推测题：三家谁最接近听牌。

use super::types::{ReadFeedback, ReadOpponentInfo, ReadQuestion, ReadReveal};
use super::Strength;

use crate::bot::{Bot, ExpertBot};
use crate::read;
use crate::rules::{default_ruleset, RuleConfig};
use crate::state::{apply_trusted, start_hand, Phase, Seat};
use crate::tile::Tile;

use super::common::{effective_shanten, expand_counts, mixed_seed, sorted_first_tiles};

/// 对单个牌局尝试构造对手推测题：推进到本家出牌且牌河足够，校验答案唯一后返回。
fn try_read(seed: u64, rules: &RuleConfig, bot: &ExpertBot, f: ReadFilter) -> Option<ReadQuestion> {
    let ReadFilter {
        min_discards,
        max_best,
        require_heuristic,
        allow_ties,
        tight,
        ..
    } = f;
    let mut st = start_hand(rules.id.as_str(), seed, None, 0);
    let mut steps = 0;
    let mut at_our_turn = false;
    while st.phase != Phase::Settled && steps < 400 {
        if matches!(st.phase, Phase::Discard)
            && st.current == Seat(0)
            && st.discards_total >= min_discards
        {
            at_our_turn = true;
            break;
        }
        let Some(seat) = st.acting_seat() else { break };
        let action = bot.choose(&st, rules, seat);
        if apply_trusted(&mut st, rules, seat, action).is_err() {
            break;
        }
        steps += 1;
    }
    if !at_our_turn {
        return None;
    }
    let own = st.player(Seat(0));
    if own.hand_view().structural_tiles() != 14 {
        return None;
    }
    // 题面只展示本家 14 张暗手：本家已副露的牌局先跳过，避免题面要额外展示本家副露
    if !own.melds.is_empty() {
        return None;
    }
    let mut rows: Vec<(Seat, i8)> = Vec::new();
    for seat in [Seat(1), Seat(2), Seat(3)] {
        let p = st.player(seat);
        if p.hand_view().structural_tiles() != 13 {
            return None;
        }
        // 报听是明牌线索，会让题目失去推测意义，直接换一局
        if p.declared_ting {
            return None;
        }
        // 三家都必须有牌河可读
        if p.discards.is_empty() {
            return None;
        }
        rows.push((seat, effective_shanten(&p.hand, p.meld_count())));
    }
    let mut sorted = rows.clone();
    sorted.sort_by_key(|r| r.1);
    let best = sorted[0].1;
    let second = sorted[1].1;
    // 要求还没人和牌、最优家尚未听牌或刚听；默认要求答案唯一（不重：不允许并列最小）。
    // 仅最后的兜底轮允许并列（此时取牌序最小者为答案），避免搜索失败。
    if !(0..=max_best).contains(&best) || (!allow_ties && second <= best) {
        return None;
    }
    {
        let answer_index = rows.iter().position(|r| r.1 == best).unwrap();
        // 先按公开信息定类并做强度筛选，避免为不合格的局付蒙特卡洛采样的代价
        let melds: Vec<usize> = rows
            .iter()
            .map(|&(s, _)| st.player(s).melds.len())
            .collect();
        let discards: Vec<Vec<Tile>> = rows
            .iter()
            .map(|&(s, _)| st.player(s).discards.iter().map(|d| d.tile).collect())
            .collect();
        let other_max = melds
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != answer_index)
            .map(|(_, &m)| m)
            .max()
            .unwrap_or(0);
        let cue = cue_label(melds[answer_index], other_max, &discards[answer_index]);
        if !f.cue.allows(cue) {
            return None;
        }
        // 收紧档：答案与次优必须只差 1 向听（差距越大越靠一眼看，不算读牌）
        if tight && second - best != 1 {
            return None;
        }
        let table_read = read::read_table(&st, Seat(0));
        // 质量：公开信息启发式（读牌模型）给出的听牌可能性最高者必须与真实答案一致，
        // 保证题目是“有据可推”的典型局面，而不是靠猜。
        if require_heuristic {
            let heuristic_best = table_read
                .opponents
                .iter()
                .max_by_key(|o| o.tenpai_score)
                .map(|o| o.seat);
            if heuristic_best != Some(rows[answer_index].0) {
                return None;
            }
        }
        let reveal_of = |seat: Seat, sh: i8| -> ReadReveal {
            let p = st.player(seat);
            let r = table_read.opponents.iter().find(|o| o.seat == seat);
            ReadReveal {
                name: r
                    .map(|x| x.name.clone())
                    .unwrap_or_else(|| format!("座位{}", seat.0)),
                seat,
                hand: expand_counts(&p.hand),
                melds: p.melds.iter().map(|m| (m.kind, m.tile)).collect(),
                shanten: sh,
                declared_ting: p.declared_ting,
                tenpai_score: r.map(|x| x.tenpai_score).unwrap_or(0),
                tenpai_label: r.map(|x| x.tenpai_label.to_string()).unwrap_or_default(),
                notes: r.map(|x| x.notes.clone()).unwrap_or_default(),
            }
        };
        let reveals: Vec<ReadReveal> = rows.iter().map(|&(seat, sh)| reveal_of(seat, sh)).collect();
        let opponents: Vec<ReadOpponentInfo> = rows
            .iter()
            .map(|&(seat, _)| {
                let p = st.player(seat);
                let r = table_read.opponents.iter().find(|o| o.seat == seat);
                ReadOpponentInfo {
                    seat,
                    name: r
                        .map(|x| x.name.clone())
                        .unwrap_or_else(|| format!("座位{}", seat.0)),
                    melds: p.melds.iter().map(|m| (m.kind, m.tile)).collect(),
                    discards: p.discards.iter().map(|d| d.tile).collect(),
                    declared_ting: p.declared_ting,
                    has_pass: p.has_pass,
                    hand_count: p.hand.total() as u8,
                }
            })
            .collect();
        // 题型标签：按可读线索分类（副露领先 / 牌河缺色 / 牌河线索），与筛选用的同一套判定
        let pattern = if best == 0 {
            format!("{} · 已听牌", cue)
        } else {
            cue.to_string()
        };
        Some(ReadQuestion {
            tiles: expand_counts(&own.hand),
            opponents,
            wall_remaining: st.wall_remaining().min(255) as u8,
            discards_total: st.discards_total,
            answer_index,
            reveals,
            pattern,
        })
    }
}

/// 按公开信息线索给读牌题分类标注。
/// `ans_melds` 是答案家的副露组数，`other_max` 是其余两家的最大副露组数，
/// `ans_discards` 是答案家的牌河。
fn cue_label(ans_melds: usize, other_max: usize, ans_discards: &[Tile]) -> &'static str {
    if ans_melds > 0 && ans_melds > other_max {
        return "副露领先";
    }
    let mut suit_discards = [0u32; 3];
    for t in ans_discards {
        if t.is_suited() {
            suit_discards[t.suit_index() as usize] += 1;
        }
    }
    let total: u32 = suit_discards.iter().sum();
    if total >= 4 && suit_discards.iter().any(|&c| c == 0) {
        return "牌河缺色";
    }
    "牌河线索"
}

/// 读牌题允许出现哪一类线索（难度维度：副露最直观，牌河要数着看）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadCue {
    Any,
    /// 只出「副露领先」：谁碰杠多谁最危险，一眼可判断
    MeldLead,
    /// 只出「牌河缺色 / 牌河线索」：没有副露优势可看，必须读牌河
    RiverOnly,
}

impl ReadCue {
    fn allows(self, cue: &str) -> bool {
        match self {
            ReadCue::Any => true,
            ReadCue::MeldLead => cue == "副露领先",
            ReadCue::RiverOnly => cue != "副露领先",
        }
    }
}

/// 单个牌局能否成为读牌题的筛选条件。
#[derive(Clone, Copy, Debug)]
struct ReadFilter {
    /// 牌河总张数下限
    min_discards: u32,
    /// 答案家向听上限
    max_best: i8,
    /// 要求读牌启发式与真值一致（题目「有据可推」）
    require_heuristic: bool,
    /// 允许并列最小（最后的兜底轮）
    allow_ties: bool,
    cue: ReadCue,
    /// 要求答案与次优只差 1 向听
    tight: bool,
}

/// 出对手推测题：用专家 Bot 推进到中盘并轮到本家，隐藏三家手牌，
/// 问「谁的手牌最接近听牌」。作答后揭示三家真实手牌与向听。
/// 多轮搜索：先挑中盘（牌河 ≥16 张、最优 ≤2 向听、读牌启发式与真值一致），再逐轮放宽，
/// 既保证题面不出错，也保证题目是“有据可推”的典型局面。
pub fn generate_read(seed: u64) -> ReadQuestion {
    generate_read_at(seed, Strength(4))
}

/// 强度版（兼容旧调用，使用默认规则预设）。
pub fn generate_read_at(seed: u64, s: Strength) -> ReadQuestion {
    generate_read_at_with(seed, s, default_ruleset())
}

/// 强度版 + 指定规则预设：低强度只出「副露领先」（一眼可判断），高强度必须读牌河，
/// 第 7 档再要求答案与次优只差 1 向听。
pub fn generate_read_at_with(seed: u64, s: Strength, rules: &RuleConfig) -> ReadQuestion {
    let bot = ExpertBot::default();
    let loose = ReadFilter {
        min_discards: 0,
        max_best: 8,
        require_heuristic: false,
        allow_ties: true,
        cue: ReadCue::Any,
        tight: false,
    };
    let mut passes: Vec<ReadFilter> = Vec::new();
    if s.easy() {
        passes.push(ReadFilter {
            min_discards: 16,
            max_best: 3,
            require_heuristic: true,
            allow_ties: false,
            cue: ReadCue::MeldLead,
            tight: false,
        });
        passes.push(ReadFilter {
            min_discards: 8,
            max_best: 4,
            require_heuristic: true,
            allow_ties: false,
            cue: ReadCue::MeldLead,
            tight: false,
        });
        passes.push(ReadFilter {
            min_discards: 16,
            max_best: 2,
            require_heuristic: true,
            allow_ties: false,
            cue: ReadCue::Any,
            tight: false,
        });
    } else if s.hard() {
        let tight = s.deep();
        passes.push(ReadFilter {
            min_discards: 16,
            max_best: 2,
            require_heuristic: true,
            allow_ties: false,
            cue: ReadCue::RiverOnly,
            tight,
        });
        passes.push(ReadFilter {
            min_discards: 8,
            max_best: 3,
            require_heuristic: true,
            allow_ties: false,
            cue: ReadCue::RiverOnly,
            tight,
        });
        passes.push(ReadFilter {
            min_discards: 16,
            max_best: 2,
            require_heuristic: true,
            allow_ties: false,
            cue: ReadCue::Any,
            tight: false,
        });
    } else {
        passes.push(ReadFilter {
            min_discards: 16,
            max_best: 2,
            require_heuristic: true,
            allow_ties: false,
            cue: ReadCue::Any,
            tight: false,
        });
        passes.push(ReadFilter {
            min_discards: 8,
            max_best: 3,
            require_heuristic: true,
            allow_ties: false,
            cue: ReadCue::Any,
            tight: false,
        });
    }
    passes.push(ReadFilter {
        min_discards: 2,
        max_best: 6,
        require_heuristic: false,
        allow_ties: false,
        cue: ReadCue::Any,
        tight: false,
    });
    passes.push(loose);
    for (round, &f) in passes.iter().enumerate() {
        for offset in 0..240u64 {
            let mixed = mixed_seed(seed, offset + round as u64 * 50_000);
            if let Some(q) = try_read(mixed, rules, &bot, f) {
                return q;
            }
        }
    }
    // 全部轮次共 1400+ 局模拟仍失败（概率极低）：返回最小的降级题面而非 panic，
    // 前端读到 opponents 为空会提示换一题。
    ReadQuestion {
        tiles: sorted_first_tiles(seed, 14),
        opponents: Vec::new(),
        wall_remaining: 0,
        discards_total: 0,
        answer_index: 0,
        reveals: Vec::new(),
        pattern: "牌河线索".into(),
    }
}

/// 对手推测判分：选中最接近听牌的那一家即对，揭示三家真实手牌。
pub fn grade_read(q: &ReadQuestion, chosen_index: usize) -> ReadFeedback {
    let correct = chosen_index == q.answer_index;
    let name_of = |i: usize| -> String {
        q.opponents
            .get(i)
            .map(|o| o.name.clone())
            .unwrap_or_else(|| format!("第{}家", i + 1))
    };
    let answer_name = name_of(q.answer_index);
    let shanten_desc = |sh: i8| -> String {
        if sh < 0 {
            "已和牌".to_string()
        } else if sh == 0 {
            "已听牌（0 向听）".to_string()
        } else {
            format!("{} 向听", sh)
        }
    };
    let reveal_desc = q
        .reveals
        .iter()
        .map(|r| {
            let structural = r.hand.len() + 3 * r.melds.len();
            if r.declared_ting {
                format!("{} {}（已报听）", r.name, shanten_desc(r.shanten))
            } else {
                format!(
                    "{} {}（{} 张）",
                    r.name,
                    shanten_desc(r.shanten),
                    structural
                )
            }
        })
        .collect::<Vec<_>>()
        .join("；");
    let cues: Vec<String> = q
        .reveals
        .iter()
        .map(|r| {
            if r.notes.is_empty() {
                format!("{}：公开信息看不出明显倾向", r.name)
            } else {
                format!("{}：{}", r.name, r.notes.join("；"))
            }
        })
        .collect();
    let message = if correct {
        format!(
            "判断正确！{} 的手牌最接近听牌。三家真实向听：{}。公开信息线索——{}。",
            answer_name,
            reveal_desc,
            cues.join(" | ")
        )
    } else {
        format!(
            "{} 才是最接近听牌的一家（三家真实向听：{}）。公开信息线索——{}。",
            answer_name,
            reveal_desc,
            cues.join(" | ")
        )
    };
    ReadFeedback {
        correct,
        chosen_index,
        answer_index: q.answer_index,
        reveals: q.reveals.clone(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::TileCounts;

    #[test]
    fn read_question_reveals_three_hidden_hands() {
        for seed in 0..6u64 {
            let q = generate_read(seed);
            assert_eq!(q.tiles.len(), 14);
            assert_eq!(q.opponents.len(), 3);
            assert_eq!(q.reveals.len(), 3);
            assert!(q.answer_index < 3);
            assert!(
                ["副露领先", "牌河缺色", "牌河线索"]
                    .iter()
                    .any(|p| q.pattern.starts_with(p)),
                "seed={seed} 题型标签不合法: {}",
                q.pattern
            );
            // 本家手牌物理合法
            let own = TileCounts::of(&q.tiles);
            assert!(own.0.iter().all(|&c| c <= 4), "seed={seed} 本家超发牌");
            let best = q.reveals[q.answer_index].shanten;
            assert_eq!(q.reveals[q.answer_index].shanten, best);
            for (i, r) in q.reveals.iter().enumerate() {
                if i != q.answer_index {
                    assert!(r.shanten > best, "答案应唯一最小: {:?}", q.reveals);
                }
                // 隐藏手牌物理合法（暗手 + 副露同牌种不超过 4 张）
                let mut seen = TileCounts::of(&r.hand);
                for (kind, t) in &r.melds {
                    let copies = if kind.is_gang() { 4 } else { 3 };
                    for _ in 0..copies {
                        seen.add(*t);
                    }
                }
                assert!(
                    seen.0.iter().all(|&c| c <= 4),
                    "seed={seed} 揭示手牌出现超发牌"
                );
            }
            for (i, o) in q.opponents.iter().enumerate() {
                assert!(!o.discards.is_empty(), "三家都应有牌河可读");
                assert!(o.hand_count <= 13);
                assert!(!o.declared_ting, "报听局面不应出成题目（会直接送分）");
                assert_eq!(o.seat, Seat(i as u8 + 1));
                assert_eq!(o.name, ["下家", "对家", "上家"][i]);
            }
            // 公开信息与实际揭示一致
            for (o, r) in q.opponents.iter().zip(q.reveals.iter()) {
                assert_eq!(o.seat, r.seat);
                assert_eq!(o.melds.len(), r.melds.len());
                assert_eq!(o.declared_ting, r.declared_ting);
            }
            let fb = grade_read(&q, q.answer_index);
            assert!(fb.correct);
            assert!(fb.message.contains("向听"));
            let wrong = (q.answer_index + 1) % 3;
            assert!(!grade_read(&q, wrong).correct);
            // 同 seed 同题（可复现）
            if seed == 0 {
                let q2 = generate_read(seed);
                assert_eq!(q2.tiles, q.tiles);
                assert_eq!(q2.answer_index, q.answer_index);
                assert_eq!(q2.opponents.len(), 3);
            }
        }
    }
}
