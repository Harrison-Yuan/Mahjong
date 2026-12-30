//! 新手专项练习出题与判分：
//! - 向听判断：13 张随机手牌，选择向听数，反馈给出 (面子, 搭子, 将) 公式拆解；
//! - 快速下叫：14 张手牌，选择要打出的牌，反馈是否保持最快向听 + 最大进张，并列出全部候选。

use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::advisor;
use crate::bot::{Bot, ExpertBot};
use crate::decompose::decompose_all;
use crate::fan::{self, ScoreLineKind, ScoreSheet, WinFlags};
use crate::hand::{HandView, MeldKind};
use crate::read;
use crate::rules::{default_ruleset, RuleConfig};
use crate::route;
use crate::shanten::{self, StandardBreakdown};
use crate::state::{apply_trusted, start_hand, Phase, Seat};
use crate::tenpai;
use crate::tile::{Tile, TileCounts, KIND_COUNT, SUITED_KINDS};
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
    /// 数进张：指定弃牌后有多少张有效牌
    Ukeire,
    /// 听口识别：听牌手牌的全部和牌张
    Waits,
    /// 算番与门槛：和牌番数与能否点胡
    Fan,
    /// 对手推测：三家谁最接近听牌
    Read,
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
pub struct UkeireQuestion {
    /// 14 张手牌（已排序）
    pub tiles: Vec<Tile>,
    /// 指定要打出的牌
    pub discard: Tile,
    pub shanten_after: i8,
    /// 正确答案：打完后有效牌剩余总枚数
    pub answer_total: u16,
    /// 有效牌明细（牌, 剩余枚数）
    pub effective: Vec<(Tile, u16)>,
    /// 4 个数字选项（含正确答案，升序）
    pub options: Vec<u16>,
    /// 同样最优（同向听且进张最多）的其他弃牌
    pub best_discards: Vec<Tile>,
    /// 题型标签（好形 / 普通 / 愚形 / 复合形取舍）
    pub pattern: String,
}

#[derive(Clone, Debug)]
pub struct UkeireFeedback {
    pub correct: bool,
    pub chosen: u16,
    pub answer_total: u16,
    pub effective: Vec<(Tile, u16)>,
    pub best_discards: Vec<Tile>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct WaitsQuestion {
    /// 13 张听牌手牌（已排序）
    pub tiles: Vec<Tile>,
    /// 全部和牌张及理论剩余枚数
    pub waits: Vec<(Tile, u16)>,
    /// 题型标签（两面听 / 双碰听 / 嵌张听 / 边张听 / 单钓听 / 七对单钓 / 三面听 / 四面听）
    pub pattern: String,
}

#[derive(Clone, Debug)]
pub struct WaitsFeedback {
    pub correct: bool,
    pub chosen: Vec<Tile>,
    pub waits: Vec<(Tile, u16)>,
    /// 漏选的正确和牌张
    pub missed: Vec<Tile>,
    /// 多选的非和牌张
    pub extra: Vec<Tile>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct FanQuestion {
    /// 14 张和牌手牌（已排序）
    pub tiles: Vec<Tile>,
    pub win_tile: Tile,
    pub self_draw: bool,
    pub has_pass: bool,
    /// 正确答案：按题面口径的总番数
    pub answer_fan: u32,
    /// 4 个番数选项（含正确答案，升序）
    pub options: Vec<u32>,
    pub sheet: ScoreSheet,
    /// 题型标签（本手的主番名，如 平胡 / 清龙背）
    pub pattern: String,
}

#[derive(Clone, Debug)]
pub struct FanFeedback {
    pub correct: bool,
    pub chosen: u32,
    pub answer_fan: u32,
    pub sheet: ScoreSheet,
    pub can_win_by_discard: bool,
    pub can_win_by_self_draw: bool,
    pub gate_reason: Option<String>,
    pub message: String,
}

/// 读牌题：对手公开信息（牌河、副露、是否报听/有豆）。
#[derive(Clone, Debug)]
pub struct ReadOpponentInfo {
    pub seat: Seat,
    /// 相对本家的称呼：下家 / 对家 / 上家
    pub name: String,
    pub melds: Vec<(MeldKind, Tile)>,
    pub discards: Vec<Tile>,
    pub declared_ting: bool,
    pub has_pass: bool,
    /// 暗手张数（不展示手牌）
    pub hand_count: u8,
}

/// 作答后揭示的单家真实情况。
#[derive(Clone, Debug)]
pub struct ReadReveal {
    pub name: String,
    pub seat: Seat,
    pub hand: Vec<Tile>,
    pub melds: Vec<(MeldKind, Tile)>,
    /// 真实向听（标准型 / 七对取低）
    pub shanten: i8,
    pub declared_ting: bool,
    /// 公开信息启发式给出的听牌可能性 0..=100
    pub tenpai_score: u8,
    pub tenpai_label: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ReadQuestion {
    /// 本家 14 张手牌
    pub tiles: Vec<Tile>,
    /// 三家对手公开信息，按 下家 / 对家 / 上家 排列
    pub opponents: Vec<ReadOpponentInfo>,
    pub wall_remaining: u8,
    pub discards_total: u32,
    /// 正确答案：opponents 下标
    pub answer_index: usize,
    /// 隐藏信息：作答后揭示
    pub reveals: Vec<ReadReveal>,
    /// 题型标签（副露领先 / 牌河缺色 / 牌河线索，可带“已听牌”）
    pub pattern: String,
}

#[derive(Clone, Debug)]
pub struct ReadFeedback {
    pub correct: bool,
    pub chosen_index: usize,
    pub answer_index: usize,
    pub reveals: Vec<ReadReveal>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub enum Drill {
    Shanten(ShantenQuestion),
    Discard(DiscardQuestion),
    Route(RouteQuestion),
    Ukeire(UkeireQuestion),
    Waits(WaitsQuestion),
    Fan(FanQuestion),
    Read(ReadQuestion),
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
        DrillKind::Ukeire => Drill::Ukeire(generate_ukeire(seed)),
        DrillKind::Waits => Drill::Waits(generate_waits(seed)),
        DrillKind::Fan => Drill::Fan(generate_fan(seed)),
        DrillKind::Read => Drill::Read(generate_read(seed)),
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

fn expand_counts(counts: &TileCounts) -> Vec<Tile> {
    let mut out = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        for _ in 0..counts.count(Tile(kind)) {
            out.push(Tile(kind));
        }
    }
    out
}

/// 把 (seed, 搜索偏移) 混成独立牌局号：避免相邻 seed 因收下同一偏移而重复出题。
fn mixed_seed(seed: u64, offset: u64) -> u64 {
    let mut z = seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(offset.wrapping_mul(0x2545_F491_4F6C_DD1D));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 生成 4 个数字选项：正确答案 + 按 `deltas` 顺序取 3 个干扰值，去重后升序。
fn numeric_options(answer: u32, deltas: &[i32], count: usize) -> Vec<u32> {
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
const UKEIRE_FALLBACK_TILES: [u8; 14] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 22, 26,
];

/// 出数进张题：指定最优弃牌，问打完后还剩多少张有效牌。
pub fn generate_ukeire(seed: u64) -> UkeireQuestion {
    for offset in 0..20000u64 {
        let tiles = sorted_first_tiles(mixed_seed(seed, offset), 14);
        if let Some(q) = build_ukeire(&tiles, true) {
            return q;
        }
    }
    for offset in 0..20000u64 {
        let tiles = sorted_first_tiles(mixed_seed(seed, offset + 100_000), 14);
        if let Some(q) = build_ukeire(&tiles, false) {
            return q;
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

/// 在指定花色池里随机加一组顺子，保证任何牌种不超过 4 张。
fn add_random_sequence(rng: &mut ChaCha8Rng, suits: &[u8], counts: &mut TileCounts) -> bool {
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
fn add_random_triplet(rng: &mut ChaCha8Rng, suits: &[u8], counts: &mut TileCounts) -> bool {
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
fn add_random_meld(rng: &mut ChaCha8Rng, suits: &[u8], counts: &mut TileCounts) -> bool {
    if rng.gen_bool(0.5) {
        add_random_sequence(rng, suits, counts)
    } else {
        add_random_triplet(rng, suits, counts)
    }
}

/// 在指定花色池里随机加一对将牌，返回将牌牌种。
fn add_random_pair(rng: &mut ChaCha8Rng, suits: &[u8], counts: &mut TileCounts) -> Option<Tile> {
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
    let rules = default_ruleset();
    let want = WAIT_PATTERNS[(seed % WAIT_PATTERNS.len() as u64) as usize];
    for attempt in 0..200u64 {
        let mut rng = ChaCha8Rng::seed_from_u64(
            seed.wrapping_mul(7919).wrapping_add(attempt).wrapping_add(1),
        );
        let Some(tiles) = shaped_multi_wait(&mut rng, want) else {
            continue;
        };
        if let Some(q) = build_waits(&tiles, &rules) {
            if q.pattern == want {
                return q;
            }
        }
    }
    // 兜底：随机听牌手牌，题型按实际形状标注
    for offset in 0..20000u64 {
        let tiles = sorted_first_tiles(mixed_seed(seed, offset + 200_000), 13);
        if let Some(q) = build_waits(&tiles, &rules) {
            return q;
        }
    }
    let fallback: Vec<Tile> = WAITS_FALLBACK_TILES.iter().map(|&i| Tile(i)).collect();
    build_waits(&fallback, &rules).expect("固定兜底听口题必须成立")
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
    let labels = |ts: &[Tile]| {
        ts.iter()
            .map(|t| t.label())
            .collect::<Vec<_>>()
            .join("、")
    };
    let message = if correct {
        format!("全对！这手牌听 {}（剩余张数已扣除自己手里的牌）。", wait_desc)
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
    let rules = default_ruleset();
    let n = FAN_TARGETS.len() as u64;
    let want = FAN_TARGETS[(seed % n) as usize];
    let self_draw = (seed / n) % 2 == 1;
    let has_pass = (seed / (2 * n)) % 2 == 1;
    let pattern = rules
        .main_fan(want)
        .map(|f| f.name.clone())
        .unwrap_or_else(|| want.to_string());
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
        tiles,
        win_tile: Tile(9),
        self_draw,
        has_pass,
        answer_fan: sheet.fan_total,
        options: numeric_options(sheet.fan_total, &[1, 2, 4], 4),
        sheet,
        pattern: "平胡".into(),
    }
}

/// 算番题判分：总番数对即对，并给出番种明细与门槛结论。
pub fn grade_fan(q: &FanQuestion, chosen: u32) -> FanFeedback {
    let correct = chosen == q.answer_fan;
    let detail = q
        .sheet
        .lines
        .iter()
        .map(|l| format!("{}+{}", l.label, l.value))
        .collect::<Vec<_>>()
        .join("、");
    let gate = if q.self_draw {
        format!(
            "自摸不受门槛限制（自摸口径 {} 番 ≥ 1 番）。",
            q.answer_fan
        )
    } else if q.has_pass {
        "有豆（通行证）：点胡不限番，任何番型都能胡。".to_string()
    } else if q.sheet.can_win_by_discard {
        format!(
            "无豆点胡需 ≥5 番：这手 {} 番达标，可以点胡。",
            q.answer_fan
        )
    } else {
        format!(
            "无豆点胡需 ≥5 番：这手只有 {} 番，不能点胡，只能自摸或先做杠拿通行证。",
            q.answer_fan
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

fn effective_shanten(counts: &TileCounts, melds: u8) -> i8 {
    let std = shanten::shanten(counts, melds);
    let sp = shanten::shanten_seven_pairs(counts, melds).unwrap_or(8);
    std.min(sp)
}

/// 对单个牌局尝试构造对手推测题：推进到本家出牌且牌河足够，校验答案唯一后返回。
fn try_read(
    seed: u64,
    rules: &RuleConfig,
    bot: &ExpertBot,
    min_discards: u32,
    max_best: i8,
    require_heuristic: bool,
    allow_ties: bool,
) -> Option<ReadQuestion> {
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
                name: r.map(|x| x.name.clone()).unwrap_or_else(|| format!("座位{}", seat.0)),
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
                    name: r.map(|x| x.name.clone()).unwrap_or_else(|| format!("座位{}", seat.0)),
                    melds: p.melds.iter().map(|m| (m.kind, m.tile)).collect(),
                    discards: p.discards.iter().map(|d| d.tile).collect(),
                    declared_ting: p.declared_ting,
                    has_pass: p.has_pass,
                    hand_count: p.hand.total() as u8,
                }
            })
            .collect();
        // 题型标签：按可读线索分类（副露领先 / 牌河缺色 / 牌河线索）
        let cue = read_pattern(&opponents, answer_index);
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
fn read_pattern(opponents: &[ReadOpponentInfo], answer_index: usize) -> &'static str {
    let ans = &opponents[answer_index];
    let max_other_melds = opponents
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != answer_index)
        .map(|(_, o)| o.melds.len())
        .max()
        .unwrap_or(0);
    if !ans.melds.is_empty() && ans.melds.len() > max_other_melds {
        return "副露领先";
    }
    let mut suit_discards = [0u32; 3];
    for t in &ans.discards {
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

/// 出对手推测题：用专家 Bot 推进到中盘并轮到本家，隐藏三家手牌，
/// 问「谁的手牌最接近听牌」。作答后揭示三家真实手牌与向听。
/// 三轮搜索：先挑中盘（牌河 ≥16 张、最优 ≤2 向听、读牌启发式与真值一致），再逐轮放宽，
/// 既保证题面不出错，也保证题目是“有据可推”的典型局面。
pub fn generate_read(seed: u64) -> ReadQuestion {
    let rules = default_ruleset();
    let bot = ExpertBot::default();
    // (牌河下限, 最优向听上限, 要求读牌启发式与真值一致, 允许并列)
    let passes: [(u32, i8, bool, bool); 4] = [
        (16, 2, true, false),
        (8, 3, true, false),
        (2, 6, false, false),
        (0, 8, false, true),
    ];
    for (round, &(min_discards, max_best, require_heuristic, allow_ties)) in
        passes.iter().enumerate()
    {
        for offset in 0..240u64 {
            let s = mixed_seed(seed, offset + round as u64 * 50_000);
            if let Some(q) = try_read(s, &rules, &bot, min_discards, max_best, require_heuristic, allow_ties)
            {
                return q;
            }
        }
    }
    // 四轮共 960 局模拟仍失败（概率极低）：返回最小的降级题面而非 panic，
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
            assert_eq!(shanten::shanten(&after, 0), 1, "seed={seed} 打后应为 1 向听");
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

    #[test]
    fn waits_question_lists_all_winning_tiles() {
        for seed in 0..40u64 {
            let q = generate_waits(seed);
            assert_eq!(q.tiles.len(), 13);
            assert!((1..=4).contains(&q.waits.len()), "seed={seed} 应出典型听口题");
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
            assert_eq!(q.waits, expected, "seed={seed} 和牌张必须与暴力枚举完全一致");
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
                q.sheet.lines.iter().map(|l| l.id.as_str()).collect::<Vec<_>>()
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
