//! 向听数：标准型 + 七对（`-1` 表示已和牌）。
//!
//! 实现要点（性能优先）：
//! - 暗手按花色（万/筒/条）与字牌分桶，每桶用 DFS 枚举 (面子, 搭子, 将) 组合，
//!   结果压缩为一个 u64 状态位图并按牌型（base-5 编码）记忆化，热路径零堆分配；
//! - 跨桶用位图 DP 合并，裁剪 `面子 + 搭子 <= 4`；
//! - 公式 `shanten = 8 - 2*面子 - 搭子 - 将`（面子含副露）；
//! - 七对独立计算，含四归一（4 张同牌算 2 对），以支持龙七对；
//! - 大对子向听用闭式公式（只含刻子/对子），避免枚举。

use std::cell::RefCell;
use std::collections::HashMap;

use crate::tile::{Tile, TileCounts, KIND_COUNT, SUITED_KINDS};

const MAX_MELDS: u8 = 4;
/// 公式能算的手牌块数上限：和牌只需 4 组面子 + 1 将，所以「面子 + 搭子」合计最多算 4 块，
/// 第 5 块起再合格也不进公式（教学解释「为什么这张没算」要用它）。
pub const MAX_BLOCKS: u8 = MAX_MELDS;
/// 已和牌。
pub const WIN_SHANTEN: i8 = -1;

/// (面子, 搭子, 将) 压缩为 0..=49 的状态位：`((m * 5 + t) << 1) | p`。
#[inline]
fn encode(m: u8, t: u8, p: u8) -> u32 {
    ((m as u32 * 5 + t as u32) << 1) | p as u32
}

#[inline]
fn decode(idx: u32) -> (u8, u8, u8) {
    let p = (idx & 1) as u8;
    let q = idx >> 1;
    let t = (q % 5) as u8;
    let m = (q / 5) as u8;
    (m, t, p)
}

thread_local! {
    /// 单花色 9 个点数的状态位图缓存（key 为 base-5 编码的牌型，value 为 (m,t,p) 位图）
    static SUIT_CACHE: RefCell<HashMap<u32, u64>> = RefCell::new(HashMap::new());
}

fn pack_suit(counts: &[u8; 9]) -> u32 {
    let mut key = 0u32;
    for &c in counts.iter() {
        key = key * 5 + c as u32;
    }
    key
}

/// 单花色 9 个点数的所有 (面子, 搭子, 将) 可能组合（去重位图）。
fn suit_mask(counts: &[u8; 9]) -> u64 {
    let key = pack_suit(counts);
    if let Some(hit) = SUIT_CACHE.with(|c| c.borrow().get(&key).copied()) {
        return hit;
    }
    let mut work = *counts;
    let mut mask = 0u64;
    enumerate_mask(&mut work, true, 0, 0, 0, &mut mask);
    SUIT_CACHE.with(|c| c.borrow_mut().insert(key, mask));
    mask
}

/// 字牌段（不可成顺子）。
fn honors_mask(counts: &[u8]) -> u64 {
    if counts.iter().all(|&c| c == 0) {
        return 1u64; // 仅 (0,0,0)
    }
    let mut work = counts.to_vec();
    let mut mask = 0u64;
    enumerate_mask(&mut work, false, 0, 0, 0, &mut mask);
    mask
}

/// 递归枚举一种牌段的所有用法，写入状态位图。
///
/// 每个位置（第一张剩余牌）可选：
/// 1) 弃置 1 张；2) 组成刻子；3) 组成顺子（仅数牌）；
/// 4) 作将；5) 作搭子（对子搭 / 两面 / 嵌张）。
fn enumerate_mask(
    cnt: &mut [u8],
    allow_seq: bool,
    melds: u8,
    taatsu: u8,
    pair: u8,
    out: &mut u64,
) {
    let Some(i) = cnt.iter().position(|&c| c > 0) else {
        *out |= 1u64 << encode(melds, taatsu, pair);
        return;
    };

    // 1) 弃置一张（覆盖孤张/浮牌及所有子集）
    cnt[i] -= 1;
    enumerate_mask(cnt, allow_seq, melds, taatsu, pair, out);
    cnt[i] += 1;

    // 2) 刻子
    if cnt[i] >= 3 && melds < MAX_MELDS {
        cnt[i] -= 3;
        enumerate_mask(cnt, allow_seq, melds + 1, taatsu, pair, out);
        cnt[i] += 3;
    }

    // 3) 顺子（仅数牌）
    if allow_seq && i + 2 < cnt.len() && cnt[i + 1] > 0 && cnt[i + 2] > 0 && melds < MAX_MELDS {
        cnt[i] -= 1;
        cnt[i + 1] -= 1;
        cnt[i + 2] -= 1;
        enumerate_mask(cnt, allow_seq, melds + 1, taatsu, pair, out);
        cnt[i] += 1;
        cnt[i + 1] += 1;
        cnt[i + 2] += 1;
    }

    // 4) 将
    if cnt[i] >= 2 && pair == 0 {
        cnt[i] -= 2;
        enumerate_mask(cnt, allow_seq, melds, taatsu, 1, out);
        cnt[i] += 2;
    }

    // 5) 搭子：全局 面子 + 搭子 <= 4，段内已超上限的组合不可能更优，直接剪枝
    if melds + taatsu < MAX_MELDS {
        // 5a) 对子作搭子（等刻子）
        if cnt[i] >= 2 {
            cnt[i] -= 2;
            enumerate_mask(cnt, allow_seq, melds, taatsu + 1, pair, out);
            cnt[i] += 2;
        }
        if allow_seq {
            // 5b) 两面/边张
            if i + 1 < cnt.len() && cnt[i + 1] > 0 {
                cnt[i] -= 1;
                cnt[i + 1] -= 1;
                enumerate_mask(cnt, allow_seq, melds, taatsu + 1, pair, out);
                cnt[i] += 1;
                cnt[i + 1] += 1;
            }
            // 5c) 嵌张
            if i + 2 < cnt.len() && cnt[i + 2] > 0 {
                cnt[i] -= 1;
                cnt[i + 2] -= 1;
                enumerate_mask(cnt, allow_seq, melds, taatsu + 1, pair, out);
                cnt[i] += 1;
                cnt[i + 2] += 1;
            }
        }
    }
}

/// 标准型向听的教学拆解：最优的 (面子, 搭子, 将) 组合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StandardBreakdown {
    /// 完整面子数（含副露）
    pub melds: u8,
    pub taatsu: u8,
    pub pair: u8,
    pub shanten: i8,
}

/// 用各桶的状态位图做 DP 合并，得出最优向听与对应拆解。
fn combine_best(masks: &[u64], open_melds: u8) -> StandardBreakdown {
    let mut cur: u64 = 1; // 仅 (0,0,0)
    for &part in masks {
        let mut next = 0u64;
        let mut cm = cur;
        while cm != 0 {
            let ci = cm.trailing_zeros();
            cm &= cm - 1;
            let (m0, t0, p0) = decode(ci);
            let mut pm = part;
            while pm != 0 {
                let pi = pm.trailing_zeros();
                pm &= pm - 1;
                let (m1, t1, p1) = decode(pi);
                let m = m0 + m1;
                if m > MAX_MELDS {
                    continue;
                }
                let p = p0 + p1;
                if p > 1 {
                    continue;
                }
                let t = (t0 + t1).min(MAX_MELDS - m);
                next |= 1u64 << encode(m, t, p);
            }
        }
        cur = next;
    }

    let mut best: Option<StandardBreakdown> = None;
    let mut best_score = -1i8;
    let mut msk = cur;
    while msk != 0 {
        let idx = msk.trailing_zeros();
        msk &= msk - 1;
        let (m, t, p) = decode(idx);
        let total_melds = m + open_melds;
        if total_melds > MAX_MELDS {
            continue;
        }
        let usable_taatsu = t.min(MAX_MELDS - total_melds);
        let shanten = 8 - 2 * total_melds as i8 - usable_taatsu as i8 - p as i8;
        // 同分时优先面子更多的拆解（教学解释更直观）
        let score = 2 * total_melds as i8 + usable_taatsu as i8 + p as i8;
        let better = score > best_score
            || (score == best_score
                && best
                    .as_ref()
                    .map(|b| total_melds > b.melds)
                    .unwrap_or(true));
        if better {
            best_score = score;
            best = Some(StandardBreakdown {
                melds: total_melds,
                taatsu: usable_taatsu,
                pair: p,
                shanten: shanten.max(WIN_SHANTEN),
            });
        }
    }
    best.unwrap_or(StandardBreakdown {
        melds: open_melds.min(MAX_MELDS),
        taatsu: 0,
        pair: 0,
        shanten: 8,
    })
}

/// 标准型向听拆解（教学 / 出题解释用）。
pub fn standard_breakdown(counts: &TileCounts, open_melds: u8) -> StandardBreakdown {
    if open_melds > MAX_MELDS {
        return StandardBreakdown {
            melds: 0,
            taatsu: 0,
            pair: 0,
            shanten: 8,
        };
    }
    let mut buckets = [[0u8; 9]; 3];
    for suit in 0..3 {
        for rank in 0..9 {
            buckets[suit][rank] = counts.0[suit * 9 + rank];
        }
    }
    let masks = [
        suit_mask(&buckets[0]),
        suit_mask(&buckets[1]),
        suit_mask(&buckets[2]),
        honors_mask(&counts.0[SUITED_KINDS..KIND_COUNT]),
    ];
    combine_best(&masks, open_melds)
}

/// 标准型向听（含副露）。`open_melds` 为副露组数（每杠也算一组）。
pub fn shanten_standard(counts: &TileCounts, open_melds: u8) -> i8 {
    standard_breakdown(counts, open_melds).shanten
}

/// 一组牌的中文类型标签：顺子 / 刻子。
pub fn meld_label(tiles: &[Tile]) -> &'static str {
    if tiles.len() >= 3 && tiles.iter().all(|&t| t == tiles[0]) {
        "刻子"
    } else {
        "顺子"
    }
}

/// 一组牌（搭子 / 对子）等哪些牌能升级为面子。
/// - 对子 [x,x] → x（摸成刻子）
/// - 两面 / 边张 [a,a+1] → 两端
/// - 嵌张 [a,a+2] → 中间
pub fn group_waits(tiles: &[Tile]) -> Vec<Tile> {
    if tiles.len() != 2 {
        return Vec::new();
    }
    let (a, b) = (tiles[0], tiles[1]);
    if a == b {
        return vec![a];
    }
    if !a.is_suited() || a.suit() != b.suit() {
        return Vec::new();
    }
    let (lo, hi) = if a.rank() <= b.rank() { (a, b) } else { (b, a) };
    let (rl, rh) = (lo.rank(), hi.rank());
    let suit = lo.suit_index();
    let mut out = Vec::new();
    match rh - rl {
        1 => {
            if rl > 1 {
                out.push(Tile::from_suited(suit, rl - 1));
            }
            if rh < 9 {
                out.push(Tile::from_suited(suit, rh + 1));
            }
        }
        2 => out.push(Tile::from_suited(suit, rl + 1)),
        _ => {}
    }
    out
}

/// 一组牌组成的搭子类型标签：两面 / 嵌张 / 边张 / 对子搭。
pub fn taatsu_label(tiles: &[Tile]) -> &'static str {
    if tiles.len() != 2 {
        return "搭子";
    }
    if tiles[0] == tiles[1] {
        return "对子搭";
    }
    let a = tiles[0].rank() as i8;
    let b = tiles[1].rank() as i8;
    let diff = (a - b).abs();
    if diff == 2 {
        "嵌张"
    } else if diff == 1 {
        let lo = a.min(b);
        if lo == 1 || lo == 8 {
            "边张"
        } else {
            "两面"
        }
    } else {
        "搭子"
    }
}

/// 标准型向听的具体拆解（教学用）：哪些牌是面子、哪些是搭子、哪张是将、哪些未用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StandardDecomposition {
    pub shanten: i8,
    /// 副露组数（不计入下面的暗手面子牌组）
    pub open_melds: u8,
    /// 暗手面子牌组（每组 3 张：顺子或刻子）
    pub melds: Vec<Vec<Tile>>,
    /// 暗手搭子牌组（每组 2 张：两面 / 嵌张 / 边张 / 对子搭）
    pub taatsu: Vec<Vec<Tile>>,
    /// 将牌（2 张）
    pub pair: Option<Vec<Tile>>,
    /// 未参与面子 / 搭子 / 将的牌（用于解释公式与牌张守恒）
    pub leftovers: Vec<Tile>,
    /// `leftovers` 里其实还能成搭子、却因块数已满而不进公式的组（教学解释用）。
    /// 公式只算 4 块（面子 + 搭子 ≤ 4）+ 1 将，第 5 块起再合格也只能落在这里。
    pub surplus: Vec<Vec<Tile>>,
}

fn pack_counts(counts: &TileCounts) -> u128 {
    let mut key = 0u128;
    for i in 0..KIND_COUNT {
        key = key * 5 + counts.0[i] as u128;
    }
    key
}

fn remove_copies(work: &mut TileCounts, tile: Tile, n: usize) {
    for _ in 0..n {
        work.remove(tile);
    }
}

#[derive(Clone)]
struct BlockSolution {
    melds: Vec<Vec<Tile>>,
    taatsu: Vec<Vec<Tile>>,
    pair: Option<Vec<Tile>>,
    leftovers: Vec<Tile>,
    /// 拆解质量评分：同 (面子, 搭子, 将) 数量时优先保留高价值搭子（两面 > 对子搭 > 嵌张 > 边张）
    score: i32,
}

fn wait_centrality(rank: u8) -> i32 {
    match rank {
        5 => 4,
        4 | 6 => 3,
        3 | 7 => 2,
        2 | 8 => 1,
        _ => 0,
    }
}

fn taatsu_quality(tiles: &[Tile]) -> i32 {
    let base = match taatsu_label(tiles) {
        "两面" => 40,
        "对子搭" => 30,
        "嵌张" => 20,
        "边张" => 10,
        _ => 5,
    };
    // 同类型搭子再按等张的中心度细分：等 4/6 优于等 2/8（如 135 优先留 35 而非 13）。
    if tiles.len() != 2 || tiles[0] == tiles[1] {
        return base;
    }
    let a = tiles[0].rank() as i8;
    let b = tiles[1].rank() as i8;
    let (lo, hi) = if a <= b { (a as u8, b as u8) } else { (b as u8, a as u8) };
    match hi - lo {
        1 => {
            let mut bonus = 0;
            if lo > 1 {
                bonus += wait_centrality(lo - 1);
            }
            if hi < 9 {
                bonus += wait_centrality(hi + 1);
            }
            base + bonus
        }
        2 => base + wait_centrality(lo + 1),
        _ => base,
    }
}

fn take_better(best: &mut Option<BlockSolution>, candidate: Option<BlockSolution>) {
    let Some(cand) = candidate else {
        return;
    };
    if best
        .as_ref()
        .map(|b| cand.score > b.score)
        .unwrap_or(true)
    {
        *best = Some(cand);
    }
}

fn solve_blocks(
    work: TileCounts,
    need_m: u8,
    need_t: u8,
    need_p: u8,
    memo: &mut HashMap<(u128, u8, u8, u8), Option<BlockSolution>>,
) -> Option<BlockSolution> {
    let key = (pack_counts(&work), need_m, need_t, need_p);
    if let Some(hit) = memo.get(&key) {
        return hit.clone();
    }
    let Some(i) = (0..KIND_COUNT as u8).find(|&k| work.count(Tile(k)) > 0) else {
        let res = if need_m == 0 && need_t == 0 && need_p == 0 {
            Some(BlockSolution {
                melds: Vec::new(),
                taatsu: Vec::new(),
                pair: None,
                leftovers: Vec::new(),
                score: 0,
            })
        } else {
            None
        };
        memo.insert(key, res.clone());
        return res;
    };
    let tile = Tile(i);
    let suited = tile.is_suited();
    let rank = tile.rank();
    let mut best: Option<BlockSolution> = None;

    // 1) 刻子
    if need_m > 0 && work.count(tile) >= 3 {
        let mut next = work;
        remove_copies(&mut next, tile, 3);
        if let Some(mut child) = solve_blocks(next, need_m - 1, need_t, need_p, memo) {
            child.melds.push(vec![tile, tile, tile]);
            take_better(&mut best, Some(child));
        }
    }

    // 2) 顺子
    if need_m > 0 && suited && rank <= 7 {
        let t1 = Tile(i + 1);
        let t2 = Tile(i + 2);
        if work.count(t1) > 0 && work.count(t2) > 0 {
            let mut next = work;
            next.remove(tile);
            next.remove(t1);
            next.remove(t2);
            if let Some(mut child) = solve_blocks(next, need_m - 1, need_t, need_p, memo) {
                child.melds.push(vec![tile, t1, t2]);
                take_better(&mut best, Some(child));
            }
        }
    }

    // 3) 将
    if need_p > 0 && work.count(tile) >= 2 {
        let mut next = work;
        remove_copies(&mut next, tile, 2);
        if let Some(mut child) = solve_blocks(next, need_m, need_t, need_p - 1, memo) {
            child.pair = Some(vec![tile, tile]);
            take_better(&mut best, Some(child));
        }
    }

    // 4) 搭子（对子搭 / 两面 / 边张 / 嵌张）
    if need_t > 0 {
        if work.count(tile) >= 2 {
            let mut next = work;
            remove_copies(&mut next, tile, 2);
            if let Some(mut child) = solve_blocks(next, need_m, need_t - 1, need_p, memo) {
                let group = vec![tile, tile];
                child.score += taatsu_quality(&group);
                child.taatsu.push(group);
                take_better(&mut best, Some(child));
            }
        }
        if suited && rank < 9 {
            let t1 = Tile(i + 1);
            if work.count(t1) > 0 {
                let mut next = work;
                next.remove(tile);
                next.remove(t1);
                if let Some(mut child) = solve_blocks(next, need_m, need_t - 1, need_p, memo) {
                    let group = vec![tile, t1];
                    child.score += taatsu_quality(&group);
                    child.taatsu.push(group);
                    take_better(&mut best, Some(child));
                }
            }
        }
        if suited && rank <= 7 {
            let t2 = Tile(i + 2);
            if work.count(t2) > 0 {
                let mut next = work;
                next.remove(tile);
                next.remove(t2);
                if let Some(mut child) = solve_blocks(next, need_m, need_t - 1, need_p, memo) {
                    let group = vec![tile, t2];
                    child.score += taatsu_quality(&group);
                    child.taatsu.push(group);
                    take_better(&mut best, Some(child));
                }
            }
        }
    }

    // 5) 作为未用牌（浮牌）保留
    let mut next = work;
    next.remove(tile);
    if let Some(mut child) = solve_blocks(next, need_m, need_t, need_p, memo) {
        child.leftovers.push(tile);
        take_better(&mut best, Some(child));
    }

    memo.insert(key, best.clone());
    best
}

/// 从浮牌里挑出「本来能成搭子、却因为块数已满没进公式」的组：
/// 枚举两两组合，只保留 `taatsu_label` 认的四种形状，再用位掩码 DP 求不重叠的最大总质量。
/// 浮牌最多 13 张（2^13 个状态），穷举足够便宜，且保证与保留块的取舍口径一致（同分取牌序靠前者）。
fn surplus_groups(leftovers: &[Tile]) -> Vec<Vec<Tile>> {
    let n = leftovers.len();
    if n < 2 {
        return Vec::new();
    }
    let mut cands: Vec<(i32, usize, Vec<Tile>)> = Vec::new();
    for i in 0..n {
        for j in (i + 1)..n {
            let mut group = vec![leftovers[i], leftovers[j]];
            group.sort_unstable();
            if !matches!(
                taatsu_label(&group),
                "两面" | "嵌张" | "边张" | "对子搭"
            ) {
                continue;
            }
            cands.push((taatsu_quality(&group), (1 << i) | (1 << j), group));
        }
    }
    if cands.is_empty() {
        return Vec::new();
    }
    let total = 1usize << n;
    let mut dp = vec![i32::MIN; total];
    let mut from = vec![usize::MAX; total];
    let mut pick = vec![usize::MAX; total];
    dp[0] = 0;
    for mask in 0..total {
        if dp[mask] == i32::MIN {
            continue;
        }
        for (ci, (quality, cm, _)) in cands.iter().enumerate() {
            if mask & cm != 0 {
                continue;
            }
            let next = mask | cm;
            if dp[mask] + quality > dp[next] {
                dp[next] = dp[mask] + quality;
                from[next] = mask;
                pick[next] = ci;
            }
        }
    }
    let mut best_mask = 0usize;
    let mut best_value = 0i32;
    for (mask, &v) in dp.iter().enumerate() {
        if v > best_value {
            best_value = v;
            best_mask = mask;
        }
    }
    let mut out = Vec::new();
    let mut cursor = best_mask;
    while cursor != 0 && from[cursor] != usize::MAX {
        out.push(cands[pick[cursor]].2.clone());
        cursor = from[cursor];
    }
    out.sort_unstable();
    out
}

/// 计算标准型向听的具体拆解（与 `standard_breakdown` 的 m/t/p 及向听严格一致）。
/// 同向听拆法中优先保留高质量搭子（两面 > 对子搭 > 嵌张 > 边张），
/// 从而让教学展示符合实战取舍（如 245 展示为 45 两面 + 未用 2，而不是 24 嵌张 + 未用 5）。
pub fn standard_decomposition(counts: &TileCounts, open_melds: u8) -> StandardDecomposition {
    let breakdown = standard_breakdown(counts, open_melds);
    let need_m = breakdown.melds.saturating_sub(open_melds);
    let need_t = breakdown.taatsu;
    let need_p = breakdown.pair;
    let mut memo: HashMap<(u128, u8, u8, u8), Option<BlockSolution>> = HashMap::new();
    let solved = solve_blocks(*counts, need_m, need_t, need_p, &mut memo);
    let (melds, taatsu, pair, leftovers) = match solved {
        Some(mut sol) => {
            // 保持牌组内顺序、输出稳定
            sol.melds.iter_mut().for_each(|g| g.sort_unstable());
            sol.taatsu.iter_mut().for_each(|g| g.sort_unstable());
            sol.melds.sort_unstable();
            sol.taatsu.sort_unstable();
            sol.leftovers.sort_unstable();
            if let Some(p) = sol.pair.as_mut() {
                p.sort_unstable();
            }
            (sol.melds, sol.taatsu, sol.pair, sol.leftovers)
        }
        None => {
            // 理论上不会发生（DP 保证拆解存在）；兜底把牌全部视为未用牌
            let mut leftovers = Vec::new();
            for kind in 0..KIND_COUNT as u8 {
                let t = Tile(kind);
                for _ in 0..counts.count(t) {
                    leftovers.push(t);
                }
            }
            (Vec::new(), Vec::new(), None, leftovers)
        }
    };
    // 只有「块数已满」才存在富余块：预算没满时，浮牌里任何合格搭子都已经被取走了。
    // 用这个条件兜住，保证 `surplus ⊆ leftovers` 且展示口径与公式一致。
    let cap_hit = breakdown.melds + breakdown.taatsu >= MAX_BLOCKS;
    StandardDecomposition {
        shanten: breakdown.shanten,
        open_melds,
        melds,
        taatsu,
        pair,
        surplus: if cap_hit { surplus_groups(&leftovers) } else { Vec::new() },
        leftovers,
    }
}

/// 一块：面子、对子或一副搭子（附等张）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// 顺子 / 刻子 / 两面 / 嵌张 / 边张 / 对子搭
    pub kind: &'static str,
    pub tiles: Vec<Tile>,
    /// 这块等哪些牌能升级成面子（已成型面子为空）
    pub waits: Vec<Tile>,
    /// 面子记 2、其余记 1（对应向听公式里的权重）
    pub value: u8,
    /// 是否属于「计入向听的五块」；false 即富余块，搭子过剩时要拆的就是它
    pub kept: bool,
}

/// 五搭子视角的分块结果：能拆几块、超出几块、留下的搭子好不好。
#[derive(Clone, Debug)]
pub struct BlockPlan {
    /// 全部可拆块，按价值与质量从高到低排；前 `5 − 副露数` 块标为 `kept`
    pub blocks: Vec<Block>,
    /// 未成块的浮牌
    pub floaters: Vec<Tile>,
    /// 可拆块数（含副露）；胡牌正好需要 5 块
    pub count: u8,
    /// `count − 5`，正数就是搭子过剩、多出来的块数
    pub surplus: i8,
    /// 计入向听的块价值合计（面子记 2），等于 8 − 标准型向听
    pub units: u8,
    /// 保留块质量分：面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1
    pub quality: u16,
    /// 富余块里最好一块的分，0 表示没有富余块（即没有弹性）
    pub reserve: u16,
    /// 被两副以上保留块共用的等张牌种数（重叠进张，越大越虚）
    pub overlap: u8,
}

/// 单块的质量分（五搭子取舍与教学解释共用同一把尺：面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1）。
pub fn block_score(kind: &str) -> u16 {
    match kind {
        "顺子" | "刻子" => 6,
        "两面" => 4,
        "对子搭" => 3,
        "嵌张" => 2,
        _ => 1,
    }
}

fn mk_block(kind: &'static str, tiles: Vec<Tile>) -> Block {
    let meld = kind == "顺子" || kind == "刻子";
    let value = if meld { 2 } else { 1 };
    // 两张的块统一按牌形定名（12/89 是边张、13 是嵌张、其余连张是两面、对子是对子搭）
    let kind = if meld { kind } else { taatsu_label(&tiles) };
    Block {
        waits: if meld { Vec::new() } else { group_waits(&tiles) },
        kind,
        tiles,
        value,
        kept: false,
    }
}

/// 不计五搭子上限的最大分块。
#[derive(Clone)]
struct Pack {
    blocks: Vec<Block>,
    floaters: Vec<Tile>,
}

impl Pack {
    fn units(&self) -> u8 {
        self.blocks.iter().map(|b| b.value as u8).sum()
    }
    fn quality(&self) -> u16 {
        self.blocks.iter().map(|b| block_score(b.kind)).sum()
    }
}

fn take_pack(best: &mut Option<Pack>, cand: Pack) {
    let better = best
        .as_ref()
        .map(|b| {
            (cand.units(), cand.quality(), cand.blocks.len())
                > (b.units(), b.quality(), b.blocks.len())
        })
        .unwrap_or(true);
    if better {
        *best = Some(cand);
    }
}

fn pack_step(work: TileCounts, memo: &mut HashMap<u128, Pack>) -> Pack {
    let key = pack_counts(&work);
    if let Some(hit) = memo.get(&key) {
        return hit.clone();
    }
    let Some(i) = (0..KIND_COUNT as u8).find(|&k| work.count(Tile(k)) > 0) else {
        let empty = Pack {
            blocks: Vec::new(),
            floaters: Vec::new(),
        };
        memo.insert(key, empty.clone());
        return empty;
    };
    let tile = Tile(i);
    let suited = tile.is_suited();
    let rank = tile.rank();
    let mut best: Option<Pack> = None;

    // 1) 刻子
    if work.count(tile) >= 3 {
        let mut next = work;
        remove_copies(&mut next, tile, 3);
        let mut child = pack_step(next, memo);
        child.blocks.push(mk_block("刻子", vec![tile, tile, tile]));
        take_pack(&mut best, child);
    }
    // 2) 顺子
    if suited && rank <= 7 {
        let t1 = Tile(i + 1);
        let t2 = Tile(i + 2);
        if work.count(t1) > 0 && work.count(t2) > 0 {
            let mut next = work;
            next.remove(tile);
            next.remove(t1);
            next.remove(t2);
            let mut child = pack_step(next, memo);
            child.blocks.push(mk_block("顺子", vec![tile, t1, t2]));
            take_pack(&mut best, child);
        }
    }
    // 3) 对子（可做将也可碰，统一按对子搭计）
    if work.count(tile) >= 2 {
        let mut next = work;
        remove_copies(&mut next, tile, 2);
        let mut child = pack_step(next, memo);
        child.blocks.push(mk_block("对子搭", vec![tile, tile]));
        take_pack(&mut best, child);
    }
    // 4) 两面 / 嵌张
    if suited && rank < 9 {
        let t1 = Tile(i + 1);
        if work.count(t1) > 0 {
            let mut next = work;
            next.remove(tile);
            next.remove(t1);
            let mut child = pack_step(next, memo);
            child.blocks.push(mk_block("两面", vec![tile, t1]));
            take_pack(&mut best, child);
        }
        if rank <= 7 {
            let t2 = Tile(i + 2);
            if work.count(t2) > 0 {
                let mut next = work;
                next.remove(tile);
                next.remove(t2);
                let mut child = pack_step(next, memo);
                child.blocks.push(mk_block("嵌张", vec![tile, t2]));
                take_pack(&mut best, child);
            }
        }
    }
    // 5) 作浮牌保留
    let mut next = work;
    next.remove(tile);
    let mut child = pack_step(next, memo);
    child.floaters.push(tile);
    take_pack(&mut best, child);

    let solved = best.expect("至少能把整手牌记为浮牌");
    memo.insert(key, solved.clone());
    solved
}

/// 按「最大分块」视角给手牌分块：不设 4 面子／4 搭子上限，因此能暴露六搭、七搭。
/// 前 `5 − 副露数` 块计入向听（`kept`），其余为富余块。
pub fn plan_blocks(counts: &TileCounts, open_melds: u8) -> BlockPlan {
    let pack = pack_step(*counts, &mut HashMap::new());
    let mut blocks = pack.blocks;
    blocks.sort_by(|a, b| {
        (b.value, block_score(b.kind))
            .cmp(&(a.value, block_score(a.kind)))
            .then_with(|| a.tiles.cmp(&b.tiles))
    });
    let slots = 5usize.saturating_sub(open_melds as usize);
    let slots = if slots == 0 { 1 } else { slots };
    for (idx, b) in blocks.iter_mut().enumerate() {
        b.kept = idx < slots;
    }
    let kept: Vec<&Block> = blocks.iter().filter(|b| b.kept).collect();
    let units = kept.iter().map(|b| b.value as u8).sum::<u8>() + open_melds * 2;
    let quality =
        kept.iter().map(|b| block_score(b.kind)).sum::<u16>() + 6 * open_melds as u16;
    let reserve = blocks
        .iter()
        .filter(|b| !b.kept)
        .map(|b| block_score(b.kind))
        .max()
        .unwrap_or(0);
    let count = blocks.len() as u8 + open_melds;
    // 重叠等张：同一张牌被两副以上保留块等着，名义进张其实只算一副
    let mut seen: Vec<Tile> = Vec::new();
    for i in 0..kept.len() {
        for j in (i + 1)..kept.len() {
            for w in &kept[i].waits {
                if kept[j].waits.contains(w) && !seen.contains(w) {
                    seen.push(*w);
                }
            }
        }
    }
    BlockPlan {
        blocks,
        floaters: pack.floaters,
        count,
        surplus: count as i8 - 5,
        units,
        quality,
        reserve,
        overlap: seen.len() as u8,
    }
}

impl BlockPlan {
    /// 教学展示：保留块一块一行，富余块单列，末尾点出该拆哪一副。
    pub fn describe(&self) -> Vec<String> {
        let line = |b: &Block| -> String {
            let tiles = group_tiles(b);
            if b.waits.is_empty() {
                format!("{} {}", b.kind, tiles)
            } else {
                let waits = b
                    .waits
                    .iter()
                    .map(|t| t.label())
                    .collect::<Vec<_>>()
                    .join("、");
                format!("{} {}（等 {}）", b.kind, tiles, waits)
            }
        };
        let mut out = Vec::new();
        for b in self.blocks.iter().filter(|b| b.kept) {
            out.push(line(b));
        }
        for b in self.blocks.iter().filter(|b| !b.kept) {
            out.push(format!("富余 {}", line(b)));
        }
        if !self.floaters.is_empty() {
            let list = self
                .floaters
                .iter()
                .map(|t| t.label())
                .collect::<Vec<_>>()
                .join("、");
            out.push(format!("浮牌 {}", list));
        }
        if self.surplus > 0 {
            let worst = self
                .blocks
                .iter()
                .filter(|b| !b.kept)
                .min_by_key(|b| block_score(b.kind));
            let hint = match worst {
                Some(w) => format!("，该拆的是最差的富余块 {} {}", w.kind, group_tiles(w)),
                None => String::new(),
            };
            out.push(format!(
                "能拆 {} 块、比五搭子多 {} 块{}（保留块重叠等张 {} 种）",
                self.count, self.surplus, hint, self.overlap
            ));
        }
        out
    }
}

fn group_tiles(b: &Block) -> String {
    b.tiles.iter().map(|t| t.label()).collect::<Vec<_>>().join("")
}

/// 纯刻子路线（大对子）向听：闭式公式（仅刻子/对子）。
pub fn shanten_all_triplets(counts: &TileCounts, open_melds: u8) -> i8 {
    if open_melds > MAX_MELDS {
        return 8;
    }
    let mut triplets = 0u8;
    let mut pair_kinds = 0u8;
    for &c in counts.0[..KIND_COUNT].iter() {
        triplets += c / 3;
        if c % 3 == 2 {
            pair_kinds += 1;
        }
    }
    let total_melds = (triplets + open_melds).min(MAX_MELDS);
    let pair = u8::from(pair_kinds >= 1);
    let usable_taatsu = (pair_kinds - pair).min(MAX_MELDS - total_melds);
    let shanten = 8 - 2 * total_melds as i8 - usable_taatsu as i8 - pair as i8;
    shanten.max(WIN_SHANTEN)
}

/// 七对向听。有副露则不成立（返回 None）。
///
/// 四归一（4 张同牌）按 2 对处理，从而与龙七对规则一致。
pub fn shanten_seven_pairs(counts: &TileCounts, open_melds: u8) -> Option<i8> {
    if open_melds > 0 {
        return None;
    }
    let mut pairs: u8 = 0;
    let mut odd_kinds: u8 = 0;
    for &c in counts.0.iter() {
        pairs += c / 2;
        if c % 2 == 1 {
            odd_kinds += 1;
        }
    }
    if pairs >= 7 {
        return Some(WIN_SHANTEN);
    }
    let needed = 7 - pairs;
    let cheap = needed.min(odd_kinds);
    let draws = cheap + 2 * (needed - cheap);
    Some(draws as i8 - 1)
}

/// 当前手牌最快路线向听：标准型与七对取更小值。
pub fn shanten(counts: &TileCounts, open_melds: u8) -> i8 {
    let standard = shanten_standard(counts, open_melds);
    match shanten_seven_pairs(counts, open_melds) {
        Some(sp) => standard.min(sp),
        None => standard,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::Tile;

    fn hand(spec: &[(u8, u8)]) -> TileCounts {
        // (rank, count) 全部取万子
        let mut counts = TileCounts::default();
        for &(rank, n) in spec {
            for _ in 0..n {
                counts.add(Tile(rank - 1));
            }
        }
        counts
    }

    #[test]
    fn complete_standard_hand_is_minus_one() {
        // 123m 456m 789m 123p 55p
        let mut counts = TileCounts::default();
        for t in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13] {
            counts.add(Tile(t));
        }
        assert_eq!(shanten_standard(&counts, 0), WIN_SHANTEN);
        assert_eq!(shanten(&counts, 0), WIN_SHANTEN);
    }

    #[test]
    fn tenpai_hand_is_zero() {
        // 123m 456m 789m 123p 5p (13 张) 听 5p
        let mut counts = TileCounts::default();
        for t in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13] {
            counts.add(Tile(t));
        }
        assert_eq!(shanten_standard(&counts, 0), 0);
        assert_eq!(shanten(&counts, 0), 0);
    }

    #[test]
    fn one_shanten_hand() {
        // 123m 456m 789m 1p 3p 5s (13 张)
        let mut counts = TileCounts::default();
        for t in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 22, 23] {
            counts.add(Tile(t));
        }
        assert_eq!(shanten_standard(&counts, 0), 1);
    }

    #[test]
    fn open_melds_reduce_shanten() {
        // 3 组副露 + 暗手 123m (1 组) + 1p 单张 = 13 张结构 → 听牌
        let mut counts = TileCounts::default();
        for t in [0, 1, 2, 9] {
            counts.add(Tile(t));
        }
        assert_eq!(shanten_standard(&counts, 3), 0);
    }

    #[test]
    fn seven_pairs_shanten_works() {
        // 5 对 + 3 单张 → 1 向听
        let counts = hand(&[(1, 2), (2, 2), (3, 2), (4, 2), (5, 2), (6, 1), (7, 1), (8, 1)]);
        assert_eq!(shanten_seven_pairs(&counts, 0), Some(1));
        // 6 对 + 1 单 → 听牌
        let counts = hand(&[(1, 2), (2, 2), (3, 2), (4, 2), (5, 2), (6, 2), (7, 1)]);
        assert_eq!(shanten_seven_pairs(&counts, 0), Some(0));
        // 有副露 → 不成立
        assert_eq!(shanten_seven_pairs(&counts, 1), None);
    }

    #[test]
    fn seven_pairs_with_quad_is_tenpai() {
        // 3 张 + 5 对 = 13 张，听第 4 张形成龙七对
        let counts = hand(&[(1, 3), (2, 2), (3, 2), (4, 2), (5, 2), (6, 2)]);
        assert_eq!(shanten_seven_pairs(&counts, 0), Some(0));
        // 4 张 + 5 对 = 14 张，已和
        let counts = hand(&[(1, 4), (2, 2), (3, 2), (4, 2), (5, 2), (6, 2)]);
        assert_eq!(shanten_seven_pairs(&counts, 0), Some(WIN_SHANTEN));
    }

    #[test]
    fn standard_decomposition_returns_concrete_blocks() {
        // 123m 456m 789m + 23p + 55p（13 张，0 向听）
        let mut counts = TileCounts::default();
        for t in [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13] {
            counts.add(Tile(t));
        }
        let d = standard_decomposition(&counts, 0);
        assert_eq!(d.shanten, 0);
        assert_eq!(d.melds.len(), 3);
        assert!(d.melds.iter().all(|g| g.len() == 3 && meld_label(g) == "顺子"));
        assert_eq!(d.taatsu, vec![vec![Tile(10), Tile(11)]]);
        assert_eq!(taatsu_label(&d.taatsu[0]), "两面");
        assert_eq!(d.pair, Some(vec![Tile(13), Tile(13)]));
        assert!(d.leftovers.is_empty());

        // 123m 456m 789m + 13p + 5s（13 张，1 向听；5s 为未用牌）
        let mut counts = TileCounts::default();
        for t in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 22] {
            counts.add(Tile(t));
        }
        let d = standard_decomposition(&counts, 0);
        assert_eq!(d.shanten, 1);
        assert_eq!(d.melds.len(), 3);
        assert_eq!(d.taatsu, vec![vec![Tile(9), Tile(11)]]);
        assert_eq!(taatsu_label(&d.taatsu[0]), "嵌张");
        assert!(d.pair.is_none());
        assert_eq!(d.leftovers, vec![Tile(22)]);

        // 边张与对子搭标签
        assert_eq!(taatsu_label(&[Tile(0), Tile(1)]), "边张");
        assert_eq!(taatsu_label(&[Tile(7), Tile(8)]), "边张");
        assert_eq!(taatsu_label(&[Tile(1), Tile(2)]), "两面");
        assert_eq!(taatsu_label(&[Tile(12), Tile(12)]), "对子搭");
    }

    #[test]
    fn compound_245_prefers_ryanmen_over_kanchan() {
        // 123m 456m 789m + 5p + 2s4s5s（13 张）：应拆成 45s 两面 + 未用 2s，而不是 24s 嵌张 + 未用 5s
        let mut counts = TileCounts::default();
        for t in [0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 19, 21, 22] {
            counts.add(Tile(t));
        }
        let d = standard_decomposition(&counts, 0);
        assert_eq!(d.shanten, 1);
        assert_eq!(d.taatsu, vec![vec![Tile(21), Tile(22)]]);
        assert_eq!(taatsu_label(&d.taatsu[0]), "两面");
        assert_eq!(d.leftovers, vec![Tile(13), Tile(19)]);
    }

    #[test]
    fn plan_blocks_exposes_sixth_block_and_worst_shape() {
        // 一手典型的「六搭」：123m 456m + 56p 99p + 12s 78s（2 面子 + 4 搭子 = 6 块）
        let indices = [0u8, 1, 2, 3, 4, 5, 13, 14, 18, 19, 24, 25, 17, 17];
        let tiles: Vec<Tile> = indices.iter().map(|&i| Tile(i)).collect();
        let counts = TileCounts::of(&tiles);
        let plan = plan_blocks(&counts, 0);
        assert_eq!(tiles.len(), 14);
        // 块数必须超过五搭子，且富余块就是最差的边张
        assert!(plan.count >= 6, "应能拆出 ≥6 块，实际 {:?}", plan.blocks);
        assert_eq!(plan.surplus, plan.count as i8 - 5);
        let surplus: Vec<&Block> = plan.blocks.iter().filter(|b| !b.kept).collect();
        assert_eq!(surplus.len(), (plan.count - 5) as usize);
        assert!(
            surplus.iter().all(|b| block_score(b.kind) <= 4),
            "富余块应是搭子：{:?}",
            surplus
        );
        // 保留块数量恰为 5，且总牌张不超过手牌
        let kept = plan.blocks.iter().filter(|b| b.kept).count();
        assert_eq!(kept, 5);
        let used: usize = plan.blocks.iter().map(|b| b.tiles.len()).sum::<usize>()
            + plan.floaters.len();
        assert_eq!(used, 14, "分块 + 浮牌应覆盖全部 14 张");
        // 面子价值 2、搭子价值 1；保留五块的价值合计应落在向听公式区间内
        assert!(plan.units >= 6 && plan.units <= 9, "units={}", plan.units);
        // 富余块正是最差的边张 12s（1 分），两面与对子搭都被保留
        assert_eq!(
            plan.reserve,
            1,
            "富余块应是边张: {:?}",
            plan.blocks
                .iter()
                .map(|b| (b.kind, b.kept, b.tiles.iter().map(|t| t.label()).collect::<String>()))
                .collect::<Vec<_>>()
        );
        assert_eq!(plan.quality, 6 + 6 + 4 + 4 + 3);
        // 展示文本必须点出「比五搭子多」和该拆的富余块
        let desc = plan.describe();
        assert!(
            desc.iter().any(|l| l.contains("比五搭子多")),
            "{:?}",
            desc
        );
        assert!(desc.iter().any(|l| l.starts_with("富余")), "{:?}", desc);
    }

    #[test]
    fn plan_blocks_five_block_hand_has_no_surplus() {
        // 123m 456m 789m 12p 55p（3 面子 + 1 两面 + 1 对）= 正好五块
        let indices = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 13, 13];
        let tiles: Vec<Tile> = indices.iter().map(|&i| Tile(i)).collect();
        let plan = plan_blocks(&TileCounts::of(&tiles), 0);
        assert_eq!(plan.count, 5);
        assert_eq!(plan.surplus, 0);
        assert_eq!(plan.reserve, 0);
        assert!(plan.blocks.iter().all(|b| b.kept));
        assert!(!plan.describe().iter().any(|l| l.contains("比五搭子多")));
    }

    #[test]
    fn surplus_block_reports_why_a_valid_taatsu_is_not_counted() {
        // 一二万 六七万 + 一四八九筒 + 幺鸡二三条（四五六条）：
        // 1 面子 + 4 搭子候选，公式只能算 4 块，落选的那组边张必须被标成富余块而不是浮牌
        let indices = [0u8, 1, 5, 6, 9, 12, 16, 17, 18, 19, 20, 21, 22];
        let tiles: Vec<Tile> = indices.iter().map(|&i| Tile(i)).collect();
        let d = standard_decomposition(&TileCounts::of(&tiles), 0);
        assert_eq!(d.shanten, 3);
        assert_eq!(d.melds.len(), 1);
        assert_eq!(d.taatsu.len() as u8, MAX_BLOCKS - d.melds.len() as u8, "搭子应被顶到块数上限");
        assert_eq!(d.surplus.len(), 1, "应有一组富余搭子: {:?}", d.surplus);
        let g = &d.surplus[0];
        assert_eq!(taatsu_label(g), "边张");
        // 落选的一定是两组同分边张之一（一万二万 / 八筒九筒），不是凭空冒出来的形状
        assert!(
            g == &[Tile(0), Tile(1)] || g == &[Tile(16), Tile(17)],
            "富余块应是边张搭子，实际 {:?}",
            g.iter().map(|t| t.label()).collect::<Vec<_>>()
        );
        // 富余块必须来自未用牌，不能与已算块重复计牌
        for &t in g {
            assert!(d.leftovers.contains(&t), "富余块的牌应在未用牌里");
        }
        assert!(!group_waits(g).is_empty(), "富余搭子要能说明等哪些牌");
    }

    #[test]
    fn no_surplus_block_when_budget_is_not_full() {
        // 123m 456m 789m + 13p + 5s：3 面子 + 1 嵌张 = 4 块，浮牌 5s 单独不成形
        let indices = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 22];
        let tiles: Vec<Tile> = indices.iter().map(|&i| Tile(i)).collect();
        let d = standard_decomposition(&TileCounts::of(&tiles), 0);
        assert_eq!(d.leftovers, vec![Tile(22)]);
        assert!(d.surplus.is_empty(), "块数没满时不该报富余块: {:?}", d.surplus);
    }

    #[test]
    fn standard_decomposition_conserves_tiles_and_matches_breakdown() {
        use crate::wall::shuffled_wall;
        for seed in 0..2000u64 {
            let wall = shuffled_wall(seed);
            let tiles = &wall[..13];
            let counts = TileCounts::of(tiles);
            let b = standard_breakdown(&counts, 0);
            let d = standard_decomposition(&counts, 0);
            assert_eq!(d.shanten, b.shanten, "seed={seed}");
            assert_eq!((d.melds.len() as u8) + d.open_melds, b.melds, "seed={seed}");
            assert_eq!((d.taatsu.len() as u8), b.taatsu, "seed={seed}");
            assert_eq!(u8::from(d.pair.is_some()), b.pair, "seed={seed}");
            assert_eq!(
                8 - 2 * b.melds as i8 - b.taatsu as i8 - b.pair as i8,
                b.shanten,
                "seed={seed}"
            );
            // 牌张守恒：面子 + 搭子 + 将 + 未用牌 == 原手牌
            let mut rebuilt = TileCounts::default();
            for g in &d.melds {
                assert_eq!(g.len(), 3);
                for &t in g {
                    rebuilt.add(t);
                }
            }
            for g in &d.taatsu {
                assert_eq!(g.len(), 2);
                for &t in g {
                    rebuilt.add(t);
                }
            }
            if let Some(p) = &d.pair {
                assert_eq!(p.len(), 2);
                assert_eq!(p[0], p[1]);
                for &t in p {
                    rebuilt.add(t);
                }
            }
            for &t in &d.leftovers {
                rebuilt.add(t);
            }
            assert_eq!(rebuilt, counts, "seed={seed} 牌张未守恒");
            // 富余块必须是「未用牌里真能成的搭子」，且不与已算块争牌（每种张数 ≤ 未用牌）
            let mut surplus = TileCounts::default();
            for g in &d.surplus {
                assert_eq!(g.len(), 2, "seed={seed}");
                assert!(
                    matches!(taatsu_label(g), "两面" | "嵌张" | "边张" | "对子搭"),
                    "seed={seed} 富余块应是合格搭子，实际 {:?}",
                    g.iter().map(|t| t.label()).collect::<Vec<_>>()
                );
                for &t in g {
                    surplus.add(t);
                }
            }
            let mut floats = TileCounts::default();
            for &t in &d.leftovers {
                floats.add(t);
            }
            for kind in 0..KIND_COUNT {
                assert!(
                    surplus.0[kind] <= floats.0[kind],
                    "seed={seed} 富余块张数超出未用牌"
                );
            }
        }
    }

    #[test]
    fn all_triplets_shanten_counts_triplets() {
        // 111m 222m 333m 44m：3 刻 + 将，差 1 组刻子 → 1 向听
        let counts = hand(&[(1, 3), (2, 3), (3, 3), (4, 2)]);
        assert_eq!(shanten_all_triplets(&counts, 0), 1);
        // 4 对 + 1 单：大对子路线 4 向听
        let counts = hand(&[(1, 2), (2, 2), (3, 2), (4, 2), (5, 1)]);
        assert_eq!(shanten_all_triplets(&counts, 0), 4);
        // 4 张同牌：刻子 + 孤张（12 张牌，差 1 组刻子 → 1 向听）
        let counts = hand(&[(1, 4), (2, 3), (3, 3), (4, 2)]);
        assert_eq!(shanten_all_triplets(&counts, 0), 1);
    }
}
