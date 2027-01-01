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

/// 复合形的策略角色：图鉴的「推荐标识」与拆牌次序都按它走。
///
/// 判据只用两个**精确枚举量**（`ShapeGuide.units` 与 `ShapeGuide.uke`），阈值来自实测分布：
/// - 3 张形状的进张档位只有 13 / 17 / 21 / 25 / 29 / 33 枚几档（`calibration uke`），
///   21 枚以上是「中张两面/双嵌」，17 枚以下是边张点位 → 潜力形门槛取 20；
/// - 4~5 张能拆出 2 块的形状档位是 8 / 10 / 12 / 15 / 16 / 20 / 24 / 28 枚，
///   16 枚起才有「同一张牌同时喂两块」的重叠弹性 → 主力形门槛取 16。
/// 排序含义（留牌次序）：定海形 > 主力形 > 潜力形 > 替补形；同角色内比 `uke.tiles`，再比点位中张。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeRole {
    /// 已经白送一副成品面子 + 额外一块，拆掉它直接向听倒退
    Anchor,
    /// 一次拆出两块且进张宽（≥16 枚），是手牌的主要弹性来源
    Core,
    /// 只占一块，但进张 ≥20 枚；块数没满时是最好的「开新块」料，满了就是可拆的余量
    Flex,
    /// 一块或窄进张（边张点位、双对子等），搭子过剩时优先从这里拆
    Reserve,
}

impl ShapeRole {
    pub fn name(self) -> &'static str {
        match self {
            ShapeRole::Anchor => "定海形",
            ShapeRole::Core => "主力形",
            ShapeRole::Flex => "潜力形",
            ShapeRole::Reserve => "替补形",
        }
    }

    /// 留牌优先级，1 最高
    pub fn priority(self) -> u8 {
        match self {
            ShapeRole::Anchor => 1,
            ShapeRole::Core => 2,
            ShapeRole::Flex => 3,
            ShapeRole::Reserve => 4,
        }
    }

    /// 一句话取舍提示（图鉴卡片直接用）
    pub fn hint(self) -> &'static str {
        match self {
            ShapeRole::Anchor => "已含成品面子，别拆",
            ShapeRole::Core => "两块兼宽进张，优先留",
            ShapeRole::Flex => "块数没满才留，满了先拆",
            ShapeRole::Reserve => "搭子过剩时先拆它",
        }
    }
}

/// 一个角色的实战讲解（图鉴「角色速查」与章节教学共用同一份，避免页面自己编说法）。
///
/// 里面出现的每个数字都有出处：局部枚数来自 `shape_uke` 的精确枚举，
/// 整手 Δ受入 / Δ向听 来自 `examples/calibration.rs` 的 `uke` 模式（40 万组同种子配对，
/// 对照组是同样张数的随机万门牌）。`anchors` 会被测试逐条校验角色归属，
/// 所以文案不会和引擎判定悄悄漂移。
#[derive(Clone, Debug)]
pub struct RoleGuide {
    pub role: ShapeRole,
    /// 引擎判据（怎么被归到这个角色的）
    pub measure: &'static str,
    /// 实战含义：这组牌现在值多少、什么时候兑现
    pub meaning: &'static str,
    /// 什么时候动它、从哪儿拆起
    pub when_to_break: &'static str,
    /// 学员最常犯的错
    pub pitfall: &'static str,
    /// 做题时脑子里的一句口令
    pub cue: &'static str,
    /// 代表牌型（万子点数），测试保证它们确实落在本角色
    pub anchors: Vec<Vec<u8>>,
}

/// 四个角色的实战讲解，按留牌优先级 1..4 排序。
pub fn role_guides() -> Vec<RoleGuide> {
    let g = |role: ShapeRole,
             measure: &'static str,
             meaning: &'static str,
             when_to_break: &'static str,
             pitfall: &'static str,
             cue: &'static str,
             anchors: &[&[u8]]| RoleGuide {
        role,
        measure,
        meaning,
        when_to_break,
        pitfall,
        cue,
        anchors: anchors.iter().map(|a| a.to_vec()).collect(),
    };
    vec![
        g(
            ShapeRole::Anchor,
            "块贡献 ≥3：已含一副成品面子，还多带一块",
            "实战含义：「面子」这一格已经被它填掉了。整手实测比同样几张随机牌少 0.66~0.77 步向听，\
             是图鉴里唯一能直接缩短距离的形状。它值钱在「已经少一步」，不在「还能摸多少」。",
            "成品面子别动，要挪只能挪挂在旁边那张（12345 的 1 或 5、11234 多余的对子）；\
             而且只在另一处能立刻开出新块、块数又没满到 4 的时候才值得动。",
            "看到它进张只有 10~23 枚就当弱形拆掉。它整手受入确实低于随机散牌（30.3 / 36.1 枚 vs 42.4 枚），\
             那是因为「面子+搭子」4 块预算已经用满，多出来的进张换不来向听——不是这块牌差。",
            "先占住，别拆",
            &[&[1, 2, 3, 4, 5], &[3, 4, 5, 6, 7], &[1, 1, 2, 3, 4], &[1, 2, 3, 4, 4]],
        ),
        g(
            ShapeRole::Core,
            "一次拆出 2 块，且有效进张 ≥16 枚",
            "实战含义：手牌的主要弹性来源。它常让一张牌同时喂两块（3456 = 34 + 56，摸 2 或 7 两块同时变好），\
             所以切任何一端都不亏。四连形是图鉴里唯一既涨整手受入（+4.24 枚）又降向听（−0.52 步）的家族。",
            "整组不拆，只切两端：1234 切 1 留 234 直接成面子，切 4 留 123 也一样；\
             摸进 5 就变成 345 面子 + 45 两面，等于白赚一块。",
            "拆中间张（1234 拆 2 或 3）会同时打断两块，向听立刻倒退。\
             另外主力形内部分两档：三四五六 28 枚、且 28 枚全都能一步成面子；\
             一二三四 只有 20 枚、0 枚能一步成面子——同角色不等于同强度，靠中张的才是真的好。",
            "保整体，切两端",
            &[&[3, 4, 5, 6], &[1, 2, 3, 4], &[2, 3, 4, 4], &[3, 4, 5, 5], &[3, 4, 4, 5]],
        ),
        g(
            ShapeRole::Flex,
            "只占 1 块，但有效进张 ≥20 枚",
            "实战含义：现在只算一块，可摸一张就能开出第二块（357 摸 4 / 6 直接成顺子，摸 2 变两面 + 嵌张）。\
             图鉴里进张最宽的三张形状全在这一档：357 有 33 枚，356 / 346 / 246 各 29 枚。",
            "块数没满（面子 + 搭子 <4）时优先留它补块；一旦块数已满，它就是先拆的对象——\
             整手实测这一档的向听根本不降（+0.017 步，与三张随机牌持平）。\
             拆的时候切靠边的那张，把中张留下继续开新块。",
            "把「进张多」当成「更快」。潜力形只占一块，块数满不满决定它是宝是草：\
             没满时它是最好的开块料，满了它就是账面好看。别拿它的 33 枚去跟别人的成品面子比。",
            "没满才留，满了先拆",
            &[&[3, 5, 7], &[3, 5, 6], &[2, 4, 5], &[1, 3, 4], &[1, 3, 5]],
        ),
        g(
            ShapeRole::Reserve,
            "只占 1 块且进张 <20 枚，或 2 块但进张 <16 枚",
            "实战含义：账面有搭子，实际等张窄。边张点位 112 只有 13 枚、223 也只有 17 枚；\
             双对子看着有两对，整手受入反而比随机散牌低 16.66 枚，向听只换来 0.325 步。",
            "搭子过剩（>4 块）时从这里拆起：先拆边张点位（112 / 122 / 889 / 899），\
             再拆双对子里不做将的那一对，最后才动嵌张。做七对 / 大对子路线时整体例外。",
            "先拆潜力形再拆替补形。替补形进张窄一半、块贡献也不更高，拆牌顺序应该反过来；\
             另一个坑是把双对子当「两个对子很值钱」一直留着，它不换向听，只占预算。",
            "过剩时先拆它",
            &[&[1, 1, 2], &[2, 2, 3], &[2, 2, 3, 3], &[1, 1, 2, 2], &[1, 1, 1, 2]],
        ),
    ]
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
    /// 随机起手 13 张里出现**这一个形状**的概率（%）；表里没有的结构为 `None`（不猜数）。
    /// 图鉴按它从多到少排序，见 `SHAPE_OCCURRENCE`。
    pub occurrence_pct: Option<f64>,
    /// 这组牌自己的有效进张（枚举精确值），用来标出谁进张多、谁只是账面好看。
    pub uke: ShapeUke,
    /// 这组牌自己贡献的向听单位（面子算 2、搭子/对子算 1），即「现在值几块」。
    pub units: u8,
    /// 策略角色（推荐标识）与留牌优先级 1..4。
    pub role: ShapeRole,
    /// 图鉴折叠：与本条「同家族且进张数值完全相同」的点位数（含本条），最少 1。
    /// 折叠判据只用进张三元组 + units，不用概率——概率按结构本来就相同（见 §3.5）。
    pub variant_count: u8,
    /// 被折叠掉的同档点位（万子展示，如「四五六七」），空串表示没有同档点位。
    pub also: String,
}

/// 随机起手里单个形状的出现概率（%），按「重复结构」存表。
///
/// 来源：`examples/calibration.rs` 的 `shape` 段——200 万手随机起手实测
/// （`cargo run --release -p mahjong-core --example calibration -- 2000000 shape`）。
/// 出现概率只取决于「要几种点数、各要几张」，与具体点位无关（`134` 与 `679` 同概率、
/// `223` 与 `556` 同概率），实测同结构各点位极差 ≤0.1pt，所以一张结构表就够，
/// 不需要给每个点位单独写数。键是 `shape_profile` 的降序结果。
const SHAPE_OCCURRENCE: &[(&[u8], f64)] = &[
    (&[1, 1, 1], 16.76),         // 三种点数各一张：134 / 124 / 135 …
    (&[2, 1], 7.53),             // 一对 + 一张：112 / 223 …
    (&[1, 1, 1, 1], 5.95),       // 四种点数各一张：1234 四连形
    (&[2, 1, 1], 2.60),          // 一对 + 两张：3445 中膨形、2234 对子+搭子
    (&[1, 1, 1, 1, 1], 1.93),    // 五连形：12345
    (&[2, 2], 1.13),             // 双对子：2233 / 2244
    (&[2, 1, 1, 1], 0.83),       // 面子+对子/搭子：11234 / 12344
    (&[3, 1], 0.52),             // 刻子挂邻张：1112 / 2223
];

/// 形状的点表 → 重复结构（降序）：`134` → `[1,1,1]`、`223` → `[2,1]`、`2223` → `[3,1]`。
pub fn shape_profile(ranks: &[u8]) -> Vec<u8> {
    let mut need = [0u8; 10];
    for &r in ranks {
        need[r as usize] += 1;
    }
    let mut p: Vec<u8> = need[1..].iter().copied().filter(|&n| n > 0).collect();
    p.sort_unstable();
    p.reverse();
    p
}

/// 该形状在随机起手里的出现概率（%）；结构不在实测表里时返回 `None`。
pub fn occurrence_pct(ranks: &[u8]) -> Option<f64> {
    let p = shape_profile(ranks);
    SHAPE_OCCURRENCE
        .iter()
        .find(|(key, _)| *key == p.as_slice())
        .map(|(_, v)| *v)
}

fn rank_label(suit: u8, rank: u8) -> String {
    Tile::from_suited(suit, rank).label()
}

/// 一个复合形自己的「受入」——摸进哪些牌真的让这组牌变强。
///
/// 口径与教学文案用的是同一把尺（`shanten::plan_blocks` 的保留块质量分：
/// 面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1）。判据是**枚举出来的精确值**，
/// 不是抽样估计：把 1..9 每一张都试一遍，只有让「块数或块质量真的变好」的牌才算数，
/// 所以它比说明里的「理论剩」更严——账面等 4 张，摸进来只是多个死搭子的，这里不计。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeUke {
    /// 有效进张的牌种数
    pub kinds: u8,
    /// 有效进张的账面枚数（已扣除手里已有的牌）
    pub tiles: u8,
    /// 其中「摸进就直接多出一副成品面子」的枚数——最快能兑现的一部分
    pub meld_tiles: u8,
}

/// 枚举该形状的有效进张。`ranks` 是同一花色的点数（可重复）。
pub fn shape_uke(suit: u8, ranks: &[u8]) -> ShapeUke {
    let tiles: Vec<Tile> = ranks.iter().map(|&r| Tile::from_suited(suit, r)).collect();
    let base_counts = TileCounts::of(&tiles);
    let base = shanten::plan_blocks(&base_counts, 0);
    let is_meld = |b: &shanten::Block| b.kind == "顺子" || b.kind == "刻子";
    let base_melds = base.blocks.iter().filter(|b| b.kept && is_meld(b)).count();

    let mut kinds = 0u8;
    let mut sum = 0u8;
    let mut meld_sum = 0u8;
    for r in 1..=9u8 {
        let t = Tile::from_suited(suit, r);
        let spare = 4u8.saturating_sub(base_counts.count(t));
        if spare == 0 {
            continue;
        }
        let mut c = base_counts.clone();
        c.add(t);
        let plan = shanten::plan_blocks(&c, 0);
        // 变强 = 块数变多（向听贡献上升）或同块数下保留块质量变高
        if plan.units <= base.units && plan.quality <= base.quality {
            continue;
        }
        kinds += 1;
        sum += spare;
        if plan.blocks.iter().filter(|b| b.kept && is_meld(b)).count() > base_melds {
            meld_sum += spare;
        }
    }
    ShapeUke {
        kinds,
        tiles: sum,
        meld_tiles: meld_sum,
    }
}

/// 这组牌自己贡献的向听单位：面子算 2、搭子/对子算 1（`plan_blocks` 的保留块口径）。
pub fn shape_units(suit: u8, ranks: &[u8]) -> u8 {
    let tiles: Vec<Tile> = ranks.iter().map(|&r| Tile::from_suited(suit, r)).collect();
    shanten::plan_blocks(&TileCounts::of(&tiles), 0).units
}

/// 该形状的策略角色：先看「现在值几块」，再看「还能长出多少」。
/// 阈值来源见 `ShapeRole` 的文档注释（全部可在 `calibration uke` 里复现）。
pub fn shape_role(units: u8, uke: &ShapeUke) -> ShapeRole {
    if units >= 3 {
        return ShapeRole::Anchor;
    }
    if units >= 2 {
        return if uke.tiles >= 16 {
            ShapeRole::Core
        } else {
            ShapeRole::Reserve
        };
    }
    if uke.tiles >= 20 {
        ShapeRole::Flex
    } else {
        ShapeRole::Reserve
    }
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
    let uke = shape_uke(suit, &sorted);
    let units = shape_units(suit, &sorted);
    Some(ShapeGuide {
        family: families,
        name: families.name().to_string(),
        ranks: sorted.clone(),
        suit,
        note,
        occurrence_pct: occurrence_pct(&sorted),
        uke,
        units,
        role: shape_role(units, &uke),
        variant_count: 1,
        also: String::new(),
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

/// 生成全部复合形（以万子展示），覆盖所有常见复合形家族，**每个点位一条、不折叠**。
/// 图鉴本体用 `catalog()`；这份留给她人做覆盖性自检。
pub fn catalog_all() -> Vec<ShapeGuide> {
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

/// 两条说明是否「同一档」：家族相同，且块贡献与有效进张三个数全部相同。
/// 这样的点位对学员是重复内容——拆法、等张、进张枚数一模一样，只是整体平移或镜像。
/// 注意折叠键里**不含出现概率**：同结构本来就同概率（§3.5 实测极差 ≤0.1pt），
/// 概率不区分点位，但进张必须区分点位，所以按进张折叠刚好。
fn same_class(a: &ShapeGuide, b: &ShapeGuide) -> bool {
    a.family == b.family && a.units == b.units && a.uke == b.uke
}

fn centrality_sum(ranks: &[u8]) -> i32 {
    ranks.iter().map(|&r| centrality(r)).sum()
}

/// 复合形图鉴：`catalog_all()` 折叠同档点位后的结果。
/// 顺序：出现概率降序（§3.5 实测）→ 留牌优先级升序（`ShapeRole`）→ 进张枚数降序。
pub fn catalog() -> Vec<ShapeGuide> {
    let mut groups: Vec<Vec<ShapeGuide>> = Vec::new();
    for g in catalog_all() {
        match groups.iter_mut().find(|grp| same_class(&grp[0], &g)) {
            Some(grp) => grp.push(g),
            None => groups.push(vec![g]),
        }
    }
    let mut out: Vec<ShapeGuide> = groups
        .into_iter()
        .map(|mut grp| {
            // 代表项取最靠中张的点位（同分则保持生成顺序），其余写进 also
            grp.sort_by(|a, b| centrality_sum(&b.ranks).cmp(&centrality_sum(&a.ranks)));
            let mut rep = grp.remove(0);
            rep.variant_count = (grp.len() + 1) as u8;
            rep.also = grp
                .iter()
                .map(|g| {
                    g.ranks
                        .iter()
                        .map(|r| r.to_string())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("、");
            rep
        })
        .collect();
    out.sort_by(|a, b| {
        b.occurrence_pct
            .partial_cmp(&a.occurrence_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.role.priority().cmp(&b.role.priority()))
            .then_with(|| b.uke.tiles.cmp(&a.uke.tiles))
    });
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
        // 覆盖性看未折叠的那份（折叠是展示层的去重，不能拿它证明覆盖面）
        let cat = catalog_all();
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
    fn shape_profile_only_cares_about_repeat_structure() {
        assert_eq!(shape_profile(&[1, 3, 4]), vec![1, 1, 1]);
        assert_eq!(shape_profile(&[6, 9, 8]), vec![1, 1, 1]);
        assert_eq!(shape_profile(&[2, 2, 3]), vec![2, 1]);
        assert_eq!(shape_profile(&[1, 1, 1, 2]), vec![3, 1]);
        assert_eq!(shape_profile(&[1, 2, 3, 4, 5]), vec![1, 1, 1, 1, 1]);
    }

    #[test]
    fn occurrence_pct_is_position_independent_and_refuses_unknown_structures() {
        // 同结构不同点位共用一个实测数
        assert_eq!(occurrence_pct(&[1, 3, 4]), Some(16.76));
        assert_eq!(occurrence_pct(&[6, 8, 9]), Some(16.76));
        assert_eq!(occurrence_pct(&[2, 2, 3]), Some(7.53));
        // 表里没有的结构不猜数
        assert_eq!(occurrence_pct(&[1, 1, 1, 1, 1, 1]), None);
        assert_eq!(occurrence_pct(&[4, 4]), None);
    }

    #[test]
    fn catalog_is_sorted_by_measured_occurrence_desc() {
        let cat = catalog();
        assert!(!cat.is_empty());
        let mut prev = f64::MAX;
        for g in &cat {
            let p = g
                .occurrence_pct
                .unwrap_or_else(|| panic!("图鉴条目 {:?} 没有实测出现概率", g.ranks));
            assert!(
                p <= prev + f64::EPSILON,
                "图鉴没有按出现概率降序：{:?} ({}) 排在了 {} 后面",
                g.ranks,
                p,
                prev
            );
            prev = p;
        }
        // 最常见（16.76%）的三张散形在头，最少见（0.52%）的刻子挂邻张在尾
        assert_eq!(shape_profile(&cat[0].ranks), vec![1, 1, 1]);
        assert_eq!(cat[cat.len() - 1].family, ShapeFamily::TripletPlus);
        let four_run = cat
            .iter()
            .position(|g| g.family == ShapeFamily::FourRun)
            .unwrap();
        let triplet_plus = cat
            .iter()
            .position(|g| g.family == ShapeFamily::TripletPlus)
            .unwrap();
        assert!(
            four_run < triplet_plus,
            "四连形（5.95%）应排在刻子挂邻张（0.52%）之前"
        );
        // 同概率档内：留牌优先级升序、再按进张枚数降序
        for w in cat.windows(2) {
            if w[0].occurrence_pct == w[1].occurrence_pct {
                assert!(
                    w[0].role.priority() <= w[1].role.priority(),
                    "{:?}({}) 排在 {:?}({}) 前面，同概率档内优先级不升序",
                    w[0].ranks,
                    w[0].role.name(),
                    w[1].ranks,
                    w[1].role.name()
                );
                if w[0].role.priority() == w[1].role.priority() {
                    assert!(w[0].uke.tiles >= w[1].uke.tiles, "{:?} {:?}", w[0].ranks, w[1].ranks);
                }
            }
        }
        // 头一条必须是 16.76% 档里进张最宽的 357（33 枚），不是随机生成顺序的第一个点位
        assert_eq!(cat[0].ranks, vec![3, 5, 7]);
        assert_eq!(cat[0].family, ShapeFamily::DoubleGap);
    }

    #[test]
    fn shape_uke_counts_only_draws_that_really_upgrade_the_group() {
        // 数值来源：`calibration uke` 模式（1..9 逐张枚举的精确值，不是抽样）
        // 中张四连 3456：8 种 28 枚，而且每一枚都能一步多出一副成品面子
        let mid = shape_uke(0, &[3, 4, 5, 6]);
        assert_eq!((mid.kinds, mid.tiles, mid.meld_tiles), (8, 28, 28), "{mid:?}");
        // 边张四连 1234 只差一档：20 枚，且一步成面子 0 枚（已经含一副面子，再要一副得两张）
        let edge = shape_uke(0, &[1, 2, 3, 4]);
        assert_eq!((edge.kinds, edge.tiles, edge.meld_tiles), (6, 20, 0), "{edge:?}");
        assert!(edge.tiles < mid.tiles);
        // 镜像点位必须同数（一二三四 与 六七八九）
        assert_eq!(shape_uke(0, &[6, 7, 8, 9]), edge);
        // 3 张里双嵌形最宽（357 两头嵌 + 各自还能开第二块），跳张两面次之，边张点位最瘦
        assert_eq!(shape_uke(0, &[3, 5, 7]).tiles, 33);
        assert_eq!(shape_uke(0, &[2, 4, 5]).tiles, 25);
        assert_eq!(shape_uke(0, &[1, 3, 4]).tiles, 21);
        assert!(shape_uke(0, &[3, 5, 7]).tiles > shape_uke(0, &[1, 3, 4]).tiles);
    }

    #[test]
    fn catalog_marks_the_strongest_shape_per_family() {
        let cat = catalog();
        // 图鉴每条都该有非零受入，否则说明 shape_uke 对某个点位失灵了
        for g in &cat {
            assert!(g.uke.tiles > 0, "{:?} 的有效进张为 0", g.ranks);
            assert!(g.uke.meld_tiles <= g.uke.tiles, "{:?}", g.ranks);
        }
        // 家族内部按点位强弱分开：四连形折叠后剩 3 档，3456 最强、1234 最弱（文案就靠这个对比）
        let four: Vec<(u8, u8)> = cat
            .iter()
            .filter(|g| g.family == ShapeFamily::FourRun)
            .map(|g| (g.uke.tiles, g.variant_count))
            .collect();
        assert_eq!(four, vec![(28, 2), (24, 2), (20, 2)], "四连形应折叠成 3 档 × 每档 2 个点位");
        // 同张数之间才有可比性：3 张家族的整体受入不该被 5 张家族「天然更大」掩盖。
        // 均值用未折叠的那份，折叠会丢掉点位权重。
        let all = catalog_all();
        let avg = |fam: ShapeFamily| {
            let v: Vec<u8> = all
                .iter()
                .filter(|g| g.family == fam)
                .map(|g| g.uke.tiles)
                .collect();
            v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64
        };
        assert!(avg(ShapeFamily::DoubleGap) > avg(ShapeFamily::PairAdjacent));
        assert!(avg(ShapeFamily::FourRun) > avg(ShapeFamily::DoublePair));
    }

    #[test]
    fn catalog_folds_equivalent_positions_but_keeps_different_ones() {
        let guide = |ranks: &[u8]| analyze_shape(0, ranks, &counts_of(ranks)).expect("应有说明");
        // 2344 / 3455 / 4456 … 家族相同、块贡献相同、进张三元组也相同 → 同一档，该折叠
        assert!(same_class(&guide(&[2, 3, 4, 4]), &guide(&[3, 4, 5, 5])));
        assert!(same_class(&guide(&[3, 4, 5, 5]), &guide(&[4, 4, 5, 6])));
        // 112 与 223 结构同为「对子+邻张」（概率也相同），但进张不同 → 必须分列
        assert!(!same_class(&guide(&[1, 1, 2]), &guide(&[2, 2, 3])));
        // 同结构不代表同进张：概率按结构给，进张按点位给
        assert_eq!(occurrence_pct(&[1, 1, 2]), occurrence_pct(&[2, 2, 3]));
        assert_ne!(shape_uke(0, &[1, 1, 2]), shape_uke(0, &[2, 2, 3]));

        let all = catalog_all();
        let cat = catalog();
        // 图鉴条目数 == 不同档位数，且 variant_count 求和 == 未折叠点位数（不丢内容）
        let mut classes: Vec<&ShapeGuide> = Vec::new();
        for g in &all {
            if !classes.iter().any(|c| same_class(c, g)) {
                classes.push(g);
            }
        }
        assert_eq!(cat.len(), classes.len(), "折叠条数应与独立档位数一致");
        let sum: u32 = cat.iter().map(|g| g.variant_count as u32).sum();
        assert_eq!(sum, all.len() as u32, "同档点位数求和应等于未折叠条数");
        assert!(
            cat.len() * 2 < all.len(),
            "折叠应明显缩短图鉴：{} → {}",
            all.len(),
            cat.len()
        );
        // 代表项必须是本档成员，且 also 只列同档其余点位
        for rep in &cat {
            let digits = |r: &[u8]| -> String { r.iter().map(|x| x.to_string()).collect() };
            assert!(
                all.iter().any(|g| g.ranks == rep.ranks && same_class(g, rep)),
                "代表项 {:?} 不属于本档",
                rep.ranks
            );
            let listed: Vec<&str> = rep.also.split('、').filter(|s| !s.is_empty()).collect();
            assert_eq!(
                listed.len() + 1,
                rep.variant_count as usize,
                "{:?} 的 also 数量与 variant_count 不符",
                rep.ranks
            );
            for name in &listed {
                assert!(
                    all.iter().any(|g| digits(&g.ranks) == *name && same_class(g, rep)),
                    "{:?} 的 also 里 {name} 不是同档点位",
                    rep.ranks
                );
            }
        }
    }

    #[test]
    fn shape_roles_split_by_block_value_then_uke() {
        // 定海形：已含成品面子还带一块（五连形、刻子挂邻张、面子+挂张）
        assert_eq!(shape_role(3, &shape_uke(0, &[1, 2, 3, 4, 5])), ShapeRole::Anchor);
        assert_eq!(shape_role(3, &shape_uke(0, &[1, 1, 1, 2])), ShapeRole::Anchor);
        // 主力形：两块 + 进张 ≥16 枚（中张四连最强的一档）
        let four_mid = shape_uke(0, &[3, 4, 5, 6]);
        assert_eq!(shape_role(shape_units(0, &[3, 4, 5, 6]), &four_mid), ShapeRole::Core);
        // 潜力形：只占一块但进张 ≥20 枚（3 张的双嵌/两面复合）
        let gap = shape_uke(0, &[3, 5, 7]);
        assert_eq!(shape_role(shape_units(0, &[3, 5, 7]), &gap), ShapeRole::Flex);
        // 替补形：双对子（进张 12 枚）与边张点位 112（13 枚）
        let dp = shape_uke(0, &[2, 2, 3, 3]);
        assert_eq!(shape_role(shape_units(0, &[2, 2, 3, 3]), &dp), ShapeRole::Reserve);
        let edge = shape_uke(0, &[1, 1, 2]);
        assert_eq!(shape_role(shape_units(0, &[1, 1, 2]), &edge), ShapeRole::Reserve);
        // 优先级次序与留牌次序一致
        assert!(ShapeRole::Anchor.priority() < ShapeRole::Core.priority());
        assert!(ShapeRole::Core.priority() < ShapeRole::Flex.priority());
        assert!(ShapeRole::Flex.priority() < ShapeRole::Reserve.priority());
        // 图鉴里每个角色都该有代表项，否则说明分档退化
        let cat = catalog();
        for role in [
            ShapeRole::Anchor,
            ShapeRole::Core,
            ShapeRole::Flex,
            ShapeRole::Reserve,
        ] {
            assert!(
                cat.iter().any(|g| g.role == role),
                "图鉴里没有任何 {:?} 条目",
                role.name()
            );
        }
    }

    #[test]
    fn role_guides_match_the_engine_role_and_cover_all_roles() {
        let guides = role_guides();
        assert_eq!(guides.len(), 4);
        // 顺序就是留牌优先级 1..4
        for (i, g) in guides.iter().enumerate() {
            assert_eq!(g.role.priority() as usize, i + 1);
            assert!(g.cue.len() >= 4, "{:?} 口令太短", g.role);
            assert!(g.meaning.contains("实战含义"), "{:?} 缺实战含义", g.role);
            assert!(!g.measure.is_empty() && !g.when_to_break.is_empty() && !g.pitfall.is_empty());
            assert!(!g.anchors.is_empty(), "{:?} 没有代表牌型", g.role);
        }
        // 代表牌型必须真的落在它标注的角色里——文案不许和分档漂移
        for g in &guides {
            for ranks in &g.anchors {
                let a = analyze_shape(0, ranks, &counts_of(ranks)).expect("代表牌型应有说明");
                assert_eq!(
                    a.role, g.role,
                    "代表牌型 {:?} 被归到了 {:?}，但写在 {:?} 的讲解里",
                    ranks, a.role, g.role
                );
            }
        }
        // 每个角色都要在图鉴里有代表项（讲解不能讲一个图鉴里不存在的角色）
        let cat = catalog();
        for g in &guides {
            assert!(
                cat.iter().any(|s| s.role == g.role),
                "图鉴里没有任何 {:?} 条目，{:?} 的讲解等于空讲",
                g.role.name(),
                g.role.name()
            );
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
