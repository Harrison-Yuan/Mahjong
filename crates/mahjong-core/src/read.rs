//! 牌桌读牌：仅根据公开信息推断对手牌型与每张牌的放铳危险度。
//!
//! 公开信息包含：对手牌河、副露、是否报听、当前牌墙剩余（巡目）。
//! 两层模型：
//! - 启发式：牌河缺色、副露、熟张、巡目 → 听牌可能性与危险度分档；
//! - 约束采样（蒙特卡洛）：在所有与本家可见牌、对手牌河一致的听牌手牌中采样，
//!   估计「对手已听牌时打某张牌被和的条件概率」，再乘以启发式听牌概率得到放铳概率。
//! 所有结论都附带依据，不读取对手暗手。

use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::advisor::{danger_level, RiskContext};
use crate::hand::MeldKind;
use crate::shanten;
use crate::state::{Seat, TableState};
use crate::tile::{suit_name, Tile, TileCounts, KIND_COUNT, SUITED_KINDS, TILE_COPIES};

/// 听牌可能性的副露组数基线（下标 = 副露组数 0..=4）。
/// 来源：`examples/calibration.rs` 的 `ting` 段（专家四家自对弈真值表）。
/// 0 组门清并非「零风险」——实测门清 + 牌河 12～17 张时已有约 73% 听牌。
pub const TING_BASE: [i32; 5] = [0, 4, 27, 73, 88];
/// 每张牌河带来的听牌分增量（千分比，即 54 = 每张 +5.4 分），按副露组数分档。
pub const TING_STEP: [i32; 5] = [54, 51, 41, 13, 0];
/// 末盘额外加分：牌越少，剩下的巡目越可能直接被和。
pub const TING_LATE_BONUS: i32 = 4;
/// 启发式听牌分上限（报听才是 100，启发式永远不给满）。
pub const TING_CAP: i32 = 94;
/// 现物乘子：某家牌河打过的牌对他危险度打几折。
/// 捉鸡无振听，对手自己丢过的牌照样能和——实测「现物 / 生张」放铳率比在 0.28～0.55 之间
/// （`calibration.rs` 的 `danger` 段；赢家口径只有几十例，不确定度大），
/// 取 0.45 作为「明显更安全但不是绝对安全」的折中，旧值 0.22 高估了现物的保护力。
pub const GENBUTSU_DISCOUNT: f32 = 0.45;

/// 对手可能做的牌型路线（由牌河与副露推断）。
#[derive(Clone, Debug)]
pub struct RouteRead {
    pub route_id: &'static str,
    pub label: String,
    /// 0..=100
    pub confidence: u8,
    pub evidence: String,
    /// 清一色猜测花色（0=万 1=筒 2=条）
    pub suit: Option<u8>,
}

/// 单个对手的读牌结果。
#[derive(Clone, Debug)]
pub struct OpponentRead {
    pub seat: Seat,
    /// 相对本家的称呼：下家 / 对家 / 上家
    pub name: String,
    /// 听牌可能性 0..=100
    pub tenpai_score: u8,
    pub tenpai_label: &'static str,
    pub routes: Vec<RouteRead>,
    /// 各花色需求强度 0..=100（越高说明越可能在收集该花色）
    pub suit_tension: [u8; 3],
    pub notes: Vec<String>,
    /// 该对手是否已有通行证（豆）：可无门槛点胡，需重点防守
    pub has_pass: bool,
    /// 该对手是否已报听
    pub declared_ting: bool,
    /// 该对手副露组数
    pub meld_count: u8,
    /// 座位压力：点炮给下家代价最高（见 [`crate::phase::seat_pressure`]）
    pub pressure: f32,
    /// 牌局阶段：开局 / 中盘 / 末盘
    pub stage_label: &'static str,
    /// 该对手牌河中的牌（熟张）
    pub discards: Vec<Tile>,
    /// 约束采样：在「该对手已听牌」的前提下，打各牌种被其和牌的条件概率 0..=100（按牌种索引）
    pub conditional_pct: Vec<u8>,
    /// 约束采样：综合放铳概率（听牌概率 × 条件概率）0..=100（按牌种索引）
    pub deal_in_pct: Vec<u8>,
    /// 实际用于统计的合法听牌手牌样本数
    pub samples_used: u16,
}

/// 最值得记忆的一条牌桌信息（低负担：只记真正影响胜率的内容）。
#[derive(Clone, Debug)]
pub struct MemoryItem {
    /// "genbutsu" 现物安全 | "avoid_suit" 缺色雷区 | "meld_watch" 副露监听 | "pass" 有豆可点胡
    pub kind: &'static str,
    pub title: String,
    pub detail: String,
    /// 具体要记的牌（可空）
    pub tiles: Vec<Tile>,
    /// 涉及的座位
    pub seats: Vec<u8>,
    /// 对胜率的重要性 0..=100
    pub weight: u8,
}

/// 记忆清单：本局只需要盯住的少量关键信息。
#[derive(Clone, Debug)]
pub struct MemoryFocus {
    pub items: Vec<MemoryItem>,
    pub summary: String,
}

/// 单张牌对当前牌桌的危险度。
#[derive(Clone, Debug)]
pub struct TileDanger {
    pub score: u8,
    pub label: &'static str,
    pub reasons: Vec<String>,
    /// 约束采样估计：打这张牌被任意一家和牌的概率 0..=100
    pub deal_in_pct: u8,
}

/// 分析结果：本家视角的对手读牌 + 每张牌危险度。
#[derive(Clone, Debug)]
pub struct TableRead {
    pub viewer: Seat,
    /// 巡目进度 0..=100（越大越接近终盘）
    pub stage: u8,
    /// 牌局阶段标签：开局 / 中盘 / 末盘
    pub stage_label: &'static str,
    /// 该阶段该把注意力放在哪（教学一句话）
    pub stage_focus: String,
    pub opponents: Vec<OpponentRead>,
    /// 按牌种索引（0..KIND_COUNT）
    pub danger: Vec<TileDanger>,
}

impl TableRead {
    pub fn danger_of(&self, tile: Tile) -> &TileDanger {
        &self.danger[tile.0 as usize]
    }

    /// 转换为弃牌评估使用的风险上下文。
    pub fn risk_context(&self) -> RiskContext {
        let mut ctx = RiskContext::default();
        for (i, d) in self.danger.iter().enumerate() {
            ctx.danger[i] = d.score;
            ctx.notes[i] = d.reasons.clone();
        }
        ctx
    }
}

/// 每家对手的约束采样手数：越大越稳，代价线性增长。
pub const DEAL_IN_SAMPLES: usize = 48;

/// 全桌可见牌（本家视角）：己方暗手 + 四家牌河 + 四家副露（扣除被碰/杠认领的弃牌重复）。
pub fn table_visible(state: &TableState, viewer: Seat) -> TileCounts {
    let mut visible = TileCounts::default();
    let own = state.player(viewer);
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        for _ in 0..own.hand.count(t) {
            visible.add(t);
        }
    }
    for i in 0..4u8 {
        let p = state.player(Seat(i));
        for d in &p.discards {
            visible.add(d.tile);
        }
        for m in &p.melds {
            for t in m.tiles() {
                visible.add(t);
            }
            // 碰 / 明杠 / 补杠：被认领的弃牌仍留在牌河记录中，扣掉一次重复
            if m.kind != MeldKind::GangAn && visible.count(m.tile) > 0 {
                visible.remove(m.tile);
            }
        }
    }
    visible
}

/// 根据牌桌公开信息读牌（`viewer` 为本家视角，默认采样手数）。
pub fn read_table(state: &TableState, viewer: Seat) -> TableRead {
    read_table_with(state, viewer, DEAL_IN_SAMPLES)
}

/// 同上，但可指定每家的约束采样手数；传 `0` 得到「只算启发式、不做采样」的轻量版本，
/// 供出题搜索等高频路径先做粗筛，命中后再跑完整版本。
pub fn read_table_with(state: &TableState, viewer: Seat, samples: usize) -> TableRead {
    let clock = crate::phase::Clock::of(state);
    let stage = clock.progress as f32 / 100.0;
    let visible = table_visible(state, viewer);
    let mut opponents = Vec::new();
    for i in 0..4u8 {
        let seat = Seat(i);
        if seat == viewer {
            continue;
        }
        let mut opp = read_opponent(state, viewer, seat, stage);
        // 约束采样放铳率：同 (seed, 座位, 牌河进度) 结果确定，便于测试与复盘复现
        let mut rng = ChaCha8Rng::seed_from_u64(deal_in_seed(state, viewer, seat));
        let (conditional_pct, deal_in_pct, samples_used) = sample_opponent_deal_in(
            state,
            &visible,
            seat,
            opp.tenpai_score,
            &mut rng,
            samples,
        );
        opp.conditional_pct = conditional_pct;
        opp.deal_in_pct = deal_in_pct;
        opp.samples_used = samples_used;
        opponents.push(opp);
    }

    let mut danger = Vec::with_capacity(KIND_COUNT);
    for kind in 0..KIND_COUNT as u8 {
        let tile = Tile(kind);
        let mut best = 0f32;
        let mut reasons: Vec<(f32, String)> = Vec::new();
        for opp in &opponents {
            let (score, mut why) = danger_vs_opponent(opp, tile, stage);
            if score > best {
                best = score;
            }
            for w in why.drain(..) {
                reasons.push((score, w));
            }
        }
        reasons.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        let mut dedup = Vec::new();
        for (_, r) in reasons {
            if !dedup.contains(&r) {
                dedup.push(r);
            }
            if dedup.len() >= 4 {
                break;
            }
        }
        let score = best.round().clamp(0.0, 100.0) as u8;
        // 约束采样放铳率：任一家和牌概率并集 1 − Π(1 − p_i)
        let mut survive = 1.0f64;
        for opp in &opponents {
            let p = opp.deal_in_pct[kind as usize] as f64 / 100.0;
            survive *= 1.0 - p;
        }
        let deal_in_pct = ((1.0 - survive) * 100.0).round().clamp(0.0, 100.0) as u8;
        let mut final_reasons = Vec::new();
        if deal_in_pct >= 10 {
            final_reasons.push(format!(
                "约束采样：打这张牌约 {}% 被和（按三家听牌概率折算）",
                deal_in_pct
            ));
        }
        for r in dedup {
            if final_reasons.len() >= 4 {
                break;
            }
            if !final_reasons.contains(&r) {
                final_reasons.push(r);
            }
        }
        danger.push(TileDanger {
            score,
            label: danger_level(score),
            reasons: final_reasons,
            deal_in_pct,
        });
    }

    TableRead {
        viewer,
        stage: clock.progress,
        stage_label: clock.stage.label(),
        stage_focus: clock.stage.focus_for(state.rules()),
        opponents,
        danger,
    }
}

fn deal_in_seed(state: &TableState, viewer: Seat, seat: Seat) -> u64 {
    let mut z = state
        .seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ ((viewer.0 as u64) << 40)
        ^ ((seat.0 as u64) << 32)
        ^ (state.discards_total as u64).wrapping_mul(0x2545_F491_4F6C_DD1D);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 约束采样估计单个对手的放铳概率。
///
/// 约束：手牌张数 = 13 − 3×副露组数；每种牌不超过 4 张；
/// 只使用本家可见牌（己方暗手 + 四家牌河 + 四家副露）之外的牌。
/// 在满足约束的听牌手牌里均匀采样，统计各牌种成为和牌张的条件概率；
/// 对手自己牌河里的牌按「打过即放弃」不计入其和牌张（现物安全）；
/// 条件概率再乘以启发式听牌概率得到综合放铳率。
fn sample_opponent_deal_in(
    state: &TableState,
    visible: &TileCounts,
    seat: Seat,
    tenpai_score: u8,
    rng: &mut ChaCha8Rng,
    samples: usize,
) -> (Vec<u8>, Vec<u8>, u16) {
    let p = state.player(seat);
    let melds = p.meld_count();
    if melds > 4 || samples == 0 {
        return (vec![0; KIND_COUNT], vec![0; KIND_COUNT], 0);
    }
    let mut avail = [0u8; KIND_COUNT];
    for (k, slot) in avail.iter_mut().enumerate() {
        *slot = TILE_COPIES.saturating_sub(visible.count(Tile(k as u8)));
    }
    let mut own_discard = [false; KIND_COUNT];
    for d in &p.discards {
        own_discard[d.tile.0 as usize] = true;
    }

    let mut weights = [0f32; KIND_COUNT];
    let mut used = 0usize;
    let mut attempts = 0usize;
    let max_attempts = samples * 16;
    while used < samples && attempts < max_attempts {
        attempts += 1;
        let Some(hand) = construct_tenpai_hand(rng, &avail, melds) else {
            continue;
        };
        let waits: Vec<Tile> = waits_of(&hand, melds)
            .into_iter()
            .filter(|t| !own_discard[t.0 as usize])
            .collect();
        if waits.is_empty() {
            continue;
        }
        // 一手多面听时把 1 均摊给各个和牌张，避免多面听被重复计权
        let w = 1.0 / waits.len() as f32;
        for t in waits {
            weights[t.0 as usize] += w;
        }
        used += 1;
    }
    if used == 0 {
        return (vec![0; KIND_COUNT], vec![0; KIND_COUNT], 0);
    }
    let tenpai_pct: u32 = if p.declared_ting {
        100
    } else {
        tenpai_score as u32
    };
    let mut cond = vec![0u8; KIND_COUNT];
    let mut deal = vec![0u8; KIND_COUNT];
    for k in 0..KIND_COUNT {
        let c = (weights[k] / used as f32 * 100.0).round().clamp(0.0, 100.0) as u32;
        cond[k] = c.min(100) as u8;
        deal[k] = (c * tenpai_pct / 100).min(100) as u8;
    }
    (cond, deal, used.min(u16::MAX as usize) as u16)
}

/// 由「一个和牌形去掉一张」构造一手符合约束的听牌暗手（张数 = 13 − 3×副露）。
fn construct_tenpai_hand(
    rng: &mut ChaCha8Rng,
    avail: &[u8; KIND_COUNT],
    melds: u8,
) -> Option<TileCounts> {
    // 门清有一定概率走七对听牌（6 对 + 单张）
    if melds == 0 && rng.gen_bool(0.1) {
        if let Some(h) = construct_seven_pairs_tenpai(rng, avail) {
            return Some(h);
        }
    }
    let sets = 4usize.checked_sub(melds as usize)?;
    let mut pool = *avail;
    let mut tiles: Vec<Tile> = Vec::with_capacity(sets * 3 + 2);
    for _ in 0..sets {
        if !push_random_set(rng, &mut pool, &mut tiles) {
            return None;
        }
    }
    if !push_random_pair(rng, &mut pool, &mut tiles) {
        return None;
    }
    // 去掉一张 → 至少和牌张就是被去掉的那张，且可能形成多面听
    let idx = rng.gen_range(0..tiles.len());
    tiles.swap_remove(idx);
    Some(TileCounts::of(&tiles))
}

/// 从可用池里随机放入一组面子（顺子或刻子），池子不够时返回 false。
fn push_random_set(
    rng: &mut ChaCha8Rng,
    pool: &mut [u8; KIND_COUNT],
    tiles: &mut Vec<Tile>,
) -> bool {
    let prefer_seq = rng.gen_bool(0.65);
    for attempt in 0..32u32 {
        let seq = if attempt < 24 { prefer_seq } else { !prefer_seq };
        if seq {
            let suit = rng.gen_range(0..3u8);
            let r = rng.gen_range(0..7u8);
            let base = suit * 9 + r;
            let (a, b, c) = (base as usize, base as usize + 1, base as usize + 2);
            if pool[a] > 0 && pool[b] > 0 && pool[c] > 0 {
                pool[a] -= 1;
                pool[b] -= 1;
                pool[c] -= 1;
                tiles.extend([Tile(base), Tile(base + 1), Tile(base + 2)]);
                return true;
            }
        } else {
            let k = rng.gen_range(0..SUITED_KINDS as u8);
            if pool[k as usize] >= 3 {
                pool[k as usize] -= 3;
                tiles.extend([Tile(k), Tile(k), Tile(k)]);
                return true;
            }
        }
    }
    false
}

/// 从可用池里随机放入一对将牌。
fn push_random_pair(
    rng: &mut ChaCha8Rng,
    pool: &mut [u8; KIND_COUNT],
    tiles: &mut Vec<Tile>,
) -> bool {
    for _ in 0..32 {
        let k = rng.gen_range(0..SUITED_KINDS as u8);
        if pool[k as usize] >= 2 {
            pool[k as usize] -= 2;
            tiles.extend([Tile(k), Tile(k)]);
            return true;
        }
    }
    false
}

/// 七对听牌：6 个对子 + 1 张单张（13 张）。
fn construct_seven_pairs_tenpai(
    rng: &mut ChaCha8Rng,
    avail: &[u8; KIND_COUNT],
) -> Option<TileCounts> {
    let mut pool = *avail;
    let mut kinds: Vec<u8> = (0..SUITED_KINDS as u8)
        .filter(|&k| pool[k as usize] >= 2)
        .collect();
    if kinds.len() < 6 {
        return None;
    }
    for i in 0..6 {
        let j = rng.gen_range(i..kinds.len());
        kinds.swap(i, j);
    }
    let mut tiles: Vec<Tile> = Vec::with_capacity(13);
    for &k in &kinds[..6] {
        pool[k as usize] -= 2;
        tiles.push(Tile(k));
        tiles.push(Tile(k));
    }
    let singles: Vec<u8> = (0..SUITED_KINDS as u8)
        .filter(|&k| pool[k as usize] >= 1)
        .collect();
    if singles.is_empty() {
        return None;
    }
    let k = singles[rng.gen_range(0..singles.len())];
    tiles.push(Tile(k));
    Some(TileCounts::of(&tiles))
}

/// 13 − 3×副露 张听牌暗手的全部和牌张（只看向听，不涉及算番）。
fn waits_of(hand: &TileCounts, melds: u8) -> Vec<Tile> {
    let mut out = Vec::new();
    for kind in 0..SUITED_KINDS as u8 {
        let t = Tile(kind);
        if hand.count(t) >= TILE_COPIES {
            continue;
        }
        let mut next = *hand;
        next.add(t);
        if shanten::shanten(&next, melds) == shanten::WIN_SHANTEN {
            out.push(t);
        }
    }
    out
}

fn relative_name(viewer: Seat, seat: Seat) -> &'static str {
    crate::phase::seat_name_from(viewer, seat)
}

fn read_opponent(
    state: &TableState,
    viewer: Seat,
    seat: Seat,
    stage: f32,
) -> OpponentRead {
    let p = state.player(seat);
    let name = relative_name(viewer, seat).to_string();
    let discards: Vec<Tile> = p.discards.iter().map(|d| d.tile).collect();
    let dcount = discards.len() as u32;
    let meld_count = p.melds.len() as u32;

    let mut suit_discards = [0u32; 3];
    for t in &discards {
        if t.is_suited() {
            suit_discards[t.suit_index() as usize] += 1;
        }
    }
    let meld_suits: Vec<u8> = p
        .melds
        .iter()
        .filter(|m| m.tile.is_suited())
        .map(|m| m.tile.suit_index())
        .collect();
    let single_meld_suit = if !meld_suits.is_empty()
        && meld_suits.iter().all(|&s| s == meld_suits[0])
    {
        Some(meld_suits[0])
    } else {
        None
    };

    // 1) 各花色需求强度：牌河几乎不打的色，越可能在收集
    let mut suit_tension = [30u8; 3];
    for s in 0..3 {
        let ds = suit_discards[s] as f32;
        let tension: f32 = if dcount >= 4 {
            let expected = dcount as f32 / 3.0;
            if ds <= expected * 0.35 {
                78.0
            } else if ds <= expected * 0.65 {
                60.0
            } else if ds >= expected * 1.6 {
                15.0
            } else {
                34.0
            }
        } else {
            30.0
        };
        suit_tension[s] = tension.round() as u8;
    }
    if let Some(ms) = single_meld_suit {
        let boost = if meld_count >= 2 { 88 } else { 68 };
        suit_tension[ms as usize] = suit_tension[ms as usize].max(boost);
    }
    // 副露横跨多个花色：清一色基本不成立，降低所有花色聚集度
    if meld_suits.len() >= 2 && !meld_suits.iter().all(|&s| s == meld_suits[0]) {
        for s in 0..3 {
            suit_tension[s] = suit_tension[s].min(45);
        }
    }

    // 2) 听牌可能性（启发式，系数来自 examples/calibration.rs 的真值拟合）
    let tenpai_score: u8 = if p.declared_ting {
        100
    } else {
        let m = (meld_count as usize).min(4);
        let mut tp = TING_BASE[m] + (dcount as i32 * TING_STEP[m]) / 10;
        if crate::phase::Stage::of_progress((stage * 100.0).round() as u8) == crate::phase::Stage::Late
        {
            tp += TING_LATE_BONUS;
        }
        tp.clamp(0, TING_CAP) as u8
    };
    let tenpai_label = if p.declared_ting {
        "已报听"
    } else if tenpai_score >= 80 {
        "很可能已听牌"
    } else if tenpai_score >= 55 {
        "接近听牌"
    } else if tenpai_score >= 30 {
        "可能接近听牌"
    } else {
        "大概率未听"
    };

    // 3) 路线推断
    let mut routes: Vec<RouteRead> = Vec::new();

    // 清一色：需要“副露集中在同一花色”或“长期回避某一花色”两类硬信号，避免早期误报
    let qing_guess: Option<(u8, f32, String)> = if let Some(ms) = single_meld_suit {
        let sn = suit_name(ms);
        let ds = suit_discards[ms as usize];
        let others: u32 = (0..3)
            .filter(|s| *s as u8 != ms)
            .map(|s| suit_discards[s])
            .sum();
        let mut conf = match meld_count {
            1 => 18,
            2 => 42,
            _ => 60,
        };
        let mut ev = vec![format!("副露 {} 组都在{}子", meld_count, sn)];
        if dcount >= 6 && ds == 0 {
            conf += 28;
            ev.push(format!("已打 {} 张却从未打过{}子", dcount, sn));
        } else if dcount >= 4 && ds as f32 <= others as f32 * 0.15 {
            conf += 14;
            ev.push(format!("{}子弃牌仅 {} 张（其他花色 {} 张）", sn, ds, others));
        }
        if conf >= 50 {
            Some((ms, (conf.min(90)) as f32, ev.join("，")))
        } else {
            None
        }
    } else if meld_suits.is_empty() && dcount >= 8 {
        let (s, &cnt) = suit_discards
            .iter()
            .enumerate()
            .min_by_key(|(_, n)| **n)
            .map(|(i, n)| (i as u8, n))
            .unwrap();
        let share = cnt as f32 / dcount as f32;
        if share <= 0.08 {
            let sn = suit_name(s);
            let conf = if dcount >= 12 { 66.0 } else { 52.0 };
            Some((
                s,
                conf,
                format!("已打 {} 张，{}子只出现 {} 张，明显在收{}子", dcount, sn, cnt, sn),
            ))
        } else {
            None
        }
    } else {
        None
    };
    if let Some((suit, conf, evidence)) = qing_guess {
        routes.push(RouteRead {
            route_id: "qing_yi_se",
            label: format!("{}清一色倾向", suit_name(suit)),
            confidence: conf.round() as u8,
            evidence,
            suit: Some(suit),
        });
    }

    // 大对子 / 清大对：副露越多，刻子路线越明显
    if meld_count >= 1 {
        let conf = (26 + meld_count as i32 * 22).min(86) as u8;
        let ev = if let Some(ms) = single_meld_suit {
            format!(
                "已碰/杠 {} 组且都在{}子，既可能大对子，也可能是{}清大对",
                meld_count,
                suit_name(ms),
                suit_name(ms)
            )
        } else {
            format!("已碰/杠 {} 组，刻子需求强，偏向大对子", meld_count)
        };
        routes.push(RouteRead {
            route_id: "da_dui_zi",
            label: "大对子倾向".to_string(),
            confidence: conf,
            evidence: ev,
            suit: single_meld_suit,
        });
    }

    // 七对：仅门清且出牌较多时给出低置信提示
    if meld_count == 0 && dcount >= 6 && !p.declared_ting {
        routes.push(RouteRead {
            route_id: "qi_dui",
            label: "七对 / 门清平胡（低置信）".to_string(),
            confidence: 22,
            evidence: format!("门清且已打 {} 张未见副露，不能排除七对", dcount),
            suit: None,
        });
    }

    let max_conf = routes.iter().map(|r| r.confidence).max().unwrap_or(0);
    routes.push(RouteRead {
        route_id: "ping_hu",
        label: "平胡速攻 / 常规型".to_string(),
        confidence: (50 - max_conf / 2).max(20),
        evidence: "未见明显大牌信号，按常规速度做牌".to_string(),
        suit: None,
    });
    routes.sort_by(|a, b| b.confidence.cmp(&a.confidence));

    // 4) 文字依据
    let mut notes = Vec::new();
    notes.push(format!(
        "牌河 {} 张（万{} / 筒{} / 条{}），副露 {} 组",
        dcount, suit_discards[0], suit_discards[1], suit_discards[2], meld_count
    ));
    if p.declared_ting {
        notes.push("已报听：已进入听牌状态，打生张风险高".to_string());
    } else {
        notes.push(format!(
            "听牌推断：{}（{} 分，按副露 {} 组 + 出牌 {} 张估算）",
            tenpai_label, tenpai_score, meld_count, dcount
        ));
    }
    if let Some(top) = routes.first() {
        if top.confidence >= 55 {
            notes.push(format!("主嫌疑：{}（{}%）", top.label, top.confidence));
        }
    }

    OpponentRead {
        seat,
        name,
        tenpai_score,
        tenpai_label,
        routes,
        suit_tension,
        notes,
        has_pass: p.has_pass,
        declared_ting: p.declared_ting,
        meld_count: meld_count as u8,
        pressure: crate::phase::seat_pressure(viewer, seat),
        stage_label: crate::phase::Stage::of_wall(state.wall_remaining()).label(),
        discards,
        conditional_pct: vec![0; KIND_COUNT],
        deal_in_pct: vec![0; KIND_COUNT],
        samples_used: 0,
    }
}

/// 记忆清单：从公开牌面（TableRead）提炼本局最该盯住的少量关键信息，按重要性排序、最多 4 条。
pub fn memory_focus(read: &TableRead) -> MemoryFocus {
    let mut items: Vec<MemoryItem> = Vec::new();

    // 1) 有豆（通行证）的对手：能无门槛点胡，最该防
    let pass_seats: Vec<&OpponentRead> = read.opponents.iter().filter(|o| o.has_pass).collect();
    if !pass_seats.is_empty() {
        items.push(MemoryItem {
            kind: "pass",
            title: "有豆能点胡".to_string(),
            detail: format!(
                "{}已有通行证，任意番型都能点胡你的生张；对它们格外小心",
                pass_seats
                    .iter()
                    .map(|o| o.name.clone())
                    .collect::<Vec<_>>()
                    .join("、")
            ),
            tiles: Vec::new(),
            seats: pass_seats.iter().map(|o| o.seat.0).collect(),
            weight: 88,
        });
    }

    // 2) 已报听 / 高听牌分：记“谁在听牌”，尽量打其现物
    let loud: Vec<&OpponentRead> = read
        .opponents
        .iter()
        .filter(|o| o.declared_ting || o.tenpai_score >= 55)
        .collect();
    for o in loud {
        let now = o.declared_ting;
        let tiles: Vec<Tile> = o.discards.clone();
        items.push(MemoryItem {
            kind: "meld_watch",
            title: format!("{}{}", o.name, if now { "已报听" } else { "接近听牌" }),
            detail: format!(
                "{}副露 {} 组、已打 {} 张，{}。优先打它牌河里出现过的牌",
                o.name,
                o.meld_count,
                o.discards.len(),
                if now {
                    "已进入听牌，生张极易点炮"
                } else {
                    "听牌概率偏高，尽量减少生张"
                }
            ),
            tiles: safe_examples(&tiles),
            seats: vec![o.seat.0],
            weight: if now { 95 } else { 70 + o.tenpai_score / 10 },
        });
    }

    // 3) 缺色雷区：某对手几乎不打某花色，该花色生张危险
    for o in &read.opponents {
        if let Some(q) = o
            .routes
            .iter()
            .find(|r| r.route_id == "qing_yi_se" && r.confidence >= 55)
        {
            if let Some(suit) = q.suit {
            let sn = suit_name(suit);
            items.push(MemoryItem {
                kind: "avoid_suit",
                title: format!("{}疑似做{}", o.name, q.label.replace("倾向", "")),
                detail: format!("{}子几乎不出现在它牌河——{}子生张尽量别打给它。{}", sn, sn, q.evidence),
                tiles: Vec::new(),
                seats: vec![o.seat.0],
                weight: 60 + (q.confidence as u8).min(35) / 2,
            });
        }
        }
    }

    // 4) 现物清单：三家都打过的绝对安全；否则退而列两家打过的（对这两家安全）
    if read.opponents.len() == 3 {
        let all: Vec<Tile> = read.opponents[0]
            .discards
            .iter()
            .filter(|t| {
                read.opponents[1].discards.contains(t) && read.opponents[2].discards.contains(t)
            })
            .copied()
            .collect();
        let uniq_all = dedup_tiles(&all);
        if !uniq_all.is_empty() {
            items.push(MemoryItem {
                kind: "genbutsu",
                title: "全场现物（绝对安全）".to_string(),
                detail: "三家都打过这些牌，打出不会点任何一家的炮，可优先处理".to_string(),
                tiles: safe_examples(&uniq_all),
                seats: Vec::new(),
                weight: 80,
            });
        } else {
            let mut twice: Vec<(Tile, u8)> = Vec::new();
            let mut seen: Vec<Tile> = Vec::new();
            for o in &read.opponents {
                for &t in &o.discards {
                    if seen.contains(&t) {
                        continue;
                    }
                    seen.push(t);
                    let n = read
                        .opponents
                        .iter()
                        .filter(|x| x.discards.contains(&t))
                        .count() as u8;
                    if n >= 2 {
                        twice.push((t, n));
                    }
                }
            }
            twice.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            let tiles: Vec<Tile> = twice.iter().take(6).map(|x| x.0).collect();
            if !tiles.is_empty() {
                items.push(MemoryItem {
                    kind: "genbutsu",
                    title: "两家现物（对这两家安全）".to_string(),
                    detail: "这些牌已被两家打过：打给剩下那一家才是生张，优先处理掉更安全".to_string(),
                    tiles,
                    seats: Vec::new(),
                    weight: 58,
                });
            }
        }
    }

    // 5) 后盘兜底：没有任何硬信号时，也要给一条可执行的防守动作，避免用户以为无事可做
    if items.is_empty() && crate::phase::Stage::of_progress(read.stage) == crate::phase::Stage::Late
    {
        items.push(MemoryItem {
            kind: "genbutsu",
            title: "已进入末盘（牌墙 ≤ 18 张）：只打现物".to_string(),
            detail: "牌墙所剩不多，三家都可能是听牌状态；优先打各家牌河里出现过的牌，别送中张生张。"
                .to_string(),
            tiles: Vec::new(),
            seats: Vec::new(),
            weight: 66,
        });
    }

    items.sort_by(|a, b| b.weight.cmp(&a.weight).then(a.kind.cmp(&b.kind)));
    items.truncate(4);

    let summary = if items.is_empty() {
        if read.stage_label == "开局" {
            "开局阶段：三家都没露牌，现在没有必须记的危险，专注把自己的牌做到最快向听。".to_string()
        } else {
            format!(
                "{}：暂时没有明显威胁，按自己节奏推进；顺手留意各家牌河里几乎没出现的花色。",
                read.stage_label
            )
        }
    } else {
        let mut hints: Vec<&str> = Vec::new();
        if items.iter().any(|x| x.kind == "pass") {
            hints.push("有豆的家能点胡");
        }
        if items.iter().any(|x| x.kind == "meld_watch") {
            hints.push("谁可能已听牌（打它的现物）");
        }
        if items.iter().any(|x| x.kind == "avoid_suit") {
            hints.push("哪一色是雷区");
        }
        if items.iter().any(|x| x.kind == "genbutsu") {
            hints.push("哪些是现物可以安全处理");
        }
        format!("本局只需记住 {} 条：{}。其余交给教练实时计算。", items.len(), hints.join("、"))
    };
    MemoryFocus { items, summary }
}

fn dedup_tiles(tiles: &[Tile]) -> Vec<Tile> {
    let mut out: Vec<Tile> = Vec::new();
    for &t in tiles {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out.sort_unstable();
    out
}

/// 只展示少量代表牌，避免记忆负担。
fn safe_examples(tiles: &[Tile]) -> Vec<Tile> {
    let mut uniq = dedup_tiles(tiles);
    uniq.truncate(6);
    uniq
}

fn danger_vs_opponent(opp: &OpponentRead, tile: Tile, stage: f32) -> (f32, Vec<String>) {
    let discarded_by_them = opp.discards.contains(&tile);
    let (base, tension, suit_txt) = if tile.is_suited() {
        let rank = tile.rank();
        let base = match rank {
            4 | 5 | 6 => 58.0,
            3 | 7 => 48.0,
            2 | 8 => 40.0,
            _ => 32.0,
        };
        let s = tile.suit_index() as usize;
        (base, opp.suit_tension[s] as f32, suit_name(tile.suit_index()))
    } else {
        (45.0, 45.0, "字")
    };

    let mut score = base * 0.55 + tension * 0.65;
    let mut reasons = Vec::new();
    if discarded_by_them {
        // 捉鸡无振听：对手自己丢过的牌照样能和，现物只是统计上更安全（见 GENBUTSU_DISCOUNT 注释）
        score *= GENBUTSU_DISCOUNT;
        reasons.push(format!("{}已打过此牌（熟张，相对安全）", opp.name));
    } else {
        // 清一色具体花色命中
        if let Some(q) = opp
            .routes
            .iter()
            .find(|r| r.route_id == "qing_yi_se" && r.suit == Some(tile.suit_index()))
        {
            reasons.push(format!(
                "{}怀疑做{}（{}%）",
                opp.name, q.label, q.confidence
            ));
        } else if tension >= 60.0 {
            reasons.push(format!(
                "{}牌河几乎不打{}子，{}子生张偏危险",
                opp.name, suit_txt, suit_txt
            ));
        }
        if opp.tenpai_score >= 55 {
            reasons.push(format!(
                "{}{}（{} 分），生张需谨慎",
                opp.name, opp.tenpai_label, opp.tenpai_score
            ));
        }
        if reasons.is_empty() && opp.tenpai_score >= 30 {
            reasons.push(format!("{}仍可能做常规型，{}子为生张", opp.name, suit_txt));
        }
        // 听牌概率与巡目缩放；再乘座位压力（点炮给下家代价最高，现物不打折）
        score *= (0.55 + 0.6 * (opp.tenpai_score as f32 / 100.0)) * opp.pressure;
    }
    let mut stage_factor = 0.55 + 0.55 * stage;
    if opp.tenpai_score >= 85 {
        stage_factor = stage_factor.max(0.95);
    }
    score = (score * stage_factor).clamp(0.0, 100.0);
    (score, reasons)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hand::{Meld, MeldKind};
    use crate::state::{DiscardRecord, PlayerState, start_hand};
    use crate::rules::default_ruleset;

    fn table_with(seed: u64, setup: impl FnOnce(&mut TableState)) -> TableState {
        let mut st = start_hand(default_ruleset().id.as_str(), seed, Some(Seat(0)), 0);
        setup(&mut st);
        st
    }

    fn push_discards(p: &mut PlayerState, tiles: &[Tile]) {
        for &t in tiles {
            p.discards.push(DiscardRecord {
                tile: t,
                tsumogiri: false,
            });
        }
    }

    #[test]
    fn reads_qing_yi_se_from_same_suit_melds_and_discard_avoidance() {
        let st = table_with(0, |st| {
            // 下家：牌河只打万 / 筒，从未打条；且碰杠两组条子
            let p = st.player_mut(Seat(1));
            let mut d = Vec::new();
            for r in [1u8, 2, 4, 5, 7, 8] {
                d.push(Tile::from_suited(0, r));
            }
            for r in [1u8, 3, 6, 8] {
                d.push(Tile::from_suited(1, r));
            }
            push_discards(p, &d);
            p.melds.push(Meld::new(MeldKind::Peng, Tile::from_suited(2, 3)));
            p.melds.push(Meld::new(MeldKind::GangMing, Tile::from_suited(2, 6)));
            p.turns = 8;
        });
        let r = read_table(&st, Seat(0));
        let opp = r.opponents.iter().find(|o| o.seat == Seat(1)).unwrap();
        assert_eq!(opp.name, "下家");
        assert!(
            opp.suit_tension[2] > opp.suit_tension[0].max(opp.suit_tension[1]),
            "条子需求应最高: {:?}",
            opp.suit_tension
        );
        let q = opp
            .routes
            .iter()
            .find(|x| x.route_id == "qing_yi_se")
            .expect("应推断清一色倾向");
        assert_eq!(q.suit, Some(2));
        assert!(q.confidence >= 60, "{}", q.confidence);
        assert!(q.evidence.contains("从未打过条"), "{}", q.evidence);
        // 条子中张比万子熟张危险
        let risky = r.danger_of(Tile::from_suited(2, 5)).score;
        let safe = r.danger_of(Tile::from_suited(0, 1)).score;
        assert!(risky > safe, "risky={risky}, safe={safe}");
        assert!(r
            .danger_of(Tile::from_suited(2, 5))
            .reasons
            .iter()
            .any(|x| x.contains("清一色") || x.contains("生张")));
    }

    #[test]
    fn one_meld_early_does_not_claim_qing_yi_se() {
        // 只碰过一组、才打两张：不应报清一色（早期误报会让防守全废）
        let st = table_with(3, |st| {
            let p = st.player_mut(Seat(1));
            p.melds.push(Meld::new(MeldKind::Peng, Tile::from_suited(2, 3)));
            push_discards(
                p,
                &[Tile::from_suited(0, 1), Tile::from_suited(1, 9)],
            );
            p.turns = 3;
        });
        let r = read_table(&st, Seat(0));
        let opp = r.opponents.iter().find(|o| o.seat == Seat(1)).unwrap();
        assert!(
            !opp.routes.iter().any(|x| x.route_id == "qing_yi_se"),
            "{:?}",
            opp.routes
        );
    }

    #[test]
    fn menqing_suit_avoidance_reads_qing_yi_se() {
        // 门清但已打 10 张，条子一张没打
        let st = table_with(4, |st| {
            let p = st.player_mut(Seat(2));
            let mut d = Vec::new();
            for r in [1u8, 2, 3, 5, 7, 9] {
                d.push(Tile::from_suited(0, r));
            }
            for r in [2u8, 4, 6, 8] {
                d.push(Tile::from_suited(1, r));
            }
            push_discards(p, &d);
            p.turns = 10;
        });
        let r = read_table(&st, Seat(0));
        let opp = r.opponents.iter().find(|o| o.seat == Seat(2)).unwrap();
        let q = opp
            .routes
            .iter()
            .find(|x| x.route_id == "qing_yi_se")
            .expect("长期回避条子应读出条清一色");
        assert_eq!(q.suit, Some(2));
        assert!(q.evidence.contains("明显在收条子"), "{}", q.evidence);
        // 条子应比万子更危险
        assert!(r.danger_of(Tile::from_suited(2, 5)).score > r.danger_of(Tile::from_suited(0, 5)).score);
    }

    #[test]
    fn genbutsu_and_declared_ting_affect_danger() {
        let st = table_with(1, |st| {
            let p = st.player_mut(Seat(2));
            push_discards(
                p,
                &[
                    Tile::from_suited(0, 5),
                    Tile::from_suited(1, 2),
                    Tile::from_suited(1, 7),
                    Tile::from_suited(2, 3),
                    Tile::from_suited(2, 6),
                ],
            );
            p.turns = 12;
            p.declared_ting = true;
        });
        let r = read_table(&st, Seat(0));
        let opp = r.opponents.iter().find(|o| o.seat == Seat(2)).unwrap();
        assert_eq!(opp.tenpai_score, 100);
        assert_eq!(opp.tenpai_label, "已报听");
        let discarded = r.danger_of(Tile::from_suited(0, 5));
        let unseen = r.danger_of(Tile::from_suited(0, 4));
        assert!(
            discarded.score < unseen.score,
            "熟张应更安全: discarded={}, unseen={}",
            discarded.score,
            unseen.score
        );
        assert!(discarded.reasons.iter().any(|x| x.contains("熟张")));
    }

    #[test]
    fn melds_and_turns_raise_tenpai_suspicion() {
        let st = table_with(2, |st| {
            let p = st.player_mut(Seat(3));
            for r in [1u8, 2, 3] {
                p.melds.push(Meld::new(MeldKind::Peng, Tile::from_suited(0, r)));
            }
            push_discards(p, &[Tile::from_suited(1, 2), Tile::from_suited(1, 8)]);
            p.turns = 10;
        });
        let r = read_table(&st, Seat(0));
        let opp = r.opponents.iter().find(|o| o.seat == Seat(3)).unwrap();
        assert!(opp.tenpai_score >= 70, "{}", opp.tenpai_score);
        assert!(opp.routes.iter().any(|x| x.route_id == "da_dui_zi"));
    }

    #[test]
    fn memory_focus_surfaces_ting_and_common_genbutsu() {
        let st = table_with(5, |st| {
            // 对家报听；三家都打过九万（全场现物）
            for seat in [1u8, 2, 3] {
                let p = st.player_mut(Seat(seat));
                p.discards.push(DiscardRecord {
                    tile: Tile::from_suited(0, 9),
                    tsumogiri: false,
                });
            }
            let opp = st.player_mut(Seat(2));
            opp.declared_ting = true;
            for r in [3u8, 6] {
                opp.discards.push(DiscardRecord {
                    tile: Tile::from_suited(2, r),
                    tsumogiri: false,
                });
            }
            opp.turns = 12;
        });
        let r = read_table(&st, Seat(0));
        let mem = memory_focus(&r);
        assert!(!mem.items.is_empty());
        // 报听对家应排最前（权重最高）
        assert_eq!(mem.items[0].kind, "meld_watch");
        assert!(mem.items[0].seats.contains(&2));
        // 全场现物九万应被列出
        assert!(mem
            .items
            .iter()
            .any(|x| x.kind == "genbutsu" && x.tiles.contains(&Tile::from_suited(0, 9))));
        // 最多 4 条，负担可控
        assert!(mem.items.len() <= 4);
        assert!(mem.summary.contains("记"));
    }

    #[test]
    fn memory_focus_empty_early_means_no_mandatory_threat() {
        let st = start_hand(default_ruleset().id.as_str(), 9, Some(Seat(0)), 0);
        let r = read_table(&st, Seat(0));
        let mem = memory_focus(&r);
        // 开局无人露牌：不应凭空制造危险清单
        assert!(mem.items.iter().all(|x| x.kind != "meld_watch"));
        assert!(mem.summary.contains("开局阶段"), "{}", mem.summary);
    }

    #[test]
    fn memory_focus_lists_pass_and_qing_suit_as_worth_memorizing() {
        let st = table_with(6, |st| {
            // 下家：有豆 + 两组条子副露 + 牌河从未打条
            let p = st.player_mut(Seat(1));
            p.has_pass = true;
            p.melds.push(Meld::new(MeldKind::Peng, Tile::from_suited(2, 3)));
            p.melds.push(Meld::new(MeldKind::Peng, Tile::from_suited(2, 7)));
            let mut d = Vec::new();
            for r in [1u8, 3, 5, 7, 9] {
                d.push(Tile::from_suited(0, r));
            }
            for r in [2u8, 4, 6, 8] {
                d.push(Tile::from_suited(1, r));
            }
            push_discards(p, &d);
            p.turns = 10;
        });
        let r = read_table(&st, Seat(0));
        let mem = memory_focus(&r);
        assert!(mem.items.iter().any(|x| x.kind == "pass"), "{:?}", mem.items);
        assert!(
            mem.items.iter().any(|x| x.kind == "avoid_suit"),
            "{:?}",
            mem.items
        );
        assert!(mem.summary.contains("条") || mem.summary.contains("雷区"), "{}", mem.summary);
    }

    #[test]
    fn table_visible_dedups_claimed_peng_discard() {
        let st = table_with(21, |st| {
            let p = st.player_mut(Seat(1));
            p.melds.push(Meld::new(MeldKind::Peng, Tile::from_suited(0, 5)));
            // 被碰的 5 万仍留在牌河记录里：牌河 1 张 + 副露 3 张只算 3 张实物
            push_discards(
                p,
                &[
                    Tile::from_suited(0, 5),
                    Tile::from_suited(2, 3),
                ],
            );
        });
        let own = st.player(Seat(0)).hand;
        let visible = table_visible(&st, Seat(0));
        assert_eq!(
            visible.count(Tile::from_suited(0, 5)),
            own.count(Tile::from_suited(0, 5)) + 3
        );
        assert_eq!(
            visible.count(Tile::from_suited(2, 3)),
            own.count(Tile::from_suited(2, 3)) + 1
        );
    }

    #[test]
    fn constrained_sampling_is_deterministic_and_respects_self_discards() {
        let st = table_with(22, |st| {
            let p = st.player_mut(Seat(2));
            push_discards(
                p,
                &[
                    Tile::from_suited(0, 5),
                    Tile::from_suited(1, 2),
                    Tile::from_suited(1, 7),
                    Tile::from_suited(2, 3),
                    Tile::from_suited(2, 6),
                ],
            );
            p.turns = 12;
            p.declared_ting = true;
        });
        let r1 = read_table(&st, Seat(0));
        let r2 = read_table(&st, Seat(0));
        for (a, b) in r1.opponents.iter().zip(r2.opponents.iter()) {
            assert_eq!(a.samples_used, b.samples_used);
            assert_eq!(a.conditional_pct, b.conditional_pct);
            assert_eq!(a.deal_in_pct, b.deal_in_pct);
        }
        let opp = r1.opponents.iter().find(|o| o.seat == Seat(2)).unwrap();
        assert!(opp.samples_used > 0, "应采到合法听牌样本");
        assert!(opp.samples_used <= DEAL_IN_SAMPLES as u16);
        // 对手自己打过的牌（现物）不计为其和牌张
        for t in &opp.discards {
            assert_eq!(
                opp.conditional_pct[t.0 as usize], 0,
                "现物 {} 条件概率应为 0",
                t.label()
            );
        }
        // 每手样本的和牌张权重之和为 1 → 条件概率总和约为 100（取整误差）
        let sum: u32 = opp.conditional_pct.iter().map(|&v| v as u32).sum();
        assert!((75..=125).contains(&sum), "条件概率总和异常: {sum}");
        assert!(opp.conditional_pct.iter().all(|&v| v <= 100));
        // 已报听：综合放铳率 == 条件概率
        assert_eq!(opp.deal_in_pct, opp.conditional_pct);
        // 牌种危险度里的放铳概率应等于三家并集
        for kind in 0..KIND_COUNT {
            let mut survive = 1.0f64;
            for o in &r1.opponents {
                survive *= 1.0 - o.deal_in_pct[kind] as f64 / 100.0;
            }
            let expect = ((1.0 - survive) * 100.0).round().clamp(0.0, 100.0) as u8;
            assert_eq!(r1.danger[kind].deal_in_pct, expect);
        }
    }

    #[test]
    fn constrained_sampling_scales_with_tenpai_probability() {
        let st = table_with(23, |st| {
            let p = st.player_mut(Seat(1));
            p.melds.push(Meld::new(MeldKind::Peng, Tile::from_suited(0, 3)));
            p.melds.push(Meld::new(MeldKind::Peng, Tile::from_suited(1, 6)));
            push_discards(p, &[Tile::from_suited(2, 1), Tile::from_suited(2, 9)]);
            p.turns = 8;
        });
        let r = read_table(&st, Seat(0));
        let opp = r.opponents.iter().find(|o| o.seat == Seat(1)).unwrap();
        assert!(!opp.declared_ting);
        assert!(opp.tenpai_score > 0 && opp.tenpai_score < 100);
        assert!(opp.samples_used > 0);
        assert!(opp
            .deal_in_pct
            .iter()
            .zip(opp.conditional_pct.iter())
            .all(|(&d, &c)| d <= c));
        assert!(opp.deal_in_pct.iter().any(|&d| d > 0), "非报听也应有权重");
    }

    #[test]
    fn constrained_sampling_handles_empty_or_disabled_pool() {
        let st = table_with(24, |_| {});
        let mut full = TileCounts::default();
        for kind in 0..SUITED_KINDS as u8 {
            for _ in 0..TILE_COPIES {
                full.add(Tile(kind));
            }
        }
        let mut rng = ChaCha8Rng::seed_from_u64(1);
        let (cond, deal, used) =
            sample_opponent_deal_in(&st, &full, Seat(1), 90, &mut rng, DEAL_IN_SAMPLES);
        assert_eq!(used, 0);
        assert!(cond.iter().all(|&v| v == 0));
        assert!(deal.iter().all(|&v| v == 0));
        let (_, _, used0) =
            sample_opponent_deal_in(&st, &full, Seat(1), 90, &mut rng, 0);
        assert_eq!(used0, 0);
    }
}
