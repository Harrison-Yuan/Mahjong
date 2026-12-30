//! 手牌分析与打牌建议（M1 核心能力）。
//!
//! 输出结构固定为：向听 → 进张/听牌 → 适合牌型 → 打牌优先级（含理由）→ 路线 → 鸡牌提示。
//! 评分以速度（向听 + 进张）为主，番型潜力与鸡牌期望用于同向听时的取舍，全部理由可解释。

use crate::decompose::decompose_all;
use crate::fan::WinFlags;
use crate::hand::HandView;
use crate::lookahead;
use crate::rules::RuleConfig;
use crate::shanten::{self, WIN_SHANTEN};
use crate::shape;
use crate::tenpai::{self, Wait};
use crate::tile::{suit_name, Tile, TileCounts, KIND_COUNT, WU_GU_JI, YAO_JI};
use crate::ukeire::{self, Ukeire};

/// 牌桌风险上下文：每张牌对对手的放铳危险度（0..=100）与依据。
/// 由 `read::read_table` 依据公开牌面生成；为空表示不考虑防守。
#[derive(Clone, Debug)]
pub struct RiskContext {
    pub danger: [u8; KIND_COUNT],
    pub notes: [Vec<String>; KIND_COUNT],
}

impl Default for RiskContext {
    fn default() -> Self {
        RiskContext {
            danger: [0; KIND_COUNT],
            notes: std::array::from_fn(|_| Vec::new()),
        }
    }
}

impl RiskContext {
    pub fn danger_of(&self, tile: Tile) -> u8 {
        self.danger[tile.0 as usize]
    }
}

/// 危险度分档标签。
pub fn danger_level(score: u8) -> &'static str {
    if score >= 75 {
        "危险"
    } else if score >= 50 {
        "偏危险"
    } else if score >= 30 {
        "中等"
    } else {
        "安全"
    }
}

#[derive(Clone, Debug)]
pub struct ShantenInfo {
    pub standard: i8,
    pub seven_pairs: Option<i8>,
    pub best: i8,
}

#[derive(Clone, Debug)]
pub struct FanPotential {
    pub fan_id: String,
    pub name: String,
    pub value: u32,
    /// 0..=1 完成度
    pub progress: f32,
    /// 做到该牌型的向听（专用路线）
    pub distance: i8,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct Reason {
    pub code: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct DiscardCandidate {
    pub tile: Tile,
    pub shanten_after: i8,
    pub ukeire: Ukeire,
    pub ev: f32,
    pub reasons: Vec<Reason>,
    /// 打出后若听牌，给出听牌集合
    pub tenpai: Vec<Wait>,
    /// 该牌对当前牌桌的放铳危险度（0..=100），无风险上下文时为 None
    pub danger: Option<(u8, String)>,
    /// 一层前瞻：摸到后不降向听、但能让进张变多的改良牌
    pub improvement: Vec<lookahead::ImprovementTile>,
    /// 一层前瞻：同进张候选之间用于取舍的期望增量
    pub lookahead_bonus: f32,
}

#[derive(Clone, Debug)]
pub struct Route {
    pub name: String,
    pub fan_id: Option<String>,
    pub shanten: i8,
    pub ukeire_total: u16,
    pub expected_fan: (u32, u32),
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct ChickenAdvice {
    pub yaoji_count: u8,
    pub wuguji_count: u8,
    pub potential_fan: u32,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct HandAnalysis {
    /// 手牌结构张数（13 = 等待/待打，14 = 摸牌后待打或已和牌）
    pub structural_tiles: u16,
    /// 当前 14 张是否已和牌
    pub winning: bool,
    pub shanten: ShantenInfo,
    /// 13 张手牌的整体进张（14 张时为空，见各弃牌候选）
    pub ukeire: Ukeire,
    /// 13 张听牌时的听牌集合
    pub tenpai: Vec<Wait>,
    pub fan_potential: Vec<FanPotential>,
    pub discard_advice: Vec<DiscardCandidate>,
    pub routes: Vec<Route>,
    pub chicken: ChickenAdvice,
}

/// 分析一手牌（可见牌仅含己方手牌与副露）。
pub fn analyze(hand: &HandView, flags: WinFlags, rules: &RuleConfig) -> HandAnalysis {
    let visible = hand.visible_counts();
    analyze_with_visible(hand, flags, rules, &visible)
}

/// 分析一手牌，并传入完整可见牌（己方手牌 + 牌河 + 全部副露）用于精确扣减剩余枚数。
pub fn analyze_with_visible(
    hand: &HandView,
    flags: WinFlags,
    rules: &RuleConfig,
    visible: &TileCounts,
) -> HandAnalysis {
    analyze_with_risk(hand, flags, rules, visible, None)
}

/// 分析一手牌：可见牌决定进张扣减，`risk` 决定防守权重（读牌结果）。
pub fn analyze_with_risk(
    hand: &HandView,
    flags: WinFlags,
    rules: &RuleConfig,
    visible: &TileCounts,
    risk: Option<&RiskContext>,
) -> HandAnalysis {
    let structural = hand.structural_tiles();
    let open = hand.meld_count();
    let winning = structural == 14 && !decompose_all(hand).is_empty();
    let chicken = chicken_advice(hand, rules);

    if winning {
        let shanten = shanten_info(&hand.concealed, open);
        let routes = build_routes(
            hand,
            visible,
            shanten.best,
            Ukeire::default(),
            &[],
            &[],
            rules,
        );
        return HandAnalysis {
            structural_tiles: structural,
            winning: true,
            shanten,
            ukeire: Ukeire::default(),
            tenpai: Vec::new(),
            fan_potential: Vec::new(),
            discard_advice: Vec::new(),
            routes,
            chicken,
        };
    }

    if structural == 14 {
        let (candidates, best_shanten, best_ukeire_total) =
            discard_candidates(hand, visible, flags, rules, risk);
        let shanten = shanten_info(&hand.concealed, open);
        let best_discard_potentials = candidates
            .first()
            .map(|c| potentials_after(hand, c.tile, visible, rules))
            .unwrap_or_default();
        let routes = build_routes(
            hand,
            visible,
            best_shanten,
            Ukeire {
                total: best_ukeire_total,
                tiles: Vec::new(),
            },
            &[],
            &best_discard_potentials,
            rules,
        );
        return HandAnalysis {
            structural_tiles: structural,
            winning: false,
            shanten,
            ukeire: Ukeire::default(),
            tenpai: Vec::new(),
            fan_potential: best_discard_potentials,
            discard_advice: candidates,
            routes,
            chicken,
        };
    }

    // 13 张（或非标准张数）手牌
    let shanten = shanten_info(&hand.concealed, open);
    let uk = if structural == 13 {
        ukeire::ukeire(hand, visible)
    } else {
        Ukeire::default()
    };
    let tp = if structural == 13 && shanten.best == 0 {
        tenpai::waits(hand, visible, flags, rules)
    } else {
        Vec::new()
    };
    let potentials = compute_potentials(hand, visible, rules);
    let routes = build_routes(hand, visible, shanten.best, uk.clone(), &tp, &potentials, rules);

    HandAnalysis {
        structural_tiles: structural,
        winning: false,
        shanten,
        ukeire: uk,
        tenpai: tp,
        fan_potential: potentials,
        discard_advice: Vec::new(),
        routes,
        chicken,
    }
}

fn shanten_info(counts: &TileCounts, open: u8) -> ShantenInfo {
    let standard = shanten::shanten_standard(counts, open);
    let seven_pairs = shanten::shanten_seven_pairs(counts, open);
    let best = match seven_pairs {
        Some(sp) => standard.min(sp),
        None => standard,
    };
    ShantenInfo {
        standard,
        seven_pairs,
        best,
    }
}

fn chicken_advice(hand: &HandView, rules: &RuleConfig) -> ChickenAdvice {
    let mut all = hand.concealed;
    for meld in &hand.melds {
        for t in meld.tiles() {
            all.add(t);
        }
    }
    let yaoji_count = all.count(YAO_JI);
    let wuguji_count = all.count(WU_GU_JI);
    let cfg = &rules.chicken;
    let potential_fan = yaoji_count as u32 * cfg.yaoji_fan + wuguji_count as u32 * cfg.wuguji_fan;

    let mut notes = Vec::new();
    if yaoji_count > 0 {
        notes.push(format!(
            "手里有 {} 张幺鸡（听牌后约 {} 番）",
            yaoji_count,
            yaoji_count as u32 * cfg.yaoji_fan
        ));
    }
    if wuguji_count > 0 {
        notes.push(format!(
            "手里有 {} 张乌骨鸡（听牌后约 {} 番）",
            wuguji_count,
            wuguji_count as u32 * cfg.wuguji_fan
        ));
    }
    if yaoji_count + wuguji_count == 0 {
        notes.push("手里暂无幺鸡 / 乌骨鸡".to_string());
    } else {
        notes.push(format!(
            "鸡分仅在听牌 / 和牌后生效；本局首张打出幺鸡计冲锋鸡 +{} 番、乌骨鸡 +{} 番，被碰杠转责任鸡",
            cfg.chongfeng_yaoji, cfg.chongfeng_wuguji
        ));
    }
    if yaoji_count + wuguji_count >= 3 {
        notes.push("鸡牌较多：注意保留与冲锋 / 责任鸡风险".to_string());
    }

    ChickenAdvice {
        yaoji_count,
        wuguji_count,
        potential_fan,
        notes,
    }
}

struct PendingCandidate {
    tile: Tile,
    shanten_after: i8,
    ukeire: Ukeire,
    ev: f32,
    tenpai: Vec<Wait>,
    potentials_after: Vec<FanPotential>,
    /// 打出的牌若拆散了复合形，这里给出说明
    shape_note: Option<String>,
    /// 该牌的放铳危险度（分值 + 可读依据）
    danger: Option<(u8, String)>,
    /// 一层前瞻：改良牌与期望增量
    improvement: Vec<lookahead::ImprovementTile>,
    lookahead_bonus: f32,
}

/// 暗手展开为牌列表（按牌种升序）。
fn expand_tiles(counts: &TileCounts) -> Vec<Tile> {
    let mut out = Vec::new();
    for kind in 0..KIND_COUNT as u8 {
        let t = Tile(kind);
        for _ in 0..counts.count(t) {
            out.push(t);
        }
    }
    out
}

/// 打出一张牌是否真的拆损了复合形（价值下降），若是则返回形状名称。
fn shape_break_note(tiles: &[Tile], discard: Tile) -> Option<String> {
    if !discard.is_suited() {
        return None;
    }
    for guide in shape::detect_hand_shapes(tiles) {
        if guide.suit != discard.suit_index() || !guide.ranks.contains(&discard.rank()) {
            continue;
        }
        let mut after = guide.ranks.clone();
        let pos = after.iter().position(|&r| r == discard.rank())?;
        after.remove(pos);
        if shape::block_value(&after) < shape::block_value(&guide.ranks) {
            return Some(guide.name.clone());
        }
    }
    None
}

fn discard_candidates(
    hand: &HandView,
    visible: &TileCounts,
    flags: WinFlags,
    rules: &RuleConfig,
    risk: Option<&RiskContext>,
) -> (Vec<DiscardCandidate>, i8, u16) {
    let open = hand.meld_count();
    let tiles_all = expand_tiles(&hand.concealed);
    let mut pending: Vec<PendingCandidate> = Vec::new();

    for kind in 0..KIND_COUNT as u8 {
        let tile = Tile(kind);
        if hand.concealed.count(tile) == 0 {
            continue;
        }
        let after = hand_without(hand, tile);
        let info_after = shanten_info(&after.concealed, open);
        let s_after = info_after.best;
        let uk = ukeire::ukeire(&after, visible);
        let tp = if s_after == 0 {
            tenpai::waits(&after, visible, flags, rules)
        } else {
            Vec::new()
        };
        let potentials_after = compute_potentials(&after, visible, rules);

        // 评分为解释性启发式：向听层级严格优先（1000 权重压过进张/番型/鸡牌），
        // 进张 > 大牌潜力 > 鸡牌期望仅用于同向听时的取舍
        let mut ev = -(s_after as f32) * 1000.0 + uk.total as f32 * 2.0;
        let best_big = potentials_after
            .iter()
            .filter(|p| p.value > 1 && p.distance <= s_after + 1)
            .map(|p| (p.value as f32) * p.progress * 0.3)
            .fold(0.0f32, f32::max);
        ev += best_big;
        if tile == YAO_JI {
            ev -= rules.chicken.yaoji_fan as f32;
        } else if tile == WU_GU_JI {
            ev -= rules.chicken.wuguji_fan as f32;
        }

        // 复合形：拆掉已成形的复合形在同向听时更不划算（幅度小于 2 张进张，不影响向听优先级）
        let shape_note = shape_break_note(&tiles_all, tile);
        if shape_note.is_some() {
            ev -= 3.0;
        }

        // 防守：读牌给出的放铳危险度越低越该先打；自己已听牌时权重降低（该冲就冲）
        let danger = risk.map(|rc| {
            let score = rc.danger_of(tile);
            let label = danger_level(score);
            let why = rc.notes[tile.0 as usize].join("；");
            let text = if why.is_empty() {
                label.to_string()
            } else {
                format!("{}：{}", label, why)
            };
            (score, text)
        });
        if let Some((score, _)) = &danger {
            let push = if s_after <= 0 { 0.45 } else { 1.0 };
            ev -= *score as f32 / 100.0 * 12.0 * push;
        }

        pending.push(PendingCandidate {
            tile,
            shanten_after: s_after,
            ukeire: uk,
            ev,
            tenpai: tp,
            potentials_after,
            shape_note,
            danger,
            improvement: Vec::new(),
            lookahead_bonus: 0.0,
        });
    }

    let min_shanten = pending
        .iter()
        .map(|p| p.shanten_after)
        .min()
        .unwrap_or(8);
    let max_ukeire = pending.iter().map(|p| p.ukeire.total).max().unwrap_or(0);

    // 一层前瞻：只对「最快向听且进张并列最多」的候选做，且限制数量，避免热路径变慢。
    // 进张不同的候选仍由即时进张数决定，不会被前瞻翻盘。
    let best_ukeire_at_min = pending
        .iter()
        .filter(|p| p.shanten_after == min_shanten)
        .map(|p| p.ukeire.total)
        .max()
        .unwrap_or(0);
    let mut contenders: Vec<usize> = (0..pending.len())
        .filter(|&i| {
            let p = &pending[i];
            p.shanten_after == min_shanten
                && p.shanten_after >= 1
                && p.shanten_after <= lookahead::MAX_SHANTEN
                && p.ukeire.total == best_ukeire_at_min
        })
        .collect();
    contenders.sort_by(|&a, &b| {
        pending[b]
            .ev
            .partial_cmp(&pending[a].ev)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(pending[a].tile.cmp(&pending[b].tile))
    });
    contenders.truncate(lookahead::MAX_CANDIDATES);
    let ev_best = pending
        .iter()
        .enumerate()
        .max_by(|a, b| {
            a.1.ev
                .partial_cmp(&b.1.ev)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.1.tile.cmp(&a.1.tile))
        })
        .map(|(i, _)| i);
    for &idx in &contenders {
        let after = hand_without(hand, pending[idx].tile);
        let la = lookahead::evaluate(&after, visible, pending[idx].shanten_after, pending[idx].ukeire.total);
        pending[idx].ev += la.bonus;
        pending[idx].lookahead_bonus = la.bonus;
        pending[idx].improvement = la.improvement_tiles;
    }
    // 若评分最高的候选不在并列组里（例如靠大牌路线 / 鸡牌胜出），也给它补上改良牌用于展示
    if let Some(idx) = ev_best {
        if !contenders.contains(&idx)
            && pending[idx].shanten_after >= 1
            && pending[idx].shanten_after <= lookahead::MAX_SHANTEN
        {
            let after = hand_without(hand, pending[idx].tile);
            let la = lookahead::evaluate(
                &after,
                visible,
                pending[idx].shanten_after,
                pending[idx].ukeire.total,
            );
            pending[idx].improvement = la.improvement_tiles;
        }
    }

    pending.sort_by(|a, b| {
        b.ev.partial_cmp(&a.ev)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.tile.cmp(&b.tile))
    });

    let candidates: Vec<DiscardCandidate> = pending
        .into_iter()
        .map(|p| {
            let mut reasons = Vec::new();
            if p.shanten_after <= min_shanten {
                reasons.push(Reason {
                    code: "shanten_best".into(),
                    text: format!("保持最快向听（{} 向听）", p.shanten_after),
                });
            } else {
                reasons.push(Reason {
                    code: "shanten_regress".into(),
                    text: format!(
                        "向听退步到 {} 向听（最快 {} 向听）",
                        p.shanten_after, min_shanten
                    ),
                });
            }
            if p.ukeire.total > 0 {
                let sample: String = p
                    .ukeire
                    .tiles
                    .iter()
                    .take(3)
                    .map(|t| format!("{}×{}", t.tile.label(), t.remaining))
                    .collect::<Vec<_>>()
                    .join("、");
                if p.ukeire.total == max_ukeire {
                    reasons.push(Reason {
                        code: "ukeire_max".into(),
                        text: format!("进张最多：有效牌剩 {} 张（{}）", p.ukeire.total, sample),
                    });
                } else {
                    reasons.push(Reason {
                        code: "ukeire".into(),
                        text: format!("有效牌剩 {} 张（{}）", p.ukeire.total, sample),
                    });
                }
            }
            if !p.tenpai.is_empty() {
                let waits_text: String = p
                    .tenpai
                    .iter()
                    .take(4)
                    .map(|w| format!("{}×{}", w.tile.label(), w.remaining))
                    .collect::<Vec<_>>()
                    .join("、");
                reasons.push(Reason {
                    code: "tenpai_after_discard".into(),
                    text: format!("打出后听牌：{}", waits_text),
                });
            }
            if let Some(big) = p
                .potentials_after
                .iter()
                .filter(|x| x.value > 1 && x.distance <= p.shanten_after + 1)
                .max_by_key(|x| x.value)
            {
                reasons.push(Reason {
                    code: "big_hand_route".into(),
                    text: format!("保留{}路线（约 {} 番）", big.name, big.value),
                });
            }
            if p.tile == YAO_JI || p.tile == WU_GU_JI {
                let fan = if p.tile == YAO_JI {
                    rules.chicken.yaoji_fan
                } else {
                    rules.chicken.wuguji_fan
                };
                reasons.push(Reason {
                    code: "chicken_loss".into(),
                    text: format!(
                        "打出{}会损失约 {} 番鸡分；若为本局首张，打出者计冲锋鸡 +{} 番，被碰/杠转责任鸡",
                        p.tile.label(),
                        fan,
                        if p.tile == YAO_JI {
                            rules.chicken.chongfeng_yaoji
                        } else {
                            rules.chicken.chongfeng_wuguji
                        }
                    ),
                });
            }
            if let Some(name) = &p.shape_note {
                reasons.push(Reason {
                    code: "shape_break".into(),
                    text: format!(
                        "打 {} 会拆掉已经成形的{}：同向听时应优先打不破坏形状的浮牌",
                        p.tile.label(),
                        name
                    ),
                });
            }
            if let Some((score, text)) = &p.danger {
                reasons.push(Reason {
                    code: (if *score >= 50 { "danger" } else { "safe" }).to_string(),
                    text: format!(
                        "放铳危险度 {} / 100（{}）",
                        score, text
                    ),
                });
            }
            if !p.improvement.is_empty() {
                let sample: String = p
                    .improvement
                    .iter()
                    .take(3)
                    .map(|im| format!("{}×{}", im.tile.label(), im.remaining))
                    .collect::<Vec<_>>()
                    .join("、");
                let best_after = p
                    .improvement
                    .iter()
                    .map(|im| im.ukeire_after)
                    .max()
                    .unwrap_or(p.ukeire.total);
                let imp_total: u16 = p.improvement.iter().map(|im| im.remaining as u16).sum();
                reasons.push(Reason {
                    code: "improvement".into(),
                    text: format!(
                        "改良牌 {} 张（{}）：摸到后不降向听，进张可从 {} 张提到 {} 张",
                        imp_total, sample, p.ukeire.total, best_after
                    ),
                });
            }
            DiscardCandidate {
                tile: p.tile,
                danger: p.danger,
                shanten_after: p.shanten_after,
                ukeire: p.ukeire,
                ev: p.ev,
                reasons,
                tenpai: p.tenpai,
                improvement: p.improvement,
                lookahead_bonus: p.lookahead_bonus,
            }
        })
        .collect();

    let best_ukeire = candidates
        .iter()
        .filter(|c| c.shanten_after <= min_shanten)
        .map(|c| c.ukeire.total)
        .max()
        .unwrap_or(0);
    (candidates, min_shanten, best_ukeire)
}

fn hand_without(hand: &HandView, tile: Tile) -> HandView {
    let mut concealed = hand.concealed;
    concealed.remove(tile);
    HandView::new(concealed, hand.melds.clone())
}

fn potentials_after(
    hand: &HandView,
    discard: Tile,
    visible: &TileCounts,
    rules: &RuleConfig,
) -> Vec<FanPotential> {
    let after = hand_without(hand, discard);
    compute_potentials(&after, visible, rules)
}

/// 计算当前手牌"适合做什么牌型"（清一色 / 七对 / 龙七对 / 大对子）。
fn compute_potentials(
    hand: &HandView,
    visible: &TileCounts,
    rules: &RuleConfig,
) -> Vec<FanPotential> {
    let mut out: Vec<FanPotential> = Vec::new();
    let open = hand.meld_count();
    let total_physical = hand.physical_tiles().max(1);
    let meld_physical: u16 = hand.melds.iter().map(|m| m.tile_count() as u16).sum();

    // 清一色
    for suit in 0..3u8 {
        let melds_ok = hand
            .melds
            .iter()
            .all(|m| m.tile.is_suited() && m.tile.suit_index() == suit);
        if !melds_ok {
            continue;
        }
        let mut in_suit = 0u16;
        let mut restricted = TileCounts::default();
        for rank in 0..9u8 {
            let t = Tile(suit * 9 + rank);
            let c = hand.concealed.count(t);
            in_suit += c as u16;
            for _ in 0..c {
                restricted.add(t);
            }
        }
        if in_suit == 0 && hand.melds.is_empty() {
            continue;
        }
        let physical_in_suit = in_suit + meld_physical;
        let progress = physical_in_suit as f32 / total_physical as f32;
        if in_suit < 5 && progress < 0.5 {
            continue;
        }
        let sh = shanten::shanten_standard(&restricted, open);
        let t_s = in_suit + open as u16 * 3;
        let draws = std::cmp::max(14i16 - t_s as i16, sh as i16 + 1).max(0);
        let distance = (draws - 1).max(WIN_SHANTEN as i16) as i8;
        let name = rules
            .main_fan("qing_yi_se")
            .map(|f| f.name.clone())
            .unwrap_or_else(|| "清一色".into());
        let value = rules.fan_value("qing_yi_se");
        out.push(FanPotential {
            fan_id: "qing_yi_se".into(),
            name,
            value,
            progress: progress.min(1.0),
            distance,
            note: format!(
                "{}子同花色 {}/{} 张，还差约 {} 张",
                suit_name(suit),
                physical_in_suit,
                total_physical,
                draws.max(0)
            ),
        });
    }

    // 七对 / 龙七对
    if open == 0 {
        if let Some(sp) = shanten::shanten_seven_pairs(&hand.concealed, 0) {
            let mut pairs = 0u8;
            let mut quads = 0u8;
            for kind in 0..KIND_COUNT as u8 {
                let c = hand.concealed.count(Tile(kind));
                pairs += c / 2;
                if c == 4 {
                    quads += 1;
                }
            }
            if pairs >= 3 || sp <= 3 {
                let has_quad = quads > 0;
                let (fan_id, fallback_name) = if has_quad {
                    ("long_qi_dui", "龙七对")
                } else {
                    ("qi_dui", "七对")
                };
                let name = rules
                    .main_fan(fan_id)
                    .map(|f| f.name.clone())
                    .unwrap_or_else(|| fallback_name.into());
                let value = rules.fan_value(fan_id);
                let note = if has_quad {
                    format!(
                        "已有 {} 对且含四归一，{} 向听；成牌计{} {} 番",
                        pairs, sp, name, value
                    )
                } else {
                    format!("已有 {} 对，还差 {} 对，{} 向听", pairs, 7u8.saturating_sub(pairs), sp)
                };
                out.push(FanPotential {
                    fan_id: fan_id.into(),
                    name,
                    value,
                    progress: (pairs as f32 / 7.0).min(1.0),
                    distance: sp,
                    note,
                });
            }
        }
    }

    // 大对子
    let triplets = (0..KIND_COUNT as u8)
        .filter(|&k| hand.concealed.count(Tile(k)) >= 3)
        .count() as u8;
    let pairs = (0..KIND_COUNT as u8)
        .filter(|&k| hand.concealed.count(Tile(k)) == 2)
        .count() as u8;
    let st = shanten::shanten_all_triplets(&hand.concealed, open);
    if open + triplets + pairs >= 3 || st <= 3 {
        let name = rules
            .main_fan("da_dui_zi")
            .map(|f| f.name.clone())
            .unwrap_or_else(|| "大对子".into());
        let value = rules.fan_value("da_dui_zi");
        let progress = (((open + triplets) as f32) + 0.5 * pairs as f32) / 4.0;
        out.push(FanPotential {
            fan_id: "da_dui_zi".into(),
            name,
            value,
            progress: progress.min(0.95),
            distance: st,
            note: format!("已有 {} 刻 {} 对，{} 向听", open + triplets, pairs, st),
        });
    }

    out.sort_by(|a, b| {
        a.distance
            .cmp(&b.distance)
            .then(b.value.cmp(&a.value))
            .then(a.fan_id.cmp(&b.fan_id))
    });
    out.truncate(5);
    let _ = visible; // 预留：可见牌可用于修正完成度
    out
}

/// 某条做牌路线的专用进张：清一色只算目标花色，七对 / 大对子用各自的向听口径。
///
/// 提取为公开函数，供 `route`（做牌路线推荐）与 `build_routes` 共用，避免两套算法。
pub fn route_ukeire(hand: &HandView, fan_id: &str, visible: &TileCounts) -> Ukeire {
    match fan_id {
        "qing_yi_se" => {
            // 目标花色：暗手中张数最多、且副露允许的花色
            let mut best_suit: Option<(u8, u16)> = None;
            for suit in 0..3u8 {
                let ok = hand
                    .melds
                    .iter()
                    .all(|m| m.tile.is_suited() && m.tile.suit_index() == suit);
                if !ok {
                    continue;
                }
                let c: u16 = (0..9u8)
                    .map(|r| hand.concealed.count(Tile(suit * 9 + r)) as u16)
                    .sum();
                if best_suit.map(|(_, bc)| c > bc).unwrap_or(true) {
                    best_suit = Some((suit, c));
                }
            }
            let Some((suit, _)) = best_suit else {
                return Ukeire::default();
            };
            let mut restricted = TileCounts::default();
            for r in 0..9u8 {
                let t = Tile(suit * 9 + r);
                for _ in 0..hand.concealed.count(t) {
                    restricted.add(t);
                }
            }
            ukeire::ukeire_with(
                &restricted,
                hand.meld_count(),
                visible,
                |t| t.is_suited() && t.suit_index() == suit,
                shanten::shanten_standard,
            )
        }
        "qi_dui" | "long_qi_dui" => ukeire::ukeire_with(
            &hand.concealed,
            0,
            visible,
            |_| true,
            |c, _| shanten::shanten_seven_pairs(c, 0).unwrap_or(8),
        ),
        "da_dui_zi" => ukeire::ukeire_with(
            &hand.concealed,
            hand.meld_count(),
            visible,
            |_| true,
            shanten::shanten_all_triplets,
        ),
        _ => Ukeire::default(),
    }
}

/// 路线列表：一律由 `route::evaluate` 产出（唯一实现），复盘面板与实时教练同一口径，
/// 同一手牌不会被拆成两条看起来互相独立的清一色推荐。
fn build_routes(
    hand: &HandView,
    visible: &TileCounts,
    best_shanten: i8,
    fastest_ukeire: Ukeire,
    tenpai: &[Wait],
    potentials: &[FanPotential],
    rules: &RuleConfig,
) -> Vec<Route> {
    // 复盘面板没有牌桌上下文：按起手牌墙、无通行证口径评估
    let ctx = crate::route::RouteContext::default();
    let options = crate::route::evaluate(
        hand,
        visible,
        best_shanten,
        fastest_ukeire.total,
        potentials,
        rules,
        &ctx,
    );
    let advice = crate::route::recommend(&options);
    let waits_text: String = tenpai
        .iter()
        .take(4)
        .map(|w| format!("{}×{}", w.tile.label(), w.remaining))
        .collect::<Vec<_>>()
        .join("、");
    // 已听牌时番值区间按听牌张精确给；未听牌只给「不牺牲速度就能瞄准」的番值
    let (fast_min, fast_max) = if !tenpai.is_empty() {
        let values: Vec<u32> = tenpai
            .iter()
            .map(|w| w.by_discard.fan_total.max(w.by_self_draw.fan_total))
            .collect();
        (
            *values.iter().min().unwrap_or(&1),
            *values.iter().max().unwrap_or(&1),
        )
    } else {
        let target = options
            .iter()
            .find(|o| o.route == advice.target)
            .map(|o| o.value)
            .unwrap_or(1);
        (1, target.max(1))
    };

    let mut routes: Vec<Route> = Vec::new();
    for o in options.iter().filter(|o| o.available) {
        if o.route == crate::route::RouteKind::PingHu {
            let head = if !tenpai.is_empty() {
                format!("已听牌：{}", waits_text)
            } else if best_shanten <= WIN_SHANTEN {
                "已和牌".to_string()
            } else {
                format!("以最快听牌为目标，{} 向听", best_shanten)
            };
            routes.push(Route {
                name: "最快听牌".into(),
                fan_id: None,
                shanten: o.distance,
                ukeire_total: o.ukeire_total,
                expected_fan: (fast_min, fast_max),
                note: format!(
                    "{}；按这条线打的下叫率约 {}%，其余路线都拿它作比较基准",
                    head, o.arrive_pct
                ),
            });
            continue;
        }
        let verdict = if o.route == advice.action {
            format!(
                "建议改做：承诺做成功约 {}%，比按最快向听打每局多赚 {:.1} 分",
                o.arrive_pct, o.edge
            )
        } else if o.route == advice.target {
            format!(
                "该瞄准但别锁死：顺其自然已有 {}% 出现率，为它锁死牌型每局要亏 {:.1} 分",
                o.natural_pct,
                o.edge.abs()
            )
        } else {
            format!(
                "不建议：顺其自然仅 {}%，锁死还要亏 {:.1} 分/局",
                o.natural_pct,
                o.edge.abs()
            )
        };
        routes.push(Route {
            name: format!("做大牌：{}", o.route.label()),
            fan_id: Some(o.route.rule_id().to_string()),
            shanten: o.distance,
            ukeire_total: o.ukeire_total,
            expected_fan: (o.value, o.value),
            note: format!("{}。{}", o.note, verdict),
        });
    }
    routes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::default_ruleset;

    fn hand_of(indices: &[u8]) -> HandView {
        let mut c = TileCounts::default();
        for &i in indices {
            c.add(Tile(i));
        }
        HandView::from_concealed(c)
    }

    #[test]
    fn tenpai_hand_analysis_reports_waits() {
        // 123m 456m 789m 123p 5p
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]);
        let a = analyze(&hand, WinFlags::default(), default_ruleset());
        assert_eq!(a.structural_tiles, 13);
        assert_eq!(a.shanten.best, 0);
        assert_eq!(a.tenpai.len(), 1);
        assert_eq!(a.tenpai[0].tile, Tile(13));
        assert!(a.discard_advice.is_empty());
    }

    #[test]
    fn fourteen_tile_hand_gives_discard_advice() {
        // 123m 456m 789m 12p 55p + 5s（浮牌 5 条应最先打出，打后听 3p）
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 13, 13, 22]);
        let a = analyze(&hand, WinFlags::default(), default_ruleset());
        assert_eq!(a.structural_tiles, 14);
        assert!(!a.discard_advice.is_empty());
        let top = &a.discard_advice[0];
        assert_eq!(top.tile, Tile(22), "应优先打出无关浮牌 5 条");
        assert_eq!(top.shanten_after, 0);
        assert!(top.tenpai.iter().any(|w| w.tile == Tile(11)), "打后应听 3p");
        assert!(top.reasons.iter().any(|r| r.code == "tenpai_after_discard"));
    }

    #[test]
    fn qing_yi_se_potential_detected() {
        // 万子 11 张 + 2 张筒子
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 0, 1, 9, 10]);
        let a = analyze(&hand, WinFlags::default(), default_ruleset());
        let q = a
            .fan_potential
            .iter()
            .find(|p| p.fan_id == "qing_yi_se")
            .expect("应检测到清一色潜力");
        assert!(q.distance >= 0);
        assert!(q.progress > 0.5);
    }

    #[test]
    fn route_list_mentions_each_pattern_once() {
        // 同一手牌里「清一色」只能作为一条路线出现，不能既在清一色行又在别的行的说明里重复推荐
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 1, 9]);
        let a = analyze(&hand, WinFlags::default(), default_ruleset());
        assert_eq!(a.routes[0].name, "最快听牌");
        let rows = a
            .routes
            .iter()
            .filter(|r| r.name.contains("清一色"))
            .count();
        assert_eq!(rows, 1, "{:?}", a.routes.iter().map(|r| &r.name).collect::<Vec<_>>());
        let notes = a
            .routes
            .iter()
            .filter(|r| r.note.contains("清一色"))
            .count();
        assert!(notes <= 1, "{:?}", a.routes.iter().map(|r| &r.note).collect::<Vec<_>>());
        // 路线名不得重复（面板按 name 作 key）
        let mut names: Vec<&str> = a.routes.iter().map(|r| r.name.as_str()).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "{:?}", a.routes);
    }

    #[test]
    fn seven_pairs_potential_detected() {
        // 5 对 + 3 单张
        let hand = hand_of(&[0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 9, 10, 11]);
        let a = analyze(&hand, WinFlags::default(), default_ruleset());
        assert!(a.fan_potential.iter().any(|p| p.fan_id == "qi_dui"));
    }

    #[test]
    fn chicken_advice_counts_chickens() {
        // 含 1 条(18) 两张与 8 筒(16) 一张
        let hand = hand_of(&[18, 18, 16, 0, 1, 2, 3, 4, 5, 6, 7, 8, 13]);
        let a = analyze(&hand, WinFlags::default(), default_ruleset());
        assert_eq!(a.chicken.yaoji_count, 2);
        assert_eq!(a.chicken.wuguji_count, 1);
        assert_eq!(a.chicken.potential_fan, 2 * 1 + 2);
    }

    #[test]
    fn winning_hand_is_flagged() {
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13]);
        let a = analyze(&hand, WinFlags::default(), default_ruleset());
        assert!(a.winning);
        assert_eq!(a.shanten.best, WIN_SHANTEN);
        assert!(a.discard_advice.is_empty());
    }

    #[test]
    fn risk_context_prefers_safer_tile_at_same_shanten() {
        // 四组面子 + 二条 / 八条 两张浮牌：向听与进张完全相同，只能靠危险度区分
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 19, 25]);
        let plain = analyze(&hand, WinFlags::default(), default_ruleset());
        assert_eq!(plain.discard_advice[0].tile, Tile(19));
        assert!(plain
            .discard_advice
            .iter()
            .all(|c| c.danger.is_none()));

        let mut risk = RiskContext::default();
        risk.danger[19] = 90;
        risk.notes[19] = vec!["下家很可能已听牌，条子生张".to_string()];
        let with_risk = analyze_with_risk(
            &hand,
            WinFlags::default(),
            default_ruleset(),
            &hand.visible_counts(),
            Some(&risk),
        );
        let top = &with_risk.discard_advice[0];
        assert_eq!(top.tile, Tile(25), "高危险度的二条应被降到后面");
        assert_eq!(top.shanten_after, plain.discard_advice[0].shanten_after);
        assert!(top
            .reasons
            .iter()
            .any(|r| r.code == "safe" && r.text.contains("危险度")));
        let risky = with_risk
            .discard_advice
            .iter()
            .find(|c| c.tile == Tile(19))
            .unwrap();
        assert!(risky
            .reasons
            .iter()
            .any(|r| r.code == "danger" && r.text.contains("下家很可能已听牌")));
    }

    #[test]
    fn breaking_compound_shape_is_noted_and_penalized() {
        // 123m 456m 789m + 5p + 2345s（14 张）：打 2s/5s 只是切端张成顺子，打 3s/4s 才真的拆形
        let hand = hand_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 19, 20, 21, 22]);
        let a = analyze(&hand, WinFlags::default(), default_ruleset());
        let broken = a
            .discard_advice
            .iter()
            .find(|c| c.tile == Tile(20))
            .expect("应有打三条的候选");
        assert!(broken
            .reasons
            .iter()
            .any(|r| r.code == "shape_break" && r.text.contains("四连形")));
        let kept = a
            .discard_advice
            .iter()
            .find(|c| c.tile == Tile(19))
            .expect("应有打二条的候选");
        assert!(
            !kept.reasons.iter().any(|r| r.code == "shape_break"),
            "切端张成顺子不算拆形"
        );
        assert!(kept.ev > broken.ev, "拆形的评分应更低");
        // 五筒是纯浮牌：打它既最快（单钓 2s/5s 共 6 张）又不拆形，应排第一
        assert_eq!(a.discard_advice[0].tile, Tile(13));
        let tail = a
            .discard_advice
            .iter()
            .find(|c| c.tile == Tile(22))
            .expect("应有打五条的候选");
        assert!(!tail.reasons.iter().any(|r| r.code == "shape_break"));
    }

    #[test]
    fn random_deal_analysis_is_stable() {
        // 200 局随机发牌：分析不得 panic，且满足基本不变量
        let rules = default_ruleset();
        for seed in 0..200u64 {
            let dealt = crate::wall::deal(seed);
            let mut counts = TileCounts::default();
            for &t in &dealt.hands[0] {
                counts.add(t);
            }
            let hand = HandView::from_concealed(counts);
            let a = analyze(&hand, WinFlags::default(), rules);
            assert!(a.shanten.best >= WIN_SHANTEN);
            if a.structural_tiles == 14 && !a.winning {
                assert!(!a.discard_advice.is_empty(), "seed={seed} 14 张应给出弃牌建议");
                let best = a.discard_advice[0].shanten_after;
                assert_eq!(best, a.discard_advice.iter().map(|c| c.shanten_after).min().unwrap());
                // 排序按 ev 降序
                for w in a.discard_advice.windows(2) {
                    assert!(w[0].ev >= w[1].ev, "seed={seed} 弃牌建议未按评分降序");
                }
            }
            if !a.routes.is_empty() {
                assert_eq!(a.routes[0].name, "最快听牌");
            }
        }
    }

    #[test]
    fn lookahead_exposes_improvement_and_breaks_ukeire_ties() {
        // 14 张 2 向听手牌：一万与九筒向听、进张相同，靠一层前瞻 + 改良牌区分
        let rules = default_ruleset();
        let tiles = [
            Tile::from_suited(0, 1),
            Tile::from_suited(0, 5),
            Tile::from_suited(0, 7),
            Tile::from_suited(1, 3),
            Tile::from_suited(1, 4),
            Tile::from_suited(1, 8),
            Tile::from_suited(1, 8),
            Tile::from_suited(1, 9),
            Tile::from_suited(2, 1),
            Tile::from_suited(2, 6),
            Tile::from_suited(2, 7),
            Tile::from_suited(2, 8),
            Tile::from_suited(2, 8),
            Tile::from_suited(2, 9),
        ];
        let hand = HandView::from_concealed(TileCounts::of(&tiles));
        let a = analyze(&hand, WinFlags::default(), rules);
        let top = a.discard_advice.first().expect("应给出弃牌建议");
        assert!(top.shanten_after >= 1);
        assert!(!top.improvement.is_empty());
        assert!(
            top.reasons.iter().any(|r| r.code == "improvement"),
            "推荐牌应说明改良牌: {:?}",
            top.reasons
        );
        // 同向听同进张的候选里，前瞻增量应能区分优劣
        let tied: Vec<_> = a
            .discard_advice
            .iter()
            .filter(|c| c.shanten_after == top.shanten_after && c.ukeire.total == top.ukeire.total)
            .collect();
        assert!(tied.len() >= 2);
        assert!(tied
            .iter()
            .all(|c| c.lookahead_bonus >= -6.0 && c.lookahead_bonus <= 6.0));
    }
}
