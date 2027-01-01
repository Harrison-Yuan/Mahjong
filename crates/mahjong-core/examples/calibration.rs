//! 算法校准：把「引擎自对弈实测」「组合数学理论值」「教练模型的预测值」三方对齐，
//! 用来回答三个问题：我们的和牌概率估得准不准、危险度模型有没有用、结构性指标
//! 与公开统计（天凤凤皇卓 / 国标平台）的量级是否自洽。
//!
//! 运行：
//!   cargo run --release -p mahjong-core --example calibration -- 6000 all
//!   cargo run --release -p mahjong-core --example calibration -- 20000 struct
//! 模式：`struct`（结构基线）| `theory`（听牌自摸概率 vs 超几何理论）|
//!       `coach`（estimate_win_chance 预测 vs 实际）| `danger`（危险度 vs 实际放铳率）|
//!       `ting`（副露→听牌真值）| `shape`（复合形出现概率，图鉴排序用）|
//!       `uke`（复合形受入强弱，图鉴进张注释用）| `all`
//!
//! `coach` / `danger` 每个决策点都要重算分牌与轻量读牌，样本代价高，建议从 3000 局起步；
//! `struct` / `theory` 便宜，可直接上 2 万局；`shape` 只发牌不打局，样本给到 20 万。

use std::collections::HashMap;
use std::time::Instant;

use mahjong_core::bot::{Bot, ExpertBot, ShantenBot};
use mahjong_core::coach;
use mahjong_core::fan::WinFlags;
use mahjong_core::hand::HandView;
use mahjong_core::phase;
use mahjong_core::read;
use mahjong_core::rules::{default_ruleset, RuleConfig};
use mahjong_core::settle::Outcome;
use mahjong_core::shanten;
use mahjong_core::shape;
use mahjong_core::state::{self, apply, start_hand, Action, Phase, Seat, TableState};
use mahjong_core::tenpai;
use mahjong_core::tile::{Tile, TileCounts};
use mahjong_core::ukeire;
use mahjong_core::wall::{self, PLAYERS};

/// 一条教练预测样本。
struct Pred {
    tenpai: bool,
    predicted: u8,
    won: bool,
}

/// 一条危险度样本。
struct Dgr {
    danger: u8,
    /// 对几家是现物（0..3）
    gen_count: u8,
    /// 分别对 下家 / 对家 / 上家 是否现物
    gen: [bool; 3],
    dealt_in: bool,
    /// 放铳给了哪一家（read.opponents 下标），未放铳为 None
    dealt_to: Option<usize>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let games: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(6000);
    let mode = args
        .get(2)
        .map(String::as_str)
        .unwrap_or("all")
        .to_string();
    println!("捉鸡引擎校准 | 局数={games} 模式={mode}");
    println!("规则：108 张无字、禁吃、独胜制、无豆点胡需 ≥5 番、自摸不限番、杠＝通行证");
    let t0 = Instant::now();
    if mode == "all" || mode == "struct" {
        structure_baseline(games);
    }
    if mode == "all" || mode == "theory" {
        theory_vs_draw(games);
    }
    if mode == "all" || mode == "coach" {
        coach_calibration(games.min(8000));
    }
    if mode == "all" || mode == "danger" {
        danger_calibration(games.min(8000));
    }
    if mode == "all" || mode == "ting" {
        tenpai_by_melds(games.min(20000));
    }
    if mode == "shape" {
        shape_occurrence(games.max(100_000));
    }
    if mode == "uke" {
        shape_uke_table(games.max(2000));
    }
    println!("\n总耗时 {:.1}s", t0.elapsed().as_secs_f64());
}

/// 形状需要的重复结构，降序：`123` → `[1,1,1]`、`223` → `[2,1]`、`2223` → `[3,1]`。
/// 直接复用引擎里的实现，避免实测口径和 `SHAPE_OCCURRENCE` 查表口径漂移。
fn shape_profile(ranks: &[u8]) -> Vec<u8> {
    shape::shape_profile(ranks)
}

/// 这手牌是否在某一个花色里凑齐了该形状（允许手里还有别的牌）。
fn hand_holds(counts: &TileCounts, ranks: &[u8]) -> bool {
    let mut need = [0u8; 10];
    for &r in ranks {
        need[r as usize] += 1;
    }
    (0..3u8).any(|suit| {
        (1..=9u8).all(|r| counts.0[suit as usize * 9 + r as usize - 1] >= need[r as usize])
    })
}

/// 复合形出现概率：随机起手 13 张里，同花色含该形状的手数占比。
/// 图鉴（`shape::catalog`）的排序就用这张表，所以数字必须能在这里复现：
/// `cargo run --release -p mahjong-core --example calibration -- 200000 shape`
fn shape_occurrence(samples: u64) {
    println!("\n=== 6. 复合形出现概率（随机起手 13 张，样本 {samples}）===");
    let catalog = shape::catalog();
    let mut profiles: Vec<Vec<u8>> = Vec::new();
    for g in &catalog {
        let p = shape_profile(&g.ranks);
        if !profiles.contains(&p) {
            profiles.push(p);
        }
    }
    profiles.sort_by(|a, b| b.cmp(a));
    // 预计算：每个形状的点表 + 它属于哪个结构档，线程里只读这些切片
    let ranks: Vec<Vec<u8>> = catalog.iter().map(|g| g.ranks.clone()).collect();
    let prof_of: Vec<usize> = ranks
        .iter()
        .map(|r| {
            let p = shape_profile(r);
            profiles.iter().position(|pp| *pp == p).expect("档位来自同一批形状")
        })
        .collect();
    let n_profiles = profiles.len();
    let n_shapes = ranks.len();
    let ranks = &ranks;
    let prof_of = &prof_of;
    let threads = std::thread::available_parallelism()
        .map(|p| p.get())
        .unwrap_or(1)
        .min(16);
    let chunk = (samples + threads as u64 - 1) / threads as u64;
    let mut hit = vec![0u64; n_profiles];
    let mut shape_hit: Vec<u64> = vec![0; n_shapes];
    let t0 = Instant::now();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|tid| {
                let start = tid as u64 * chunk;
                let end = ((tid as u64 + 1) * chunk).min(samples);
                scope.spawn(move || {
                    let mut local_hit = vec![0u64; n_profiles];
                    let mut local_shape = vec![0u64; n_shapes];
                    for seed in start..end {
                        let wall = wall::shuffled_wall(seed);
                        let counts = TileCounts::of(&wall[..13]);
                        let mut present = vec![false; n_profiles];
                        for (si, r) in ranks.iter().enumerate() {
                            if hand_holds(&counts, r) {
                                local_shape[si] += 1;
                                present[prof_of[si]] = true;
                            }
                        }
                        for (pi, &ok) in present.iter().enumerate() {
                            if ok {
                                local_hit[pi] += 1;
                            }
                        }
                    }
                    (local_hit, local_shape)
                })
            })
            .collect();
        for h in handles {
            let (lh, ls) = h.join().expect("线程 panic");
            for (a, b) in hit.iter_mut().zip(lh) {
                *a += b;
            }
            for (a, b) in shape_hit.iter_mut().zip(ls) {
                *a += b;
            }
        }
    });
    println!("  按重复结构（某花色里出现即算，同结构不同点位同概率）：");
    println!("  结构        至少出现一种   单形均值   形状数  代表形状");
    let mut order: Vec<usize> = (0..profiles.len()).collect();
    order.sort_by(|&a, &b| {
        (hit[b] as f64).partial_cmp(&(hit[a] as f64)).unwrap().then(b.cmp(&a))
    });
    for pi in order {
        let p = &profiles[pi];
        let pct = hit[pi] as f64 * 100.0 / samples as f64;
        let members: Vec<String> = catalog
            .iter()
            .filter(|g| shape_profile(&g.ranks) == *p)
            .map(|g| g.ranks.iter().map(|r| r.to_string()).collect::<String>())
            .collect();
        let per: Vec<f64> = catalog
            .iter()
            .enumerate()
            .filter(|(_, g)| shape_profile(&g.ranks) == *p)
            .map(|(si, _)| shape_hit[si] as f64 * 100.0 / samples as f64)
            .collect();
        let mean = per.iter().sum::<f64>() / per.len() as f64;
        println!(
            "  {:<10} {:>10.2}% {:>8.2}%  {:>5}  {}",
            p.iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join("+"),
            pct,
            mean,
            members.len(),
            if members.len() <= 6 {
                members.join(" ")
            } else {
                format!("{} …", members[..6].join(" "))
            }
        );
    }
    // 对称性自检：同一结构下各点位的出现率应只差在抽样噪声里
    println!("  同结构点位间最大极差（应接近 0，否则说明形状判定受点位影响）：");
    for p in &profiles {
        let vals: Vec<f64> = catalog
            .iter()
            .enumerate()
            .filter(|(_, g)| shape_profile(&g.ranks) == *p)
            .map(|(si, _)| shape_hit[si] as f64 * 100.0 / samples as f64)
            .collect();
        if vals.len() > 1 {
            let spread = vals.iter().fold(f64::MIN, |a, &b| a.max(b))
                - vals.iter().fold(f64::MAX, |a, &b| a.min(b));
            println!(
                "  {} {:>3} 种 → 极差 {:.3}pt",
                p.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("+"),
                vals.len(),
                spread
            );
        }
    }
    println!("  耗时 {:.1}s", t0.elapsed().as_secs_f64());
}

/// 一手 13 张牌的（整手受入枚数，标准型向听）。受入口径同 `ukeire::ukeire_total`，
/// 但只用标准型向听判降，避免七对路线把双对子之类的形状额外抬高。
fn hand_measure(hand: &[Tile]) -> (u16, i8) {
    let counts = TileCounts::of(hand);
    let current = shanten::shanten_standard(&counts, 0);
    let mut uke = 0u16;
    for k in 0..27u8 {
        let t = Tile::from_suited(k / 9, k % 9 + 1);
        let left = 4u8.saturating_sub(counts.count(t));
        if left == 0 {
            continue;
        }
        let mut next = counts;
        next.add(t);
        if shanten::shanten_standard(&next, 0) < current {
            uke += left as u16;
        }
    }
    (uke, current)
}

/// 复合形谁进张多、谁更容易往胡牌走：
/// ① 局部受入 = `shape::shape_uke` 的精确枚举值（引擎运行时也在算同一份）；
/// ② 整手受入 = 把形状塞进随机起手实测（其余牌只从**另外两门**抽，保证这一门只有这组牌，
///    整手受入的差别就能归因到形状本身），同时报平均向听。
/// 复现：`cargo run --release -p mahjong-core --example calibration -- 400000 uke`
/// （4 万组与 40 万组的家族汇总差 ≤0.25 枚，图鉴文案取 40 万组那一版）
fn shape_uke_table(samples: u64) {
    println!("\n=== 7. 复合形受入（局部枚举 + 整手实测，样本 {samples}）===");
    let catalog = shape::catalog_all();
    let n = catalog.len();
    let ranks: Vec<Vec<u8>> = catalog.iter().map(|g| g.ranks.clone()).collect();

    // ① 局部精确枚举
    println!("  ① 局部有效进张（精确枚举，牌墙 108 张、起手外可摸 95 张）：");
    println!("  家族            形状    张数  种  枚  一步成面子  块贡献 角色      摸几张兑现一次");
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| {
        catalog[b]
            .uke
            .tiles
            .cmp(&catalog[a].uke.tiles)
            .then_with(|| catalog[b].uke.meld_tiles.cmp(&catalog[a].uke.meld_tiles))
    });
    for &i in &idx {
        let g = &catalog[i];
        let u = g.uke;
        println!(
            "  {:<14} {:<6} {:>4} {:>3} {:>3} {:>10} {:>6} {:<8} {:>14.1}",
            g.name,
            g.ranks
                .iter()
                .map(|r| r.to_string())
                .collect::<Vec<_>>()
                .join(""),
            g.ranks.len(),
            u.kinds,
            u.tiles,
            u.meld_tiles,
            g.units,
            g.role.name(),
            95.0 / u.tiles as f64
        );
    }

    // ①b 折叠后的图鉴：同家族同数值的点位并成一条，看谁被并掉、谁必须单列
    let folded = shape::catalog();
    println!("  ①b 图鉴折叠结果（{} 条点位 → {} 条代表项）：", n, folded.len());
    println!("  家族            代表    张数  枚  块贡献 角色      同档点位数  被折叠的点位");
    for g in &folded {
        println!(
            "  {:<14} {:<6} {:>4} {:>3} {:>6} {:<8} {:>10}  {}",
            g.name,
            g.ranks
                .iter()
                .map(|r| r.to_string())
                .collect::<Vec<_>>()
                .join(""),
            g.ranks.len(),
            g.uke.tiles,
            g.units,
            g.role.name(),
            g.variant_count,
            if g.also.is_empty() { "—" } else { g.also.as_str() }
        );
    }
    let sum_variants: u8 = folded.iter().map(|g| g.variant_count).sum();
    println!("  折叠自检：{} 条代表项覆盖 {} 个点位（应等于 {}）", folded.len(), sum_variants, n);
    // 各角色的条目数
    for role in [
        shape::ShapeRole::Anchor,
        shape::ShapeRole::Core,
        shape::ShapeRole::Flex,
        shape::ShapeRole::Reserve,
    ] {
        let members: Vec<String> = folded
            .iter()
            .filter(|g| g.role == role)
            .map(|g| {
                format!(
                    "{}({})",
                    g.ranks
                        .iter()
                        .map(|r| r.to_string())
                        .collect::<String>(),
                    g.uke.tiles
                )
            })
            .collect();
        println!(
            "  {:<6} {:>2} 条：{}",
            role.name(),
            members.len(),
            members.join(" ")
        );
    }

    // 家族聚合：只在同张数之间比（5 张的形状当然比 3 张的进张多，跨档比没有意义）
    println!("  家族均值（同张数内从强到弱）：");
    for size in 3usize..=5usize {
        let mut rows: Vec<(String, usize, usize, usize, usize)> = Vec::new();
        for g in catalog.iter().filter(|g| g.ranks.len() == size) {
            let u = g.uke;
            match rows.iter_mut().find(|row| row.0 == g.name) {
                Some((_, c, k, t, m)) => {
                    *c += 1;
                    *k += u.kinds as usize;
                    *t += u.tiles as usize;
                    *m += u.meld_tiles as usize;
                }
                None => rows.push((
                    g.name.clone(),
                    1,
                    u.kinds as usize,
                    u.tiles as usize,
                    u.meld_tiles as usize,
                )),
            }
        }
        if rows.is_empty() {
            continue;
        }
        // 按平均枚数降序（交叉相乘避开浮点）
        rows.sort_by(|a, b| (b.3 * a.1).cmp(&(a.3 * b.1)));
        println!("  {size} 张形状：");
        for (name, c, k, t, m) in &rows {
            println!(
                "    {:<14} {:>2} 种 → 进张 {:.1} 种 / {:.1} 枚 / 一步成面子 {:.1} 枚",
                name,
                c,
                *k as f64 / *c as f64,
                *t as f64 / *c as f64,
                *m as f64 / *c as f64
            );
        }
    }

    // ② 整手实测（同种子配对）：形状固定在万门，其余 13−n 张从另外两门随机补；
    //    对照组换成「同样张数的随机万门牌 + 同一批填充牌」，差值才是这个摆法本身的贡献。
    let shape_tiles: Vec<Vec<Tile>> = ranks
        .iter()
        .map(|r| r.iter().map(|&x| Tile::from_suited(0, x)).collect())
        .collect();
    let shape_tiles = &shape_tiles;
    let threads = std::thread::available_parallelism()
        .map(|p| p.get())
        .unwrap_or(1)
        .min(16);
    let chunk = (samples + threads as u64 - 1) / threads as u64;
    let mut sum_uke = vec![0u64; n];
    let mut sum_sh = vec![0i64; n];
    let mut cnt = vec![0u64; n];
    let mut base_uke = [0u64; 3];
    let mut base_sh = [0i64; 3];
    let mut base_cnt = [0u64; 3];
    let t0 = Instant::now();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|tid| {
                let start = tid as u64 * chunk;
                let end = ((tid as u64 + 1) * chunk).min(samples);
                scope.spawn(move || {
                    let mut lu = vec![0u64; n];
                    let mut ls = vec![0i64; n];
                    let mut lc = vec![0u64; n];
                    let mut bu = [0u64; 3];
                    let mut bs = [0i64; 3];
                    let mut bc = [0u64; 3];
                    for seed in start..end {
                        let wall = wall::shuffled_wall(seed);
                        let other: Vec<Tile> =
                            wall.iter().copied().filter(|t| t.suit_index() != 0).collect();
                        let wan: Vec<Tile> =
                            wall.iter().copied().filter(|t| t.suit_index() == 0).collect();
                        for (si, st) in shape_tiles.iter().enumerate() {
                            let size = st.len();
                            if other.len() < 13 - size {
                                continue;
                            }
                            let mut hand = st.clone();
                            hand.extend_from_slice(&other[..13 - size]);
                            let (uke, sh) = hand_measure(&hand);
                            lu[si] += uke as u64;
                            ls[si] += sh as i64;
                            lc[si] += 1;
                        }
                        for bi in 0..3usize {
                            let size = bi + 3;
                            if wan.len() < size || other.len() < 13 - size {
                                continue;
                            }
                            let mut hand = wan[..size].to_vec();
                            hand.extend_from_slice(&other[..13 - size]);
                            let (uke, sh) = hand_measure(&hand);
                            bu[bi] += uke as u64;
                            bs[bi] += sh as i64;
                            bc[bi] += 1;
                        }
                    }
                    (lu, ls, lc, bu, bs, bc)
                })
            })
            .collect();
        for h in handles {
            let (lu, ls, lc, bu, bs, bc) = h.join().expect("线程 panic");
            for (a, b) in sum_uke.iter_mut().zip(lu) {
                *a += b;
            }
            for (a, b) in sum_sh.iter_mut().zip(ls) {
                *a += b;
            }
            for (a, b) in cnt.iter_mut().zip(lc) {
                *a += b;
            }
            for i in 0..3usize {
                base_uke[i] += bu[i];
                base_sh[i] += bs[i];
                base_cnt[i] += bc[i];
            }
        }
    });
    let base: Vec<(f64, f64)> = (0..3)
        .map(|i| {
            (
                base_uke[i] as f64 / base_cnt[i] as f64,
                base_sh[i] as f64 / base_cnt[i] as f64,
            )
        })
        .collect();
    println!("  对照组（随机万门 n 张 + 同批填充，n=3/4/5）：受入 {:.2} / {:.2} / {:.2}，向听 {:.3} / {:.3} / {:.3}",
        base[0].0, base[1].0, base[2].0, base[0].1, base[1].1, base[2].1);
    let mut whole: Vec<(usize, f64, f64, f64, f64)> = (0..n)
        .map(|i| {
            let bi = catalog[i].ranks.len() - 3;
            let uke = sum_uke[i] as f64 / cnt[i] as f64;
            let sh = sum_sh[i] as f64 / cnt[i] as f64;
            (i, uke, uke - base[bi].0, sh, sh - base[bi].1)
        })
        .collect();
    // 按「相对随机牌的受入增益」排序，这才是形状本身的功劳
    whole.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    println!("  ② 整手实测（Δ = 相对同张数随机万门牌的差，同种子配对）：");
    println!("  家族            形状    整手受入    Δ受入   平均向听   Δ向听");
    for (i, uke, duke, sh, dsh) in &whole {
        let g = &catalog[*i];
        println!(
            "  {:<14} {:<6} {:>8.2} {:>+8.2} {:>9.3} {:>+7.3}",
            g.name,
            g.ranks
                .iter()
                .map(|r| r.to_string())
                .collect::<Vec<_>>()
                .join(""),
            uke,
            duke,
            sh,
            dsh
        );
    }
    // 家族汇总（同张数内）：Δ向听 < 0 = 比同样张数的随机牌更快听牌
    println!("  家族汇总（同张数内按 Δ向听 从好到差）：");
    for size in 3usize..=5usize {
        let mut rows: Vec<(String, f64, f64, f64, usize)> = Vec::new();
        for (i, uke, duke, _, dsh) in &whole {
            if catalog[*i].ranks.len() != size {
                continue;
            }
            match rows.iter_mut().find(|r| r.0 == catalog[*i].name) {
                Some((_, sd, ss, su, c)) => {
                    *sd += duke;
                    *ss += dsh;
                    *su += uke;
                    *c += 1;
                }
                None => rows.push((catalog[*i].name.clone(), *duke, *dsh, *uke, 1)),
            }
        }
        rows.sort_by(|a, b| {
            (a.2 / a.4 as f64).partial_cmp(&(b.2 / b.4 as f64)).unwrap()
        });
        println!("  {size} 张：");
        for (name, sd, ss, su, c) in &rows {
            println!(
                "    {:<14} Δ受入 {:>+6.2} 枚 / 整手受入 {:>5.2} 枚 / Δ向听 {:>+6.3} 步",
                name,
                sd / *c as f64,
                su / *c as f64,
                ss / *c as f64
            );
        }
    }
    // 一致性自检：局部枚数排序与整手 Δ受入 排序是否同向（Spearman 粗算）
    // 两边都按「从大到小」排名，否则算出来的符号是反的
    let mut rank_local = vec![0usize; n];
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| catalog[b].uke.tiles.cmp(&catalog[a].uke.tiles));
    for (pos, &i) in order.iter().enumerate() {
        rank_local[i] = pos;
    }
    let mut rank_whole = vec![0usize; n];
    for (pos, (i, _, _, _, _)) in whole.iter().enumerate() {
        rank_whole[*i] = pos;
    }
    let nf = n as f64;
    let rho = 1.0
        - 6.0 * rank_local
            .iter()
            .zip(&rank_whole)
            .map(|(a, b)| (*a as f64 - *b as f64).powi(2))
            .sum::<f64>()
            / (nf * (nf * nf - 1.0));
    println!("  局部枚数排序 vs 整手 Δ受入 排序 Spearman ρ = {rho:.3}");
    println!("  耗时 {:.1}s", t0.elapsed().as_secs_f64());
}

/// 读牌启发式的真值校验：按（副露组数 × 牌河张数档）统计对手「实际已听牌」的比例，
/// 与 read.rs 的打分公式（副露基线 + 牌河每张 4 分封顶 46 + 末盘 8 分）逐项对比。
fn tenpai_by_melds(games: u64) {
    println!("\n=== 5. 副露 / 牌河 → 真实听牌率（read.rs 打分表的真值校验）===");
    let rules = default_ruleset();
    let bot = mk_bot("expert");
    // (副露组数, 牌河档) -> (样本, 已听牌)
    let mut hist: HashMap<(u8, u8), (u64, u64)> = HashMap::new();
    let mut seed = 61_000_000u64;
    for _ in 0..games {
        let mut st = start_hand(rules.id.as_str(), seed, None, 0);
        seed += 1;
        let mut guard = 0;
        while st.phase != Phase::Settled && guard < 1000 {
            guard += 1;
            let cur = st.acting_seat().expect("应有人行动");
            if cur == Seat(0) {
                for i in 1..4u8 {
                    let s = Seat(i);
                    let p = st.player(s);
                    let m = p.meld_count().min(4);
                    let band = (p.discards.len() as u8 / 6).min(6);
                    // 与流局查叫同一口径：该家当前是否已听牌（含刚摸牌的情形）
                    let tenpai = state::is_tenpai_player(&st, &rules, s);
                    let e = hist.entry((m, band)).or_insert((0, 0));
                    e.0 += 1;
                    e.1 += tenpai as u64;
                }
            }
            let a = bot.choose(&st, &rules, cur);
            apply(&mut st, &rules, cur, a).expect("Bot 动作应合法");
        }
        let _ = 0;
    }
    // 直接引用 read.rs 的模型常量：本脚本与模型不可能各说一套话
    let est = |melds: u8, discards: usize, late: bool| -> u8 {
        let m = (melds as usize).min(4);
        let mut tp = read::TING_BASE[m] + (discards as i32 * read::TING_STEP[m]) / 10;
        if late {
            tp += read::TING_LATE_BONUS;
        }
        tp.clamp(0, read::TING_CAP) as u8
    };
    let mut keys: Vec<(u8, u8)> = hist.keys().copied().collect();
    keys.sort_unstable();
    println!("  副露｜牌河张数｜样本｜实测听牌率｜read.rs 估计（同档代表值）｜差");
    for (m, band) in keys {
        let (n, tp) = hist[&(m, band)];
        if n < 400 {
            continue;
        }
        let dcount = (band * 6 + 3) as usize;
        let rate = tp as f64 * 100.0 / n as f64;
        let e = est(m, dcount, false) as f64;
        println!(
            "  {}组｜{:>2}–{:<2}｜{:>7}｜{:>5.1}%｜{:>3.0}｜{:+.1}pt",
            m,
            band * 6,
            band * 6 + 5,
            n,
            rate,
            e,
            rate - e
        );
    }
    println!("  （估计列取非末盘口径；末盘另加 4 分。实测是「轮到本家决策时该家的瞬时状态」）");
}

/// 造一个 Bot：`speed` 用纯速度启发式（零防守），其余用专家口径（默认 `defense_scale = 0`）。
/// `expert_def1` = 旧口径防守权重 1.0，`expert_halndef` = 0.5，`expert_tingdef` = 只在报听时防守；
/// 都是防守消融档，用来量「防守值多少分、放铳率是不是实力的可分辨指标」。
fn mk_bot(kind: &str) -> Box<dyn Bot> {
    let d = ExpertBot::default();
    match kind {
        "speed" => Box::new(ShantenBot),
        "expert_nodefense" => Box::new(ExpertBot { defense_scale: 0.0, ..d }),
        "expert_def1" => Box::new(ExpertBot { defense_scale: 1.0, ..d }),
        "expert_halndef" => Box::new(ExpertBot { defense_scale: 0.5, ..d }),
        "expert_gen0" => Box::new(ExpertBot { gen_discount: 0.0, ..d }),
        "expert_tingdef" => Box::new(ExpertBot { defense_ting_only: true, ..d }),
        _ => Box::new(d),
    }
}

/// 结构基线：四家同级时的和牌率 / 荒庄率 / 放铳率 / 番数 / 巡目，并检查座位无偏。
fn structure_baseline(games: u64) {
    println!("\n=== 1. 结构基线（四家同级自对弈）===");
    let rules = default_ruleset();
    for lineup in ["expert", "expert_def1", "expert_halndef", "speed"] {
        let t = Instant::now();
        let bots: Vec<Box<dyn Bot>> = (0..PLAYERS).map(|_| mk_bot(lineup)).collect();
        let mut wins = [0u32; 4];
        let mut draws = 0u32;
        let mut self_draw = 0u32;
        let mut discard_win = 0u32;
        let mut fan_sum = 0u64;
        let mut fan_n = 0u64;
        let mut gang_sum = 0u64;
        let mut ting_sum = 0u64;
        let mut my_turns = 0u64;
        let mut deal_ins = 0u32;
        let mut my_discards = 0u32;
        let mut stage_hist: HashMap<&'static str, u64> = HashMap::new();
        let mut unfinish = 0u64;
        let mut seed = 5_000_000u64;
        for _ in 0..games {
            let mut st = start_hand(rules.id.as_str(), seed, None, 0);
            seed += 1;
            let mut guard = 0;
            while st.phase != Phase::Settled && guard < 1000 {
                guard += 1;
                let cur = st.acting_seat().expect("非终局应有人行动");
                if matches!(st.phase, Phase::Discard) && cur == Seat(0) {
                    my_turns += 1;
                    let clock = phase::Clock::of(&st);
                    *stage_hist.entry(clock.stage.label()).or_insert(0) += 1;
                }
                let a = bots[cur.index()].choose(&st, &rules, cur);
                if cur == Seat(0) && matches!(a, Action::Discard { .. }) {
                    my_discards += 1;
                }
                if matches!(
                    a,
                    Action::GangMing { .. } | Action::GangAn { .. } | Action::GangBu { .. }
                ) {
                    gang_sum += 1;
                }
                if matches!(a, Action::DeclareTing { .. }) {
                    ting_sum += 1;
                }
                apply(&mut st, &rules, cur, a).expect("Bot 动作应合法");
            }
            let Some(settle) = st.settlement.as_ref() else {
                unfinish += 1;
                continue;
            };
            match &settle.outcome {
                Outcome::Win {
                    winner,
                    self_draw: sd,
                    from,
                    ..
                } => {
                    wins[winner.index()] += 1;
                    if *sd {
                        self_draw += 1;
                    } else {
                        discard_win += 1;
                        if *from == Some(Seat(0)) {
                            deal_ins += 1;
                        }
                    }
                    if let Some(sheet) = &settle.fan_sheet {
                        fan_sum += sheet.fan_total as u64;
                        fan_n += 1;
                    }
                }
                Outcome::Draw => draws += 1,
            }
        }
        let g = (games - unfinish) as f64;
        println!("\n[{lineup}] {games} 局（{:.1}s，未收敛 {unfinish}）", t.elapsed().as_secs_f64());
        println!(
            "  有和牌局率 {:.2}%（荒庄 {:.2}%）｜天凤凤皇卓参照：每局有结果 ≈84%、流局 16.2%",
            (g - draws as f64) * 100.0 / g,
            draws as f64 * 100.0 / g
        );
        let per: Vec<String> = wins
            .iter()
            .map(|w| format!("{:.1}%", *w as f64 * 100.0 / g))
            .collect();
        println!(
            "  四家各自和牌率 {}｜零和四人游戏理论值 25.0%（凤皇卓参照：每人每局 21.1%）",
            per.join(" / ")
        );
        let spread =
            *wins.iter().max().unwrap() as f64 - *wins.iter().min().unwrap() as f64;
        println!(
            "  座位偏置 {:.2}pt（应接近 0；>1.5pt 说明发牌或决策有结构性偏置）",
            spread * 100.0 / g
        );
        let win_total = (self_draw + discard_win).max(1) as f64;
        println!(
            "  和牌里自摸占 {:.1}%、点胡占 {:.1}%（自摸不限番而点胡有门槛 → 自摸应占优）",
            self_draw as f64 * 100.0 / win_total,
            discard_win as f64 * 100.0 / win_total
        );
        println!(
            "  和牌平均 {:.2} 番｜杠 {:.2} 次/局｜报听 {:.2} 次/局｜本家放铳 {:.2}%／手（{} 手出牌）",
            fan_sum as f64 / fan_n.max(1) as f64,
            gang_sum as f64 / g,
            ting_sum as f64 / g,
            deal_ins as f64 * 100.0 / my_discards.max(1) as f64,
            my_discards
        );
        println!(
            "  本家平均 {:.1} 手后终局｜决策时点阶段占比 开局 {:.0}% / 中盘 {:.0}% / 末盘 {:.0}%",
            my_turns as f64 / g,
            stage_hist.get("开局").copied().unwrap_or(0) as f64 * 100.0 / my_turns.max(1) as f64,
            stage_hist.get("中盘").copied().unwrap_or(0) as f64 * 100.0 / my_turns.max(1) as f64,
            stage_hist.get("末盘").copied().unwrap_or(0) as f64 * 100.0 / my_turns.max(1) as f64
        );
    }
}

/// 组合数学校验：真实发牌序列里的听牌自摸率 vs 超几何理论值。
fn theory_vs_draw(trials: u64) {
    println!("\n=== 2. 听牌自摸概率：实测 vs 超几何理论 ===");
    let rules = default_ruleset();
    let flags = WinFlags::default();
    let mut hit = 0u64;
    let mut theo_sum = 0.0f64;
    let mut expect_sum = 0.0f64;
    let mut truth_sum = 0.0f64;
    let mut m_sum = 0.0f64;
    let mut wall_sum = 0.0f64;
    let mut n_trials = 0u64;
    let mut seed = 77_000_000u64;
    let mut bad_remaining = 0u64;
    let mut by_wait: HashMap<u8, (u64, u64, f64, f64)> = HashMap::new();
    let mut n_draws_hist: HashMap<u64, u64> = HashMap::new();
    // 看不见的牌 = 108 − 自己 13 张 = 95 张，其中只有牌墙 55 张能被摸到
    let unseen: f64 = (108 - 13) as f64;
    while n_trials < trials {
        seed += 1;
        let wall = wall::shuffled_wall(seed);
        // 与 start_hand 同样的切法：庄 14 张、闲各 13 张，牌墙余 55
        let hand_tiles = &wall[14..27];
        let stack = &wall[53..];
        let counts = TileCounts::of(hand_tiles);
        if shanten::shanten(&counts, 0) != 0 {
            continue;
        }
        let hv = HandView::from_concealed(counts);
        let ws = tenpai::waits(&hv, &counts, flags, &rules);
        if ws.is_empty() {
            continue;
        }
        let m: u64 = ws.iter().map(|w| w.remaining as u64).sum();
        // 硬校验：剩余枚数必须等于 4 − 自己手里已有的张数
        for w in &ws {
            if w.remaining != 4 - counts.count(w.tile) {
                bad_remaining += 1;
            }
        }
        // 摸牌顺序：庄先摸，本家（座位 1）摸 stack[1], stack[5], ...
        let mine: Vec<Tile> = (0..)
            .map(|i| 1usize + i * PLAYERS)
            .take_while(|&i| i < stack.len())
            .map(|i| stack[i])
            .collect();
        let n = mine.len() as u64;
        *n_draws_hist.entry(n).or_insert(0) += 1;
        // 三种口径：
        //  A 天真值：把 waits.remaining（= 4 − 我手里已有枚数，即「我看不见的牌」）全当成牌墙里的牌
        //  B 期望值：看不见的 95 张里只有 55 张在牌墙，期望可摸枚数 = m × 55/95
        //  C 真值：本局牌墙里实际存在的目标枚数（含对手暗手扣掉的）
        let naive = 1.0 - hypergeom_miss(stack.len() as u64, m, n);
        let expect = 1.0 - hypergeom_miss(stack.len() as u64, (m as f64 * stack.len() as f64 / unseen as f64).round() as u64, n);
        let in_wall: u64 = ws
            .iter()
            .map(|w| stack.iter().filter(|&&t| t == w.tile).count() as u64)
            .sum();
        let truth = 1.0 - hypergeom_miss(stack.len() as u64, in_wall, n);
        let got = mine.iter().any(|t| ws.iter().any(|w| w.tile == *t));
        hit += got as u64;
        theo_sum += naive;
        expect_sum += expect;
        truth_sum += truth;
        m_sum += m as f64;
        wall_sum += in_wall as f64;
        n_trials += 1;
        let e = by_wait.entry(m.min(12) as u8).or_insert((0, 0, 0.0, 0.0));
        e.0 += got as u64;
        e.1 += 1;
        e.2 += naive;
        e.3 += truth;
    }
    let n = n_trials as f64;
    println!(
        "  样本 {} 手听牌（本家自摸 {} 次，牌墙 {} 张，看不见 {} 张）",
        n_trials,
        n_draws_hist.keys().max().copied().unwrap_or(0),
        stack_note(),
        unseen as u64
    );
    println!(
        "  平均等张：账面（4−手里已有）{:.2} 张 → 牌墙里实际存在 {:.2} 张（系数 {:.2}）",
        m_sum / n,
        wall_sum / n,
        wall_sum / m_sum
    );
    println!("  实测自摸率 {:.2}%", hit as f64 * 100.0 / n);
    println!(
        "    A 天真口径（把账面枚数全当在墙里）  {:.2}%｜偏差 {:+.2}pt ← 高估",
        theo_sum * 100.0 / n,
        (hit as f64 - theo_sum) * 100.0 / n
    );
    println!(
        "    B 期望口径（枚数 × 墙/未见 = ×{:.2}）   {:.2}%｜偏差 {:+.2}pt",
        stack_note() as f64 / unseen,
        expect_sum * 100.0 / n,
        (hit as f64 - expect_sum) * 100.0 / n
    );
    println!(
        "    C 真值口径（本局墙内实际枚数）      {:.2}%｜偏差 {:+.2}pt ← 应≈0",
        truth_sum * 100.0 / n,
        (hit as f64 - truth_sum) * 100.0 / n
    );
    if bad_remaining > 0 {
        println!("  警告：{bad_remaining} 处 waits.remaining 与牌池实际不符！");
    } else {
        println!("  硬校验通过：所有 waits.remaining = 4 − 手里已有枚数（牌池无超发）");
    }
    let mut keys: Vec<u8> = by_wait.keys().copied().collect();
    keys.sort_unstable();
    println!("  按账面等张枚数分档（天真理论 / 墙内真值 / 实测）：");
    for k in keys {
        let (h, t, naive, truth) = by_wait[&k];
        if t < 30 {
            continue;
        }
        println!(
            "    等 {:>2} 张｜n={:>6}｜天真 {:.1}%｜真值 {:.1}%｜实测 {:.1}%｜天真偏差 {:+.1}pt",
            k,
            t,
            naive / t as f64 * 100.0,
            truth / t as f64 * 100.0,
            h as f64 * 100.0 / t as f64,
            (h as f64 - naive) * 100.0 / t as f64
        );
    }
    println!("  对照：estimate_win_chance(0, …) 的基数 31.5 / 37.4 / 50.4%（≤4 / 5–8 / ≥9 张，含点胡通道）");
}

/// 牌墙张数（供文案引用，避免硬编码漂移）。
fn stack_note() -> usize {
    phase::WALL_AT_DEAL
}

/// 连续 n 次无放回抽样都摸不到 m 张目标牌的概率 = C(r-m, n) / C(r, n)。
fn hypergeom_miss(r: u64, m: u64, n: u64) -> f64 {
    if m == 0 {
        return 1.0;
    }
    if r < m + n {
        // 牌墙比「目标牌 + 抽样次数」还短，理论上必然摸不到部分样本，按可用长度截断
        return hypergeom_miss(r, m, r.saturating_sub(m));
    }
    let mut p = 1.0f64;
    for i in 0..n {
        p *= (r - m - i) as f64 / (r - i) as f64;
    }
    p
}

/// 教练和牌率预测的校准曲线：预测 X% 的决策点，实际和牌率是多少。
fn coach_calibration(games: u64) {
    println!("\n=== 3. estimate_win_chance 预测 vs 实际（本家视角）===");
    let rules = default_ruleset();
    let bot = mk_bot("expert");
    let mut preds: Vec<Pred> = Vec::new();
    let mut seed = 31_000_000u64;
    for _ in 0..games {
        let mut st = start_hand(rules.id.as_str(), seed, None, 0);
        seed += 1;
        let mut mine: Vec<Pred> = Vec::new();
        let mut guard = 0;
        while st.phase != Phase::Settled && guard < 1000 {
            guard += 1;
            let cur = st.acting_seat().expect("应有人行动");
            let a = bot.choose(&st, &rules, cur);
            if cur == Seat(0) {
                if let Action::Discard { tile } = a {
                    if let Some(p) = predict_for_seat(&st, &rules, Seat(0), tile) {
                        mine.push(p);
                    }
                }
            }
            apply(&mut st, &rules, cur, a).expect("Bot 动作应合法");
        }
        let won = st
            .settlement
            .as_ref()
            .map(|s| matches!(&s.outcome, Outcome::Win { winner, .. } if *winner == Seat(0)))
            .unwrap_or(false);
        for mut p in mine {
            p.won = won;
            preds.push(p);
        }
    }
    let n = preds.len() as f64;
    let base = preds.iter().filter(|p| p.won).count() as f64 * 100.0 / n;
    let mean_pred = preds.iter().map(|p| p.predicted as f64).sum::<f64>() / n;
    println!(
        "  决策样本 {} 个（{} 局）｜平均预测 {:.1}%｜实际和牌 {:.1}%｜总体偏差 {:+.1}pt",
        preds.len(),
        games,
        mean_pred,
        base,
        base - mean_pred
    );
    for tenpai in [true, false] {
        let sub: Vec<&Pred> = preds.iter().filter(|p| p.tenpai == tenpai).collect();
        if sub.len() < 50 {
            println!("  {}：样本不足（{}）", if tenpai { "已听牌" } else { "未听牌" }, sub.len());
            continue;
        }
        let act = sub.iter().filter(|p| p.won).count() as f64 * 100.0 / sub.len() as f64;
        let mp = sub.iter().map(|p| p.predicted as f64).sum::<f64>() / sub.len() as f64;
        println!(
            "  {}（n={}，平均预测 {:.1}%，实际 {:.1}%，偏差 {:+.1}pt）",
            if tenpai { "已听牌" } else { "未听牌" },
            sub.len(),
            mp,
            act,
            act - mp
        );
        let mut bins: HashMap<u8, (usize, usize)> = HashMap::new();
        for p in &sub {
            let b = (p.predicted / 5) * 5;
            let e = bins.entry(b).or_insert((0, 0));
            e.0 += 1;
            e.1 += p.won as usize;
        }
        let mut keys: Vec<u8> = bins.keys().copied().collect();
        keys.sort_unstable();
        let mut wsum = 0.0f64;
        let mut wcnt = 0usize;
        for k in keys {
            let (t, w) = bins[&k];
            if t < 30 {
                continue;
            }
            let actual = w as f64 * 100.0 / t as f64;
            let mid = k as f64 + 2.5;
            wsum += (actual - mid).abs() * t as f64;
            wcnt += t;
            println!(
                "    预测 {:>2}–{:<2}%｜n={:>6}｜实际 {:.1}%｜偏差 {:+.1}pt",
                k,
                k + 4,
                t,
                actual,
                actual - mid
            );
        }
        println!("    加权 MAE = {:.1}pt", wsum / wcnt.max(1) as f64);
    }
}

/// 按教练口径复算一次预测值（本家真实手牌 + 指定弃牌）。
fn predict_for_seat(
    st: &TableState,
    rules: &RuleConfig,
    seat: Seat,
    tile: Tile,
) -> Option<Pred> {
    let p = st.player(seat);
    let open = p.meld_count();
    let mut after = p.hand;
    if after.count(tile) == 0 {
        return None;
    }
    after.remove(tile);
    let visible = read::table_visible(st, seat);
    let hv = HandView::new(after, p.melds.clone());
    let s = shanten::shanten(&after, open);
    let uk = ukeire::ukeire(&hv, &visible);
    let (is_tenpai, pct) = if s <= 0 {
        let flags = WinFlags {
            self_draw: true,
            has_pass: p.has_pass,
            declared_ting: p.declared_ting,
            ..Default::default()
        };
        let total: u16 = tenpai::waits(&hv, &visible, flags, rules)
            .iter()
            .map(|w| w.remaining as u16)
            .sum();
        (
            true,
            coach::estimate_win_chance(s, uk.total, Some(total), st.discards_total, st.wall_remaining()).pct,
        )
    } else {
        (
            false,
            coach::estimate_win_chance(s, uk.total, None, st.discards_total, st.wall_remaining()).pct,
        )
    };
    Some(Pred {
        tenpai: is_tenpai,
        predicted: pct,
        won: false,
    })
}

/// 危险度校准：分箱看「预测危险度」与「实际放铳率」是否单调、现物是否真的更安全。
fn danger_calibration(games: u64) {
    println!("\n=== 4. 危险度模型 vs 实际放铳（本家每次出牌一条样本）===");
    let rules = default_ruleset();
    let bot = mk_bot("expert");
    let mut rows: Vec<Dgr> = Vec::new();
    let mut seed = 91_000_000u64;
    for _ in 0..games {
        let mut st = start_hand(rules.id.as_str(), seed, None, 0);
        seed += 1;
        let mut pending: Option<Dgr> = None;
        let mut guard = 0;
        while st.phase != Phase::Settled && guard < 1000 {
            guard += 1;
            let cur = st.acting_seat().expect("应有人行动");
            let a = bot.choose(&st, &rules, cur);
            // 我上一步打的牌，紧接着有人宣告和牌（申领窗口内）→ 直接放铳
            if let Some(mut d) = pending.take() {
                let claim = matches!(st.phase, Phase::Claim(_));
                if cur != Seat(0) && a == Action::Win && claim {
                    d.dealt_in = true;
                    // 本家视角下 read.opponents 顺序是 下家 / 对家 / 上家
                    d.dealt_to = Some(cur.index() - 1);
                }
                rows.push(d);
            }
            if cur == Seat(0) {
                if let Action::Discard { tile } = a {
                    let r = read::read_table_with(&st, Seat(0), 0);
                    let score = r.danger_of(tile).score;
                    let mut gen = [false; 3];
                    for (i, o) in r.opponents.iter().enumerate().take(3) {
                        gen[i] = o.discards.contains(&tile);
                    }
                    pending = Some(Dgr {
                        danger: score,
                        gen_count: gen.iter().filter(|g| **g).count() as u8,
                        gen,
                        dealt_in: false,
                        dealt_to: None,
                    });
                }
            }
            apply(&mut st, &rules, cur, a).expect("Bot 动作应合法");
        }
        if let Some(d) = pending.take() {
            rows.push(d);
        }
    }
    let n = rows.len() as f64;
    let base = rows.iter().filter(|d| d.dealt_in).count() as f64 * 100.0 / n;
    println!("  出牌样本 {} 手（{} 局）｜总体放铳率 {:.2}%／手", rows.len(), games, base);
    let mut bins: HashMap<u8, (usize, usize)> = HashMap::new();
    for d in &rows {
        let b = (d.danger / 10) * 10;
        let e = bins.entry(b).or_insert((0, 0));
        e.0 += 1;
        e.1 += d.dealt_in as usize;
    }
    let mut keys: Vec<u8> = bins.keys().copied().collect();
    keys.sort_unstable();
    println!("  危险度分箱（0＝对三家都安全，100＝有人报听）：");
    // 单调性只在「放铳事件数足够」的档位之间判定：n=150、事件 10 个的档，
    // 95% 置信区间宽到能盖住相邻档，拿它判违例等于噪声。
    const MIN_EVENTS: usize = 15;
    let mut last_rate = -1.0f64;
    let mut monotone = true;
    let mut top_rate = 0.0f64;
    let mut low_rate = 100.0f64;
    let mut thin: Vec<u8> = Vec::new();
    for k in keys {
        let (t, w) = bins[&k];
        if t < 40 {
            continue;
        }
        let rate = w as f64 * 100.0 / t as f64;
        let note = if w < MIN_EVENTS {
            thin.push(k);
            "（事件不足，不参与单调性）"
        } else {
            if rate + 0.02 < last_rate {
                monotone = false;
            }
            last_rate = rate;
            low_rate = low_rate.min(rate);
            top_rate = top_rate.max(rate);
            ""
        };
        println!(
            "    {:>3}–{:<3}｜n={:>6}｜事件 {:>3}｜实际放铳 {:.2}%／手｜{:.2}× 全局{}",
            k,
            k + 9,
            t,
            w,
            rate,
            rate / base.max(0.0001),
            note
        );
    }
    println!(
        "  单调性：{}（危险度越高实际放铳率应越高）｜最高档 / 最低档 = {:.1}×",
        if monotone { "成立 ✓" } else { "有违例 ✗" },
        top_rate / low_rate.max(0.0001)
    );
    if !thin.is_empty() {
        println!("  样本过薄被排除的档位：{:?}（各向单独加样本才能判读）", thin);
    }
    // 现物折扣的实测口径：只看「放铳给了谁」，比较该张牌对赢家是现物 / 不是现物的放铳率
    let mut to_gen = 0usize;
    let mut to_gen_n = 0usize;
    let mut to_fresh = 0usize;
    let mut to_fresh_n = 0usize;
    for d in &rows {
        if let Some(i) = d.dealt_to {
            if d.gen[i] {
                to_gen += 1;
            } else {
                to_fresh += 1;
            }
        }
        for i in 0..3 {
            if d.gen[i] {
                to_gen_n += 1;
            } else {
                to_fresh_n += 1;
            }
        }
    }
    for k in [0u8, 1, 2, 3] {
        let sub: Vec<&Dgr> = rows.iter().filter(|d| d.gen_count == k).collect();
        if sub.len() < 200 {
            continue;
        }
        let w = sub.iter().filter(|d| d.dealt_in).count();
        println!(
            "  对 {} 家是现物：n={:>6}，放铳 {:.2}%／手",
            k,
            sub.len(),
            w as f64 * 100.0 / sub.len() as f64
        );
    }
    if to_gen > 0 && to_fresh > 0 {
        let g = to_gen as f64 / to_gen_n.max(1) as f64;
        let f = to_fresh as f64 / to_fresh_n.max(1) as f64;
        println!(
            "  按赢家口径：放铳牌是赢家现物 {} 次 / 是赢家生张 {} 次；现物暴露占比 {:.1}% vs 生张 {:.1}% → 实测折扣 ≈ {:.2}",
            to_gen,
            to_fresh,
            g * 100.0,
            f * 100.0,
            g / f
        );
        println!(
            "  当前 read.rs 现物乘子 = {}（bot 的 gen_discount = {}）；天凤参照 表筋/无筋 = 0.38（有振听）→ 捉鸡无振听，现物只是统计更安全而非绝对安全",
            read::GENBUTSU_DISCOUNT,
            mahjong_core::bot::ExpertBot::default().gen_discount,
        );
        println!(
            "  读数须知：赢家口径的现物放铳只有 {} 例，折扣估计的置信区间很宽；\
             且 Bot 本身按现物乘子回避，实测值是被模型行为塑造过的（内生），只能当区间参照、不能当点估计回灌。",
            to_gen
        );
    }
    let _ = base;
}
