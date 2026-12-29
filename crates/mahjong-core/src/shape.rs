//! 复合形（牌效率形状）识别与策略解释。
//!
//! 覆盖同花色 3~5 张的所有复合形：
//! - 3 张：134/245/...（跳张两面形）、124/235/...（镜像形）、135/246/...（双嵌形）、
//!   对子挂邻张（223/233 等）；
//! - 4 张：四连形、中膨形、对子+搭子形、双对子、刻子挂邻张；
//! - 5 张：五连形（12345..56789）、面子+对子/搭子形，以及其他局部复合形。
//!
//! 所有策略都基于“拆法枚举 + 进张/质量评估”自动生成，不按具体牌名写死特例。

use crate::shanten;
use crate::tile::{Tile, TileCounts};

/// 复合形家族（按牌结构分类，与花色无关）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeFamily {
    /// x, x+2, x+3：跳张两面形（134/245/356/467/578/689）
    TwoSidedCompound,
    /// x, x+1, x+3：镜像形（124/235/346/457/568/679）
    GapOneCompound,
    /// x, x+2, x+4：双嵌形（135/246/357/468/579）
    DoubleGap,
    /// 对子挂邻张（223/233 等）
    PairAdjacent,
    /// 四连形（1234..6789）
    FourRun,
    /// 中膨形（x, x+1, x+1, x+2，如 3445）
    Nakapan,
    /// 对子 + 搭子形（如 2234、2245、2344）
    PairTaatsu,
    /// 双对子（2233、2244 等）
    DoublePair,
    /// 刻子挂邻张（如 2223）
    TripletPlus,
    /// 五连形（12345..56789）
    FiveRun,
    /// 面子（顺子/刻子）+ 对子/搭子形（如 11234、12234、12344）
    MeldPlus,
    /// 其他局部复合形（仍会给出通用拆法建议）
    Other,
}

impl ShapeFamily {
    pub fn name(self) -> &'static str {
        match self {
            ShapeFamily::TwoSidedCompound => "跳张两面形",
            ShapeFamily::GapOneCompound => "镜像两面形",
            ShapeFamily::DoubleGap => "双嵌形",
            ShapeFamily::PairAdjacent => "对子挂邻张",
            ShapeFamily::FourRun => "四连形",
            ShapeFamily::Nakapan => "中膨形",
            ShapeFamily::PairTaatsu => "对子+搭子形",
            ShapeFamily::DoublePair => "双对子",
            ShapeFamily::TripletPlus => "刻子挂邻张",
            ShapeFamily::FiveRun => "五连形",
            ShapeFamily::MeldPlus => "面子+对子/搭子形",
            ShapeFamily::Other => "局部复合形",
        }
    }
}

/// 一条复合形策略说明。
#[derive(Clone, Debug)]
pub struct ShapeGuide {
    pub family: ShapeFamily,
    pub name: String,
    /// 形状包含的点数（已排序，含重复）
    pub ranks: Vec<u8>,
    /// 花色序号 0=万 1=筒 2=条
    pub suit: u8,
    pub note: String,
}

fn rank_label(suit: u8, rank: u8) -> String {
    Tile::from_suited(suit, rank).label()
}

fn ranks_text(suit: u8, ranks: &[u8]) -> String {
    ranks
        .iter()
        .map(|&r| rank_label(suit, r))
        .collect::<Vec<_>>()
        .join("、")
}

fn group_text(suit: u8, ranks: &[u8]) -> String {
    ranks
        .iter()
        .map(|&r| rank_label(suit, r))
        .collect::<Vec<_>>()
        .join("")
}

fn taatsu_kind(a: u8, b: u8) -> &'static str {
    if a == b {
        return "对子搭";
    }
    shanten::taatsu_label(&[Tile::from_suited(0, a), Tile::from_suited(0, b)])
}

fn taatsu_static_quality(a: u8, b: u8) -> i32 {
    match taatsu_kind(a, b) {
        "两面" => 40,
        "对子搭" => 30,
        "嵌张" => 20,
        "边张" => 10,
        _ => 5,
    }
}

fn centrality(rank: u8) -> i32 {
    match rank {
        5 => 4,
        4 | 6 => 3,
        3 | 7 => 2,
        2 | 8 => 1,
        _ => 0,
    }
}

fn taatsu_waits(a: u8, b: u8) -> Vec<u8> {
    if a == b {
        return vec![a];
    }
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    match hi - lo {
        1 => {
            let mut out = Vec::new();
            if lo > 1 {
                out.push(lo - 1);
            }
            if hi < 9 {
                out.push(hi + 1);
            }
            out
        }
        2 => vec![lo + 1],
        _ => Vec::new(),
    }
}

fn remaining_of(suit_counts: &[u8; 9], ranks: &[u8]) -> u16 {
    ranks
        .iter()
        .map(|&r| 4u8.saturating_sub(suit_counts[(r - 1) as usize]) as u16)
        .sum()
}

fn missing_upgrade_rank(ranks: &[u8]) -> Option<u8> {
    if ranks.len() != 3 {
        return None;
    }
    for m in 1..=9u8 {
        if ranks.contains(&m) {
            continue;
        }
        let mut r = ranks.to_vec();
        r.push(m);
        r.sort_unstable();
        if r[3] - r[0] == 3 && r.windows(2).all(|w| w[1] == w[0] + 1) {
            return Some(m);
        }
    }
    None
}

fn cn_count(n: usize) -> &'static str {
    match n {
        2 => "两",
        3 => "三",
        4 => "四",
        _ => "多",
    }
}

// ---------------------------------------------------------------------------
// 局部拆法枚举
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct Split {
    melds: Vec<Vec<u8>>,
    taatsu: Vec<Vec<u8>>,
    pair: Option<Vec<u8>>,
    floats: Vec<u8>,
}

impl Split {
    fn value(&self) -> i32 {
        2 * self.melds.len() as i32 + self.taatsu.len() as i32 + i32::from(self.pair.is_some())
    }
}

fn canonical(mut s: Split) -> Split {
    for g in s.melds.iter_mut() {
        g.sort_unstable();
    }
    s.melds.sort_unstable();
    for g in s.taatsu.iter_mut() {
        g.sort_unstable();
    }
    s.taatsu.sort_unstable();
    if let Some(p) = s.pair.as_mut() {
        p.sort_unstable();
    }
    s.floats.sort_unstable();
    s
}

fn enumerate_splits(
    c: [u8; 9],
    melds: Vec<Vec<u8>>,
    taatsu: Vec<Vec<u8>>,
    pair: Option<Vec<u8>>,
    floats: Vec<u8>,
    out: &mut Vec<Split>,
) {
    let Some(i) = (0..9).find(|&i| c[i] > 0) else {
        let sp = canonical(Split {
            melds,
            taatsu,
            pair,
            floats,
        });
        if !out.contains(&sp) {
            out.push(sp);
        }
        return;
    };
    let r = i as u8 + 1;

    // 刻子
    if c[i] >= 3 && melds.len() < 4 {
        let mut nc = c;
        nc[i] -= 3;
        let mut nm = melds.clone();
        nm.push(vec![r, r, r]);
        enumerate_splits(nc, nm, taatsu.clone(), pair.clone(), floats.clone(), out);
    }
    // 顺子
    if r <= 7 && c[i + 1] > 0 && c[i + 2] > 0 && melds.len() < 4 {
        let mut nc = c;
        nc[i] -= 1;
        nc[i + 1] -= 1;
        nc[i + 2] -= 1;
        let mut nm = melds.clone();
        nm.push(vec![r, r + 1, r + 2]);
        enumerate_splits(nc, nm, taatsu.clone(), pair.clone(), floats.clone(), out);
    }
    // 将
    if c[i] >= 2 && pair.is_none() {
        let mut nc = c;
        nc[i] -= 2;
        enumerate_splits(
            nc,
            melds.clone(),
            taatsu.clone(),
            Some(vec![r, r]),
            floats.clone(),
            out,
        );
    }
    // 搭子
    if melds.len() + taatsu.len() < 4 {
        if c[i] >= 2 {
            let mut nc = c;
            nc[i] -= 2;
            let mut nt = taatsu.clone();
            nt.push(vec![r, r]);
            enumerate_splits(nc, melds.clone(), nt, pair.clone(), floats.clone(), out);
        }
        if r < 9 && c[i + 1] > 0 {
            let mut nc = c;
            nc[i] -= 1;
            nc[i + 1] -= 1;
            let mut nt = taatsu.clone();
            nt.push(vec![r, r + 1]);
            enumerate_splits(nc, melds.clone(), nt, pair.clone(), floats.clone(), out);
        }
        if r <= 7 && c[i + 2] > 0 {
            let mut nc = c;
            nc[i] -= 1;
            nc[i + 2] -= 1;
            let mut nt = taatsu.clone();
            nt.push(vec![r, r + 2]);
            enumerate_splits(nc, melds.clone(), nt, pair.clone(), floats.clone(), out);
        }
    }
    // 未用牌
    let mut nc = c;
    nc[i] -= 1;
    let mut nf = floats.clone();
    nf.push(r);
    enumerate_splits(nc, melds.clone(), taatsu.clone(), pair.clone(), nf, out);
}

fn counts_of(ranks: &[u8]) -> [u8; 9] {
    let mut c = [0u8; 9];
    for &r in ranks {
        if (1..=9).contains(&r) {
            c[(r - 1) as usize] += 1;
        }
    }
    c
}

fn all_splits(ranks: &[u8]) -> Vec<Split> {
    let mut out = Vec::new();
    enumerate_splits(counts_of(ranks), Vec::new(), Vec::new(), None, Vec::new(), &mut out);
    out
}

fn max_value(ranks: &[u8]) -> i32 {
    all_splits(ranks).iter().map(Split::value).max().unwrap_or(0)
}

/// 一组同花色牌最多能贡献的“块价值”（面子记 2、搭子 / 将记 1）。
/// 用于判断某次出牌是否真的拆损了复合形：切掉四连形端张会成顺子（价值不变），
/// 切掉中间张则退化为嵌张 + 浮牌（价值下降）。
pub fn block_value(ranks: &[u8]) -> i32 {
    max_value(ranks)
}

fn split_taatsu_wait_sum(sp: &Split, suit_counts: &[u8; 9]) -> u16 {
    sp.taatsu
        .iter()
        .map(|g| {
            let waits = if g[0] == g[1] {
                vec![g[0]]
            } else {
                taatsu_waits(g[0], g[1])
            };
            remaining_of(suit_counts, &waits)
        })
        .sum()
}

fn split_static_score(sp: &Split) -> i32 {
    sp.taatsu
        .iter()
        .map(|g| {
            taatsu_static_quality(g[0], g[1])
                + taatsu_waits(g[0], g[1])
                    .iter()
                    .map(|&r| centrality(r))
                    .sum::<i32>()
        })
        .sum()
}

fn best_split(ranks: &[u8], suit_counts: &[u8; 9]) -> Split {
    let mut splits = all_splits(ranks);
    splits.sort_by(|a, b| {
        b.value()
            .cmp(&a.value())
            .then(b.pair.is_some().cmp(&a.pair.is_some()))
            .then(
                split_taatsu_wait_sum(b, suit_counts)
                    .cmp(&split_taatsu_wait_sum(a, suit_counts)),
            )
            .then(split_static_score(b).cmp(&split_static_score(a)))
    });
    splits
        .into_iter()
        .next()
        .unwrap_or(Split {
            melds: Vec::new(),
            taatsu: Vec::new(),
            pair: None,
            floats: ranks.to_vec(),
        })
}

fn meld_is_triplet(ranks: &[u8]) -> bool {
    ranks.len() == 3 && ranks[0] == ranks[2]
}

fn split_text(suit: u8, sp: &Split) -> String {
    let mut parts = Vec::new();
    for m in &sp.melds {
        parts.push(format!(
            "{}（{}）",
            group_text(suit, m),
            if meld_is_triplet(m) { "刻子" } else { "顺子" }
        ));
    }
    for t in &sp.taatsu {
        parts.push(format!(
            "{}（{}）",
            group_text(suit, t),
            taatsu_kind(t[0], t[1])
        ));
    }
    if let Some(p) = &sp.pair {
        parts.push(format!("对子 {}", group_text(suit, p)));
    }
    if !sp.floats.is_empty() {
        parts.push(format!("未用 {}", ranks_text(suit, &sp.floats)));
    }
    parts.join(" + ")
}

fn improvement_ranks(ranks: &[u8], suit_counts: &[u8; 9]) -> Vec<u8> {
    let base = max_value(ranks);
    let mut out = Vec::new();
    for r in 1..=9u8 {
        if suit_counts[(r - 1) as usize] >= 4 {
            continue;
        }
        let mut next = ranks.to_vec();
        next.push(r);
        next.sort_unstable();
        if max_value(&next) > base {
            out.push(r);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 分类
// ---------------------------------------------------------------------------

fn classify_three(ranks: &[u8]) -> ShapeFamily {
    if ranks.len() != 3 {
        return ShapeFamily::Other;
    }
    let (a, b, c) = (ranks[0], ranks[1], ranks[2]);
    if a == b && b == c {
        return ShapeFamily::Other; // 刻子
    }
    if a == b || b == c {
        let pair = if a == b { a } else { b };
        let single = if a == b { c } else { a };
        if single.abs_diff(pair) == 1 {
            return ShapeFamily::PairAdjacent;
        }
        return ShapeFamily::Other;
    }
    if b == a + 1 && c == b + 1 {
        return ShapeFamily::Other; // 顺子
    }
    if c - a == 3 {
        if b == a + 1 && c == b + 2 {
            return ShapeFamily::GapOneCompound;
        }
        if b == a + 2 && c == b + 1 {
            return ShapeFamily::TwoSidedCompound;
        }
    }
    if b == a + 2 && c == b + 2 {
        return ShapeFamily::DoubleGap;
    }
    ShapeFamily::Other
}

fn classify_four(ranks: &[u8]) -> ShapeFamily {
    if ranks.len() != 4 {
        return ShapeFamily::Other;
    }
    if ranks.windows(2).all(|w| w[1] == w[0] + 1) {
        return ShapeFamily::FourRun;
    }
    let mut freq = [0u8; 10];
    for &r in ranks {
        freq[r as usize] += 1;
    }
    let kinds: Vec<(u8, u8)> = (1..=9u8)
        .filter_map(|r| {
            let n = freq[r as usize];
            if n > 0 {
                Some((r, n))
            } else {
                None
            }
        })
        .collect();
    match kinds.len() {
        1 => ShapeFamily::Other, // 四张同牌
        2 => {
            let (r1, c1) = kinds[0];
            let (r2, c2) = kinds[1];
            if c1 == 2 && c2 == 2 {
                return ShapeFamily::DoublePair;
            }
            if (c1 == 3 && c2 == 1) || (c1 == 1 && c2 == 3) {
                let (tr, sr) = if c1 == 3 { (r1, r2) } else { (r2, r1) };
                if sr.abs_diff(tr) == 1 {
                    return ShapeFamily::TripletPlus;
                }
                return ShapeFamily::Other;
            }
            ShapeFamily::Other
        }
        3 => {
            let pair = kinds.iter().find(|k| k.1 == 2).map(|k| k.0);
            let singles: Vec<u8> = kinds
                .iter()
                .filter(|k| k.1 == 1)
                .map(|k| k.0)
                .collect();
            if let (Some(p), 2) = (pair, singles.len()) {
                let (x, y) = (singles[0], singles[1]);
                let diff = y - x;
                if diff == 2 && p == x + 1 {
                    return ShapeFamily::Nakapan;
                }
                if (diff == 1 || diff == 2) && p != x && p != y {
                    return ShapeFamily::PairTaatsu;
                }
                return ShapeFamily::Other;
            }
            ShapeFamily::Other
        }
        _ => ShapeFamily::Other,
    }
}

fn classify_five(ranks: &[u8]) -> ShapeFamily {
    if ranks.len() != 5 {
        return ShapeFamily::Other;
    }
    if ranks.windows(2).all(|w| w[1] == w[0] + 1) {
        return ShapeFamily::FiveRun;
    }
    let mut freq = [0u8; 10];
    for &r in ranks {
        freq[r as usize] += 1;
    }
    let has_triplet = freq.iter().any(|&n| n >= 3);
    let mut has_run = false;
    for (i, &r) in ranks.iter().enumerate() {
        if i + 2 < ranks.len() && ranks[i + 1] == r + 1 && ranks[i + 2] == r + 2 {
            has_run = true;
            break;
        }
    }
    if has_triplet || has_run {
        return ShapeFamily::MeldPlus;
    }
    ShapeFamily::Other
}

fn classify(ranks: &[u8]) -> ShapeFamily {
    match ranks.len() {
        3 => classify_three(ranks),
        4 => classify_four(ranks),
        5 => classify_five(ranks),
        _ => ShapeFamily::Other,
    }
}

// ---------------------------------------------------------------------------
// 各家族策略说明
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct TripleSplit {
    taatsu: Vec<u8>,
    float: u8,
    waits: Vec<u8>,
    remaining: u16,
    kind: &'static str,
    centrality: i32,
    static_quality: i32,
}

fn three_distinct_splits(ranks: &[u8], suit_counts: &[u8; 9]) -> Vec<TripleSplit> {
    let mut out = Vec::new();
    let pairs = [(0usize, 1usize, 2usize), (0, 2, 1), (1, 2, 0)];
    for &(i, j, k) in &pairs {
        let (a, b) = (ranks[i], ranks[j]);
        let diff = b - a;
        if diff != 1 && diff != 2 {
            continue;
        }
        let waits = taatsu_waits(a, b);
        if waits.is_empty() {
            continue;
        }
        let remaining = remaining_of(suit_counts, &waits);
        let central = waits.iter().map(|&r| centrality(r)).sum::<i32>();
        out.push(TripleSplit {
            taatsu: vec![a, b],
            float: ranks[k],
            waits,
            remaining,
            kind: taatsu_kind(a, b),
            centrality: central,
            static_quality: taatsu_static_quality(a, b),
        });
    }
    out.sort_by(|a, b| {
        b.remaining
            .cmp(&a.remaining)
            .then(b.centrality.cmp(&a.centrality))
            .then(b.static_quality.cmp(&a.static_quality))
            .then(a.taatsu.cmp(&b.taatsu))
    });
    out
}

fn note_three_distinct(
    suit: u8,
    ranks: &[u8],
    suit_counts: &[u8; 9],
    family: ShapeFamily,
) -> Option<String> {
    let cands = three_distinct_splits(ranks, suit_counts);
    let best = cands.first()?;
    let alt = cands.iter().skip(1).find(|c| c.taatsu != best.taatsu);
    let triple_txt = ranks_text(suit, ranks);
    let best_group = group_text(suit, &best.taatsu);
    let best_waits = ranks_text(suit, &best.waits);
    let float_lbl = rank_label(suit, best.float);
    let upgrade = if let Some(m) = missing_upgrade_rank(ranks) {
        format!("，摸 {} 可升级为四连形", rank_label(suit, m))
    } else if family == ShapeFamily::DoubleGap {
        let mut all_waits: Vec<u8> = cands.iter().flat_map(|c| c.waits.clone()).collect();
        all_waits.sort_unstable();
        all_waits.dedup();
        format!("，摸 {} 可成顺子", ranks_text(suit, &all_waits))
    } else {
        String::new()
    };

    let note = match alt {
        Some(alt) if alt.remaining < best.remaining => {
            let alt_group = group_text(suit, &alt.taatsu);
            let alt_waits = ranks_text(suit, &alt.waits);
            let diff = best.remaining - alt.remaining;
            format!(
                "复合形提示：{} 这组按 {}（{}，等 {}，理论剩 {} 张）拆；若拆成 {}（{}，只等 {}，理论剩 {} 张）会少 {} 张进张。{} 暂作未用牌{}。",
                triple_txt,
                best_group,
                best.kind,
                best_waits,
                best.remaining,
                alt_group,
                alt.kind,
                alt_waits,
                alt.remaining,
                diff,
                float_lbl,
                upgrade
            )
        }
        Some(alt) => {
            let alt_group = group_text(suit, &alt.taatsu);
            let alt_waits = ranks_text(suit, &alt.waits);
            let reason = if best.kind != alt.kind {
                format!(
                    "进张数相同（都等 {}，理论剩 {} 张），但 {} 是{}、{} 是{}：{} 保留的两张更靠中间，摸到邻张可改组成两面，{} 升级空间更小",
                    best_waits,
                    best.remaining,
                    best_group,
                    best.kind,
                    alt_group,
                    alt.kind,
                    best_group,
                    alt_group
                )
            } else {
                format!(
                    "进张数相同（各等 {} 与 {}，理论剩 {} 张），但 {} 等 {} 更靠中张，后续更容易靠张成搭",
                    best_waits, alt_waits, best.remaining, best_group, best_waits
                )
            };
            format!(
                "复合形提示：{} 这组按 {}（{}，等 {}，理论剩 {} 张）拆；若拆成 {}（{}），{}。{} 暂作未用牌{}。",
                triple_txt,
                best_group,
                best.kind,
                best_waits,
                best.remaining,
                alt_group,
                alt.kind,
                reason,
                float_lbl,
                upgrade
            )
        }
        None => format!(
            "复合形提示：{} 这组只能按 {}（{}，等 {}，理论剩 {} 张）拆，{} 暂作未用牌{}。",
            triple_txt, best_group, best.kind, best_waits, best.remaining, float_lbl, upgrade
        ),
    };
    Some(note)
}

fn note_pair_adjacent(suit: u8, ranks: &[u8], suit_counts: &[u8; 9]) -> Option<String> {
    let pair_rank = if ranks[0] == ranks[1] {
        ranks[0]
    } else if ranks[1] == ranks[2] {
        ranks[1]
    } else {
        return None;
    };
    let single = if ranks[0] == ranks[1] {
        ranks[2]
    } else {
        ranks[0]
    };
    if single.abs_diff(pair_rank) != 1 {
        return None;
    }
    let (lo, hi) = if pair_rank < single {
        (pair_rank, single)
    } else {
        (single, pair_rank)
    };
    let waits = taatsu_waits(lo, hi);
    if waits.is_empty() {
        return None;
    }
    let rem = remaining_of(suit_counts, &waits);
    let pair_txt = group_text(suit, &[pair_rank, pair_rank]);
    let taatsu_txt = group_text(suit, &[lo, hi]);
    let waits_txt = ranks_text(suit, &waits);
    let pair_lbl = rank_label(suit, pair_rank);
    let single_lbl = rank_label(suit, single);
    Some(format!(
        "对子挂邻张提示：{} 这对 {} 紧挨 {}：可作对子 {}（作将或碰牌） + 浮 {}，也可作 {}（{}，等 {}，理论剩 {} 张） + 浮 {}；摸 {} 成刻子，摸 {} 成顺子，摸 {} 成双对子。优先别拆对子，做将/刻/顺都灵活。",
        ranks_text(suit, ranks),
        pair_txt,
        single_lbl,
        pair_txt,
        single_lbl,
        taatsu_txt,
        taatsu_kind(lo, hi),
        waits_txt,
        rem,
        pair_lbl,
        pair_lbl,
        waits_txt,
        single_lbl
    ))
}

fn note_four_run(suit: u8, ranks: &[u8], suit_counts: &[u8; 9]) -> String {
    let s = ranks[0];
    let t1 = [s, s + 1];
    let t2 = [s + 2, s + 3];
    let mut waits = taatsu_waits(t1[0], t1[1]);
    waits.extend(taatsu_waits(t2[0], t2[1]));
    waits.sort_unstable();
    waits.dedup();
    let rem = remaining_of(suit_counts, &waits);
    let mut ups = Vec::new();
    if s > 1 {
        ups.push(s - 1);
    }
    if s + 4 <= 9 {
        ups.push(s + 4);
    }
    let up_txt = if ups.is_empty() {
        String::new()
    } else {
        format!("摸 {} 可升级为五连形；", ranks_text(suit, &ups))
    };
    format!(
        "四连形提示：{} 连续四张别拆中间张；按两个搭子 {}（{}）+ {}（{}）算，有效牌 {} 共 {} 张（理论剩），向听贡献 2（等价 1 组面子，也可当 2 个搭子）。{}整组保留最灵活。",
        ranks_text(suit, ranks),
        group_text(suit, &t1),
        taatsu_kind(t1[0], t1[1]),
        group_text(suit, &t2),
        taatsu_kind(t2[0], t2[1]),
        ranks_text(suit, &waits),
        rem,
        up_txt
    )
}

fn note_nakapan(suit: u8, ranks: &[u8], suit_counts: &[u8; 9]) -> String {
    let x = ranks[0];
    let t1 = [x, x + 1];
    let t2 = [x + 1, x + 2];
    let mut waits = taatsu_waits(t1[0], t1[1]);
    waits.extend(taatsu_waits(t2[0], t2[1]));
    waits.sort_unstable();
    waits.dedup();
    let rem = remaining_of(suit_counts, &waits);
    format!(
        "中膨形提示：{} 对子夹在中间，优先按两个搭子 {}（{}）+ {}（{}）拆，有效牌 {} 共 {} 张（理论剩），向听贡献 2；不要按 对子 + 嵌张 拆。摸 {} 成刻子，整组保留最灵活。",
        ranks_text(suit, ranks),
        group_text(suit, &t1),
        taatsu_kind(t1[0], t1[1]),
        group_text(suit, &t2),
        taatsu_kind(t2[0], t2[1]),
        ranks_text(suit, &waits),
        rem,
        rank_label(suit, x + 1)
    )
}

fn note_pair_taatsu(suit: u8, ranks: &[u8], suit_counts: &[u8; 9]) -> Option<String> {
    let mut freq = [0u8; 10];
    for &r in ranks {
        freq[r as usize] += 1;
    }
    let pair_rank = (1..=9u8).find(|&r| freq[r as usize] == 2)?;
    let singles: Vec<u8> = (1..=9u8)
        .filter(|&r| freq[r as usize] == 1)
        .collect();
    if singles.len() != 2 {
        return None;
    }
    let (lo, hi) = (singles[0], singles[1]);
    if hi - lo != 1 && hi - lo != 2 {
        return None;
    }
    let waits = taatsu_waits(lo, hi);
    if waits.is_empty() {
        return None;
    }
    let rem = remaining_of(suit_counts, &waits);
    let hit_txt = if waits.contains(&pair_rank) {
        format!("（摸 {} 也可成刻子）", rank_label(suit, pair_rank))
    } else {
        String::new()
    };
    Some(format!(
        "对子+搭子提示：{} 是一对 {} + {}（{}，等 {}，理论剩 {} 张），向听贡献 2（对子作将 1 + 搭子 1）；摸 {} 成顺子{}。保留整组、别拆对子。",
        ranks_text(suit, ranks),
        group_text(suit, &[pair_rank, pair_rank]),
        group_text(suit, &[lo, hi]),
        taatsu_kind(lo, hi),
        ranks_text(suit, &waits),
        rem,
        ranks_text(suit, &waits),
        hit_txt
    ))
}

fn note_double_pair(suit: u8, ranks: &[u8], suit_counts: &[u8; 9]) -> Option<String> {
    let mut freq = [0u8; 10];
    for &r in ranks {
        freq[r as usize] += 1;
    }
    let pairs: Vec<u8> = (1..=9u8)
        .filter(|&r| freq[r as usize] == 2)
        .collect();
    if pairs.len() != 2 {
        return None;
    }
    let (x, y) = (pairs[0], pairs[1]);
    let tag = if y - x == 1 {
        "连对"
    } else if y - x == 2 {
        "隔对"
    } else {
        "双对子"
    };
    let waits = vec![x, y];
    let rem = remaining_of(suit_counts, &waits);
    Some(format!(
        "双对子提示：{} 两对子（{}），留一对作将、另一对作对子搭（碰或摸成刻子）；有效牌 {} 共 {} 张（理论剩）。别拆对子，七对路线也可用。",
        ranks_text(suit, ranks),
        tag,
        ranks_text(suit, &waits),
        rem
    ))
}

fn note_triplet_plus(suit: u8, ranks: &[u8], suit_counts: &[u8; 9]) -> Option<String> {
    let mut freq = [0u8; 10];
    for &r in ranks {
        freq[r as usize] += 1;
    }
    let trip = (1..=9u8).find(|&r| freq[r as usize] == 3)?;
    let single = (1..=9u8).find(|&r| freq[r as usize] == 1)?;
    if single.abs_diff(trip) != 1 {
        return None;
    }
    let (lo, hi) = if trip < single {
        (trip, single)
    } else {
        (single, trip)
    };
    let waits = taatsu_waits(lo, hi);
    let rem = remaining_of(suit_counts, &waits);
    Some(format!(
        "刻子挂邻张提示：{} 既可作 {} 刻子 + {} 浮，也可作 对子 {} + {}（{}，等 {}，理论剩 {} 张）；摸 {} 成杠/刻，摸 {} 成顺子，别急着拆对子。",
        ranks_text(suit, ranks),
        group_text(suit, &[trip, trip, trip]),
        rank_label(suit, single),
        group_text(suit, &[trip, trip]),
        group_text(suit, &[lo, hi]),
        taatsu_kind(lo, hi),
        ranks_text(suit, &waits),
        rem,
        rank_label(suit, trip),
        ranks_text(suit, &waits)
    ))
}

fn note_five_run(suit: u8, ranks: &[u8], suit_counts: &[u8; 9]) -> String {
    let s = ranks[0];
    // 两种“顺子 + 两面/边张搭子”拆法，取进张更多的展示
    let right = (vec![s, s + 1, s + 2], vec![s + 3, s + 4]);
    let left = (vec![s + 2, s + 3, s + 4], vec![s, s + 1]);
    let score = |t: &[u8]| remaining_of(suit_counts, &taatsu_waits(t[0], t[1]));
    let (meld, taatsu) = if score(&right.1) >= score(&left.1) {
        (right.0, right.1)
    } else {
        (left.0, left.1)
    };
    let waits = taatsu_waits(taatsu[0], taatsu[1]);
    let rem = remaining_of(suit_counts, &waits);
    let mut comp = Vec::new();
    if s > 1 {
        comp.push(s - 1);
    }
    comp.push(s + 2);
    if s + 5 <= 9 {
        comp.push(s + 5);
    }
    let comp_rem = remaining_of(suit_counts, &comp);
    let traffic = if comp.len() >= 3 {
        format!("进{}张", cn_count(comp.len()))
    } else {
        format!("进{}张", cn_count(comp.len()))
    };
    format!(
        "五连形提示：{} 连续五张要按 1 面子 + 1 搭子算：{} 顺子 + {}（{}，等 {}，理论剩 {} 张），向听贡献 2×1 + 1 = 3。摸 {} 这 {} 种牌任一张都能重拆成两副顺子（{}，理论剩 {} 张），向听再降 1；不要误当 2 面子或 2 搭子算。",
        ranks_text(suit, ranks),
        group_text(suit, &meld),
        group_text(suit, &taatsu),
        taatsu_kind(taatsu[0], taatsu[1]),
        ranks_text(suit, &waits),
        rem,
        ranks_text(suit, &comp),
        comp.len(),
        traffic,
        comp_rem
    )
}

fn note_generic(suit: u8, ranks: &[u8], suit_counts: &[u8; 9], family: ShapeFamily) -> Option<String> {
    let sp = best_split(ranks, suit_counts);
    // 散牌堆（块价值 ≤1）不值得提示，避免噪音
    if family == ShapeFamily::Other && sp.value() < 2 {
        return None;
    }
    let improve = improvement_ranks(ranks, suit_counts);
    let improve_txt = if improve.is_empty() {
        String::new()
    } else if improve.len() > 4 {
        "摸牌后还能继续变化；".to_string()
    } else {
        format!("摸 {} 还能提升形状；", ranks_text(suit, &improve))
    };
    let kind = if family == ShapeFamily::MeldPlus {
        "面子复合形提示"
    } else {
        "复合形提示"
    };
    let value = sp.value();
    let formula = format!(
        "向听贡献 {}（面子 {}×2 + 搭子 {} + 将 {}）",
        value,
        sp.melds.len(),
        sp.taatsu.len(),
        i32::from(sp.pair.is_some())
    );
    Some(format!(
        "{}：{} 按 {} 拆，{}；{}整组保留、别拆中间张与对子最灵活。",
        kind,
        ranks_text(suit, ranks),
        split_text(suit, &sp),
        formula,
        improve_txt
    ))
}

/// 分析一个同花色局部牌组并生成策略说明。
pub fn analyze_shape(suit: u8, ranks: &[u8], suit_counts: &[u8; 9]) -> Option<ShapeGuide> {
    if ranks.len() < 3 || ranks.len() > 5 || suit > 2 {
        return None;
    }
    let mut sorted = ranks.to_vec();
    sorted.sort_unstable();
    let families = classify(&sorted);
    let note = match families {
        ShapeFamily::TwoSidedCompound | ShapeFamily::GapOneCompound | ShapeFamily::DoubleGap => {
            note_three_distinct(suit, &sorted, suit_counts, families)?
        }
        ShapeFamily::PairAdjacent => note_pair_adjacent(suit, &sorted, suit_counts)?,
        ShapeFamily::FourRun => note_four_run(suit, &sorted, suit_counts),
        ShapeFamily::Nakapan => note_nakapan(suit, &sorted, suit_counts),
        ShapeFamily::PairTaatsu => note_pair_taatsu(suit, &sorted, suit_counts)?,
        ShapeFamily::DoublePair => note_double_pair(suit, &sorted, suit_counts)?,
        ShapeFamily::TripletPlus => note_triplet_plus(suit, &sorted, suit_counts)?,
        ShapeFamily::FiveRun => note_five_run(suit, &sorted, suit_counts),
        ShapeFamily::MeldPlus => note_generic(suit, &sorted, suit_counts, families)?,
        ShapeFamily::Other => {
            // 3 张散形（普通搭子 + 无关浮牌）不强行提示，避免干扰；
            // 4~5 张的其他局部复合形给出通用拆法建议。
            if sorted.len() < 4 {
                return None;
            }
            note_generic(suit, &sorted, suit_counts, families)?
        }
    };
    Some(ShapeGuide {
        family: families,
        name: families.name().to_string(),
        ranks: sorted,
        suit,
        note,
    })
}

// ---------------------------------------------------------------------------
// 整手牌扫描
// ---------------------------------------------------------------------------

/// 扫描整手牌中的局部复合形（同花色、互不重叠），返回策略说明。
pub fn detect_hand_shapes(tiles: &[Tile]) -> Vec<ShapeGuide> {
    let counts = TileCounts::of(tiles);
    let mut out = Vec::new();
    for suit in 0..3u8 {
        let mut c = [0u8; 9];
        for r in 0..9 {
            c[r] = counts.0[suit as usize * 9 + r];
        }
        // 候选局部窗口：起点/终点都有牌、外侧紧邻为空、跨度 2..=5、牌数 3..=5
        let mut cands: Vec<(u16, u8, u8, u8)> = Vec::new(); // (total, span, start, end)
        for s in 1..=9u8 {
            if c[(s - 1) as usize] == 0 {
                continue;
            }
            if s > 1 && c[(s - 2) as usize] > 0 {
                continue;
            }
            for e in s..=9u8 {
                if c[(e - 1) as usize] == 0 {
                    continue;
                }
                let span = e - s + 1;
                if span > 5 {
                    break;
                }
                if span < 2 {
                    continue;
                }
                if e < 9 && c[e as usize] > 0 {
                    continue;
                }
                let total: u16 = c[(s - 1) as usize..e as usize]
                    .iter()
                    .map(|&n| n as u16)
                    .sum();
                if (3..=5).contains(&total) {
                    cands.push((total, span, s, e));
                }
            }
        }
        cands.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(b.1.cmp(&a.1))
                .then(a.2.cmp(&b.2))
        });
        let mut remaining = c;
        for (_, _, s, e) in cands {
            let mut ranks = Vec::new();
            for r in s..=e {
                let n = remaining[(r - 1) as usize];
                for _ in 0..n {
                    ranks.push(r);
                }
            }
            if !(3..=5).contains(&ranks.len()) {
                continue;
            }
            if let Some(guide) = analyze_shape(suit, &ranks, &c) {
                out.push(guide);
            }
            for r in s..=e {
                remaining[(r - 1) as usize] = 0;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 复合形图鉴（用于教学展示/测试完整性）
// ---------------------------------------------------------------------------

/// 生成标准复合形图鉴（以万子展示），覆盖所有常见复合形家族。
pub fn catalog() -> Vec<ShapeGuide> {
    let suit = 0u8;
    let mut out = Vec::new();
    let mut push = |ranks: Vec<u8>| {
        let c = counts_of(&ranks);
        if let Some(g) = analyze_shape(suit, &ranks, &c) {
            out.push(g);
        }
    };
    // 跳张两面形：134 / 245 / 356 / 467 / 578 / 689
    for x in 1..=6u8 {
        push(vec![x, x + 2, x + 3]);
    }
    // 镜像形：124 / 235 / 346 / 457 / 568 / 679
    for x in 1..=6u8 {
        push(vec![x, x + 1, x + 3]);
    }
    // 双嵌形：135 / 246 / 357 / 468 / 579
    for x in 1..=5u8 {
        push(vec![x, x + 2, x + 4]);
    }
    // 对子挂邻张：223 / 233 等
    for p in 1..=8u8 {
        push(vec![p, p, p + 1]);
    }
    for p in 2..=9u8 {
        push(vec![p - 1, p, p]);
    }
    // 四连形
    for x in 1..=6u8 {
        push(vec![x, x + 1, x + 2, x + 3]);
    }
    // 中膨形
    for x in 1..=7u8 {
        push(vec![x, x + 1, x + 1, x + 2]);
    }
    // 对子+搭子形（对子挨着或隔着一个两面/嵌张）
    for x in 1..=7u8 {
        push(vec![x, x, x + 1, x + 2]);
        push(vec![x, x + 1, x + 2, x + 2]);
    }
    for x in 1..=6u8 {
        push(vec![x, x, x + 2, x + 3]);
    }
    // 双对子
    for x in 1..=8u8 {
        push(vec![x, x, x + 1, x + 1]);
    }
    for x in 1..=7u8 {
        push(vec![x, x, x + 2, x + 2]);
    }
    // 刻子挂邻张
    for x in 1..=8u8 {
        push(vec![x, x, x, x + 1]);
        push(vec![x, x + 1, x + 1, x + 1]);
    }
    // 五连形
    for x in 1..=5u8 {
        push(vec![x, x + 1, x + 2, x + 3, x + 4]);
    }
    // 面子+对子/搭子形（四连内带一张重复）
    for x in 1..=6u8 {
        for dup in 0..4usize {
            let mut v = vec![x, x + 1, x + 2, x + 3];
            let r = v[dup];
            v.push(r);
            v.sort_unstable();
            push(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranks_of(s: &[u8]) -> Vec<u8> {
        s.to_vec()
    }

    #[test]
    fn three_card_families_are_classified() {
        // 134/245/356/467/578/689
        for x in 1..=6u8 {
            let r = ranks_of(&[x, x + 2, x + 3]);
            assert_eq!(classify(&r), ShapeFamily::TwoSidedCompound, "x={x}");
        }
        // 124/235/346/457/568/679
        for x in 1..=6u8 {
            let r = ranks_of(&[x, x + 1, x + 3]);
            assert_eq!(classify(&r), ShapeFamily::GapOneCompound, "x={x}");
        }
        // 135/246/357/468/579
        for x in 1..=5u8 {
            let r = ranks_of(&[x, x + 2, x + 4]);
            assert_eq!(classify(&r), ShapeFamily::DoubleGap, "x={x}");
        }
    }

    #[test]
    fn all_required_three_card_forms_have_strategy_notes() {
        // 134、245、356、467、578、689
        for x in 1..=6u8 {
            let ranks = vec![x, x + 2, x + 3];
            let c = counts_of(&ranks);
            let g = analyze_shape(0, &ranks, &c).expect("应有策略说明");
            assert!(!g.note.is_empty());
            if x <= 5 {
                // 前五种：两面等张多于嵌张
                assert!(g.note.contains("两面"), "x={x}: {}", g.note);
                assert!(g.note.contains("会少"), "x={x}: {}", g.note);
            } else {
                // 689：嵌张与边张等张相同，但嵌张升级更好
                assert!(g.note.contains("嵌张"), "x={x}: {}", g.note);
                assert!(g.note.contains("边张"), "x={x}: {}", g.note);
                assert!(g.note.contains("进张数相同"), "x={x}: {}", g.note);
            }
            assert!(g.note.contains("四连形"), "x={x}: {}", g.note);
        }
    }

    #[test]
    fn mirrored_and_double_gap_forms_are_covered() {
        // 235：23 两面 + 浮 5，比 35 嵌张多 4 张
        let ranks = vec![2, 3, 5];
        let g = analyze_shape(0, &ranks, &counts_of(&ranks)).unwrap();
        assert!(g.note.contains("两面") && g.note.contains("会少 4 张"), "{}", g.note);

        // 124：12 边张 vs 24 嵌张，等张相同
        let ranks = vec![1, 2, 4];
        let g = analyze_shape(0, &ranks, &counts_of(&ranks)).unwrap();
        assert!(g.note.contains("进张数相同"), "{}", g.note);
        assert!(g.note.contains("嵌张") && g.note.contains("边张"), "{}", g.note);

        // 135：双嵌形，保留更靠中张的 35
        let ranks = vec![1, 3, 5];
        let g = analyze_shape(0, &ranks, &counts_of(&ranks)).unwrap();
        assert_eq!(g.family, ShapeFamily::DoubleGap);
        assert!(g.note.contains("3,5") || g.note.contains("三五") || g.note.contains("进张数相同"), "{}", g.note);
        assert!(g.note.contains("顺子"), "{}", g.note);
    }

    #[test]
    fn five_run_notes_explain_three_tile_improvement() {
        let cases: [(u8, Vec<u8>); 5] = [
            (1, vec![3, 6]),
            (2, vec![1, 4, 7]),
            (3, vec![2, 5, 8]),
            (4, vec![3, 6, 9]),
            (5, vec![4, 7]),
        ];
        for (x, comp) in cases {
            let ranks: Vec<u8> = (x..=x + 4).collect();
            let c = counts_of(&ranks);
            let g = analyze_shape(0, &ranks, &c).expect("五连形应有说明");
            assert_eq!(g.family, ShapeFamily::FiveRun);
            assert!(g.note.contains("1 面子 + 1 搭子"), "x={x}: {}", g.note);
            assert!(g.note.contains("向听贡献 2×1 + 1 = 3"), "x={x}: {}", g.note);
            assert!(g.note.contains("两副顺子"), "x={x}: {}", g.note);
            for r in &comp {
                let lbl = Tile::from_suited(0, *r).label();
                assert!(g.note.contains(&lbl), "x={x} 应包含进张 {lbl}: {}", g.note);
            }
            // 不应该包含不存在的完成牌
            for r in 1..=9u8 {
                if comp.contains(&r) {
                    continue;
                }
                let lbl = Tile::from_suited(0, r).label();
                // 仅检查 “摸 X” 进张列表部分，不检查牌名在别处出现
                let marker = format!("摸 {} ", lbl);
                assert!(!g.note.contains(&marker), "x={x} 不应进 {lbl}: {}", g.note);
            }
            let cnt = if comp.len() == 3 { "进三张" } else { "进两张" };
            assert!(g.note.contains(cnt), "x={x}: {}", g.note);
        }
    }

    #[test]
    fn four_run_nakapan_pair_taatsu_double_pair_are_covered() {
        let g = analyze_shape(0, &[2, 3, 4, 5], &counts_of(&[2, 3, 4, 5])).unwrap();
        assert_eq!(g.family, ShapeFamily::FourRun);
        assert!(g.note.contains("两个搭子") && g.note.contains("五连形"), "{}", g.note);

        let g = analyze_shape(0, &[3, 4, 4, 5], &counts_of(&[3, 4, 4, 5])).unwrap();
        assert_eq!(g.family, ShapeFamily::Nakapan);
        assert!(g.note.contains("中膨形") && g.note.contains("两个搭子"), "{}", g.note);

        let g = analyze_shape(0, &[2, 2, 3, 4], &counts_of(&[2, 2, 3, 4])).unwrap();
        assert_eq!(g.family, ShapeFamily::PairTaatsu);
        assert!(g.note.contains("对子") && g.note.contains("搭子"), "{}", g.note);

        let g = analyze_shape(0, &[2, 2, 3, 3], &counts_of(&[2, 2, 3, 3])).unwrap();
        assert_eq!(g.family, ShapeFamily::DoublePair);
        assert!(g.note.contains("双对子"), "{}", g.note);
    }

    #[test]
    fn catalog_covers_all_declared_families() {
        let cat = catalog();
        for fam in [
            ShapeFamily::TwoSidedCompound,
            ShapeFamily::GapOneCompound,
            ShapeFamily::DoubleGap,
            ShapeFamily::PairAdjacent,
            ShapeFamily::FourRun,
            ShapeFamily::Nakapan,
            ShapeFamily::PairTaatsu,
            ShapeFamily::DoublePair,
            ShapeFamily::TripletPlus,
            ShapeFamily::FiveRun,
            ShapeFamily::MeldPlus,
        ] {
            assert!(
                cat.iter().any(|g| g.family == fam),
                "图鉴缺少家族 {:?}",
                fam
            );
        }
        // 指定的所有 3 张与五连形都应出现在图鉴中
        for x in 1..=6u8 {
            let a = vec![x, x + 2, x + 3];
            assert!(cat.iter().any(|g| g.ranks == a), "缺少 {:?}", a);
            let b = vec![x, x + 1, x + 3];
            assert!(cat.iter().any(|g| g.ranks == b), "缺少 {:?}", b);
        }
        for x in 1..=5u8 {
            let f = vec![x, x + 1, x + 2, x + 3, x + 4];
            assert!(cat.iter().any(|g| g.ranks == f), "缺少五连形 {:?}", f);
        }
    }

    #[test]
    fn detect_hand_shapes_finds_isolation_and_avoids_full_meld_noise() {
        // 构造干净用例：23456m + 123p + 456p + 77s
        let hand: Vec<Tile> = [2u8, 3, 4, 5, 6]
            .iter()
            .map(|&r| Tile::from_suited(0, r))
            .chain([1u8, 2, 3].iter().map(|&r| Tile::from_suited(1, r)))
            .chain([4u8, 5, 6].iter().map(|&r| Tile::from_suited(1, r)))
            .chain([7u8, 7].iter().map(|&r| Tile::from_suited(2, r)))
            .collect();
        let guides = detect_hand_shapes(&hand);
        assert_eq!(guides.len(), 1, "应只提示五连形: {:?}", guides);
        assert_eq!(guides[0].family, ShapeFamily::FiveRun);
        assert!(guides[0].note.contains("进三张"), "{}", guides[0].note);

        // 连续 9 张（3 副顺子）不应误报五连形
        let hand2: Vec<Tile> = (1..=9u8)
            .map(|r| Tile::from_suited(0, r))
            .chain([1u8, 2, 3, 5].iter().map(|&r| Tile::from_suited(1, r)))
            .collect();
        let guides2 = detect_hand_shapes(&hand2);
        assert!(
            guides2.iter().all(|g| g.family != ShapeFamily::FiveRun),
            "{:?}",
            guides2
        );
    }
}
