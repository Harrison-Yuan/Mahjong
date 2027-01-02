//! 番型检测、互斥取高与计分（胡牌门槛）。
//!
//! 设计原则：
//! - 检测器只产出"命中了哪些番"（原始命中集合），由规则配置的 `excludes` 驱动冲突消解；
//! - 主番冲突用回溯求最大权独立集（冲突图稀疏，命中数少）；
//! - 附加番直接叠加；门槛判断区分点胡 / 自摸，并给出可解释原因。

use serde::{Deserialize, Serialize};

use crate::decompose::{decompose_all, Decomposition, HandForm};
use crate::hand::HandView;
use crate::rules::{FanConfig, RuleConfig};
use crate::tile::{Tile, TileCounts, KIND_COUNT, SUITED_KINDS};

/// 和牌时的上下文标记。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WinFlags {
    /// 自摸
    pub self_draw: bool,
    /// 杠上（自摸=杠上开花；点胡=杠上炮）
    pub after_kong: bool,
    /// 抢杠胡
    pub rob_kong: bool,
    /// 已报听
    pub declared_ting: bool,
    /// 有通行证（任意杠 / 憨包豆）
    pub has_pass: bool,
    /// 天胡（庄家起手即和）
    pub heavenly: bool,
    /// 地胡（闲家首巡自摸 / 胡庄家首张）
    pub earthly: bool,
    /// 海底捞月（自摸牌墙最后一张）
    pub haidi: bool,
    /// 河底捞鱼（点胡牌墙最后一张的弃牌）
    pub hedi: bool,
    /// 连庄数（每连一庄 +1 番）
    pub lian_zhuang: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoreLineKind {
    MainFan,
    Additive,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreLine {
    pub id: String,
    pub label: String,
    pub value: u32,
    pub kind: ScoreLineKind,
    pub detail: String,
}

/// 一手和牌的算番结果（可解释）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreSheet {
    pub lines: Vec<ScoreLine>,
    /// 当前展示口径（`flags.self_draw` 对应模式）的总番数
    pub fan_total: u32,
    /// 主番合计（不含附加番）
    pub main_fan_total: u32,
    /// 和牌形态："standard" | "seven_pairs"
    pub form: String,
    /// 该番型是否满足点胡门槛（无豆时需 ≥5 番）
    pub can_win_by_discard: bool,
    /// 该番型是否满足自摸门槛
    pub can_win_by_self_draw: bool,
    /// 点胡不可行的原因（可行时为 None）
    pub gate_reason: Option<String>,
}

/// 对一手和牌算番。若手牌不是和牌（无任何拆解）返回 None。
///
/// `hand.concealed` 必须包含 `win_tile`（和牌张已在手中）。
pub fn score_win(
    hand: &HandView,
    win_tile: Tile,
    flags: WinFlags,
    rules: &RuleConfig,
) -> Option<ScoreSheet> {
    let decomps = decompose_all(hand);
    if decomps.is_empty() {
        return None;
    }
    if hand.concealed.count(win_tile) == 0 {
        return None;
    }
    let mut pre_counts = hand.concealed;
    pre_counts.remove(win_tile);

    // 逐个拆解求主番最优集合，跨拆解取最高
    // 比较键：(主番合计, 主番数量越少越好, 单番最大值, 形态)
    // 同番数时优先七对形态（龙七对 / 清龙背 优先于同番的地龙拆法）
    let mut best: Option<(u32, usize, u32, bool, Vec<&FanConfig>, &'static str)> = None;
    for decomp in &decomps {
        let hit_ids = main_fan_hits(decomp, hand, win_tile, &pre_counts, flags);
        let hits: Vec<&FanConfig> = hit_ids
            .iter()
            .filter_map(|id| rules.main_fan(id))
            .collect();
        let chosen = resolve_main_fans(&hits, rules);
        let total: u32 = chosen.iter().map(|f| f.value).sum();
        let max_single = chosen.iter().map(|f| f.value).max().unwrap_or(0);
        let is_seven_pairs = decomp.is_seven_pairs();
        let key = (
            total,
            std::cmp::Reverse(chosen.len()),
            max_single,
            is_seven_pairs,
        );
        let is_better = match &best {
            None => true,
            Some((best_total, best_count, best_max, best_seven, _, _)) => {
                key > (
                    *best_total,
                    std::cmp::Reverse(*best_count),
                    *best_max,
                    *best_seven,
                )
            }
        };
        if is_better {
            best = Some((
                total,
                chosen.len(),
                max_single,
                is_seven_pairs,
                chosen,
                form_label(decomp),
            ));
        }
    }

    let (main_total, _, _, _, main_fans, form) = best?;
    let form = form.to_string();

    let mut lines: Vec<ScoreLine> = main_fans
        .iter()
        .map(|f| ScoreLine {
            id: f.id.clone(),
            label: f.name.clone(),
            value: f.value,
            kind: ScoreLineKind::MainFan,
            detail: f.detail.clone(),
        })
        .collect();

    // 附加番：分别按点胡 / 自摸两种口径计算，用于门槛判断
    let (discard_add, discard_add_total) = additive_lines(rules, flags, false);
    let (self_add, self_add_total) = additive_lines(rules, flags, true);

    let fan_by_discard = main_total + discard_add_total;
    let fan_by_self = main_total + self_add_total;

    let (can_win_by_discard, gate_reason) =
        check_discard_gate(fan_by_discard, flags, rules);
    let can_win_by_self_draw = check_self_draw_gate(fan_by_self, rules);

    let (chosen_add, chosen_total) = if flags.self_draw {
        (self_add, self_add_total)
    } else {
        (discard_add, discard_add_total)
    };
    lines.extend(chosen_add);

    Some(ScoreSheet {
        lines,
        fan_total: main_total + chosen_total,
        main_fan_total: main_total,
        form,
        can_win_by_discard,
        can_win_by_self_draw,
        gate_reason,
    })
}

/// 点胡门槛判断：有通行证/报听/规则未启用限制时任意番型可胡；否则需 ≥ min_fan_by_discard。
pub fn check_discard_gate(
    fan_total: u32,
    flags: WinFlags,
    rules: &RuleConfig,
) -> (bool, Option<String>) {
    let gate = &rules.win_gate;
    let exempt = !gate.pass_required_for_low_fan || flags.has_pass || flags.declared_ting;
    if exempt || fan_total >= gate.min_fan_by_discard {
        (true, None)
    } else {
        let reason = if rules.requires_pass_for_ron() && rules.gang.grants_pass {
            format!(
                "无通行证（豆）时点胡需 ≥{} 番，当前 {} 番，仅可自摸；可做杠获得通行证，或做 ≥{} 番牌型",
                gate.min_fan_by_discard, fan_total, gate.min_fan_by_discard
            )
        } else if rules.requires_pass_for_ron() {
            format!(
                "点胡需 ≥{} 番，当前 {} 番，仅可自摸；请把番数做到 ≥{} 番",
                gate.min_fan_by_discard, fan_total, gate.min_fan_by_discard
            )
        } else {
            format!(
                "点胡需 ≥{} 番，当前 {} 番，仅可自摸",
                gate.min_fan_by_discard, fan_total
            )
        };
        (false, Some(reason))
    }
}

fn check_self_draw_gate(fan_total: u32, rules: &RuleConfig) -> bool {
    fan_total >= rules.win_gate.min_fan_by_self_draw
}

fn fan_index(rules: &RuleConfig, id: &str) -> usize {
    rules
        .fans
        .iter()
        .position(|f| f.id == id)
        .unwrap_or(usize::MAX)
}

fn form_label(d: &Decomposition) -> &'static str {
    match d.form {
        HandForm::Standard => "standard",
        HandForm::SevenPairs { .. } => "seven_pairs",
    }
}

/// 生成附加番明细。`self_draw_mode` 强制按自摸/点胡口径计算。
fn additive_lines(rules: &RuleConfig, flags: WinFlags, self_draw_mode: bool) -> (Vec<ScoreLine>, u32) {
    let mut lines = Vec::new();
    for add in &rules.additives {
        let (hit, value) = match add.id.as_str() {
            "zi_mo" => (self_draw_mode, add.value),
            "gang_shang_hua" => (self_draw_mode && flags.after_kong, add.value),
            "qiang_gang_hu" => (!self_draw_mode && flags.rob_kong, add.value),
            "gang_shang_pao" => (!self_draw_mode && flags.after_kong, add.value),
            "lian_zhuang" => (
                flags.lian_zhuang > 0,
                add.value.saturating_mul(flags.lian_zhuang as u32),
            ),
            "bao_ting" => (flags.declared_ting, add.value),
            "haidi_laoyue" => (self_draw_mode && flags.haidi, add.value),
            "hedi_laoyu" => (!self_draw_mode && flags.hedi, add.value),
            _ => (false, add.value),
        };
        if hit {
            lines.push(ScoreLine {
                id: add.id.clone(),
                label: add.name.clone(),
                value,
                kind: ScoreLineKind::Additive,
                detail: add.detail.clone(),
            });
        }
    }
    let total = lines.iter().map(|l| l.value).sum();
    (lines, total)
}

/// 某一拆解命中的所有主番 id（未做互斥消解）。
fn main_fan_hits(
    decomp: &Decomposition,
    hand: &HandView,
    win_tile: Tile,
    pre_counts: &TileCounts,
    flags: WinFlags,
) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let one_suit = is_all_one_suit(hand);

    match &decomp.form {
        HandForm::SevenPairs { quad_kinds } => {
            ids.push("qi_dui".into());
            if !quad_kinds.is_empty() {
                ids.push("long_qi_dui".into());
            }
            if one_suit {
                ids.push("qing_yi_se".into());
                ids.push("qing_qi_dui".into());
                if !quad_kinds.is_empty() {
                    ids.push("qing_long_qi_dui".into());
                }
            }
        }
        HandForm::Standard => {
            if one_suit {
                ids.push("qing_yi_se".into());
            }
            if decomp.is_all_triplets() {
                ids.push("da_dui_zi".into());
                if one_suit {
                    ids.push("qing_da_dui".into());
                }
            }
            match concealed_quads(hand) {
                0 => {}
                1 => ids.push("di_long".into()),
                2 => ids.push("shuang_di_long".into()),
                _ => ids.push("san_di_long".into()),
            }
            if is_single_wait(decomp, win_tile, pre_counts) {
                ids.push("dan_diao".into());
                if one_suit {
                    ids.push("qing_dan_diao".into());
                }
            }
        }
    }

    if flags.heavenly {
        ids.push("tian_hu".into());
    }
    if flags.earthly {
        ids.push("di_hu".into());
    }

    // 未命中任何主番的标准型 → 平胡
    if ids.is_empty() && matches!(decomp.form, HandForm::Standard) {
        ids.push("ping_hu".into());
    }
    ids
}

/// 暗手中未杠出的四归一（根）数量：某牌种在暗手中恰好 4 张。
/// 杠出的牌已离开暗手，故不计入（杠另按豆分结算）。
fn concealed_quads(hand: &HandView) -> u32 {
    (0..KIND_COUNT as u8)
        .filter(|&k| hand.concealed.count(Tile(k)) == 4)
        .count() as u32
}

/// 单钓将：标准型且和牌张正好组成将牌（和牌前手中该牌仅 1 张）。
fn is_single_wait(decomp: &Decomposition, win_tile: Tile, pre_counts: &TileCounts) -> bool {
    matches!(decomp.form, HandForm::Standard)
        && decomp.pair == Some(win_tile)
        && pre_counts.count(win_tile) == 1
}

/// 全部牌（暗手 + 副露）是否同一花色（不含字牌）。
pub fn is_all_one_suit(hand: &HandView) -> bool {
    let mut suit: Option<u8> = None;
    for kind in 0..SUITED_KINDS as u8 {
        if hand.concealed.count(Tile(kind)) > 0 {
            let s = kind / 9;
            match suit {
                None => suit = Some(s),
                Some(prev) if prev != s => return false,
                _ => {}
            }
        }
    }
    for &c in hand.concealed.0[SUITED_KINDS..].iter() {
        if c > 0 {
            return false;
        }
    }
    for meld in &hand.melds {
        if !meld.tile.is_suited() {
            return false;
        }
        let s = meld.tile.0 / 9;
        match suit {
            None => suit = Some(s),
            Some(prev) if prev != s => return false,
            _ => {}
        }
    }
    suit.is_some()
}

/// 主番冲突消解：回溯求最大权独立集。
///
/// 冲突关系：任一方的 `excludes` 包含另一方即互斥（双向）。
/// 排序比较：总番数高者优先 → 命中主番数量少者优先 → 单番最大值高者优先 → 规则内声明顺序靠前者优先。
fn resolve_main_fans<'a>(hits: &[&'a FanConfig], rules: &RuleConfig) -> Vec<&'a FanConfig> {
    let n = hits.len();
    if n == 0 {
        return Vec::new();
    }
    let mut conflict = vec![0u32; n];
    for i in 0..n {
        for j in 0..n {
            if i == j {
                continue;
            }
            if hits[i].excludes.iter().any(|e| e == &hits[j].id)
                || hits[j].excludes.iter().any(|e| e == &hits[i].id)
            {
                conflict[i] |= 1 << j;
            }
        }
    }

    #[derive(Clone)]
    struct Best {
        mask: u32,
        total: u32,
        count: u32,
        max_single: u32,
        priority_sum: usize,
    }
    impl Best {
        fn better(&self, other: &Best) -> bool {
            (
                self.total,
                other.count,
                self.max_single,
                other.priority_sum,
            ) > (
                other.total,
                self.count,
                other.max_single,
                self.priority_sum,
            )
        }
    }

    let priorities: Vec<usize> = hits.iter().map(|f| fan_index(rules, &f.id)).collect();
    // 按番值降序排序，提高剪枝效率
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        hits[b]
            .value
            .cmp(&hits[a].value)
            .then(priorities[a].cmp(&priorities[b]))
    });

    let mut best = Best {
        mask: 0,
        total: 0,
        count: 0,
        max_single: 0,
        priority_sum: 0,
    };

    fn dfs(
        idx: usize,
        order: &[usize],
        hits: &[&FanConfig],
        conflict: &[u32],
        priorities: &[usize],
        chosen_mask: u32,
        total: u32,
        count: u32,
        max_single: u32,
        priority_sum: usize,
        best: &mut Best,
    ) {
        if idx == order.len() {
            let cand = Best {
                mask: chosen_mask,
                total,
                count,
                max_single,
                priority_sum,
            };
            if cand.better(best) {
                *best = cand;
            }
            return;
        }
        // 上界剪枝
        let remaining: u32 = order[idx..].iter().map(|&i| hits[i].value).sum();
        if total + remaining < best.total {
            return;
        }
        let i = order[idx];
        // 选
        if chosen_mask & conflict[i] == 0 {
            dfs(
                idx + 1,
                order,
                hits,
                conflict,
                priorities,
                chosen_mask | (1 << i),
                total + hits[i].value,
                count + 1,
                max_single.max(hits[i].value),
                priority_sum + priorities[i],
                best,
            );
        }
        // 不选
        dfs(
            idx + 1,
            order,
            hits,
            conflict,
            priorities,
            chosen_mask,
            total,
            count,
            max_single,
            priority_sum,
            best,
        );
    }

    dfs(
        0,
        &order,
        hits,
        &conflict,
        &priorities,
        0,
        0,
        0,
        0,
        0,
        &mut best,
    );

    let mut chosen: Vec<&FanConfig> = Vec::new();
    for i in 0..n {
        if best.mask & (1 << i) != 0 {
            chosen.push(hits[i]);
        }
    }
    // 按规则声明顺序输出，保证稳定
    chosen.sort_by_key(|f| fan_index(rules, &f.id));
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::default_ruleset;
    use crate::tile::Tile;

    fn counts_of(indices: &[u8]) -> TileCounts {
        let mut c = TileCounts::default();
        for &i in indices {
            c.add(Tile(i));
        }
        c
    }

    fn sheet_of(indices: &[u8], win: u8, flags: WinFlags) -> ScoreSheet {
        let hand = HandView::from_concealed(counts_of(indices));
        score_win(&hand, Tile(win), flags, default_ruleset()).expect("应为和牌")
    }

    fn fan_ids(sheet: &ScoreSheet) -> Vec<&str> {
        sheet
            .lines
            .iter()
            .filter(|l| l.kind == ScoreLineKind::MainFan)
            .map(|l| l.id.as_str())
            .collect()
    }

    #[test]
    fn ping_hu_by_discard_is_blocked_without_pass() {
        // 123m 456m 789m 123p 55p，和牌张 1p（补成 123p，非单钓）
        let sheet = sheet_of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13], 9, WinFlags::default());
        assert_eq!(fan_ids(&sheet), vec!["ping_hu"]);
        assert_eq!(sheet.main_fan_total, 1);
        assert!(!sheet.can_win_by_discard);
        assert!(sheet.gate_reason.is_some());
    }

    #[test]
    fn ping_hu_self_draw_is_allowed() {
        let sheet = sheet_of(
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13],
            9,
            WinFlags {
                self_draw: true,
                ..Default::default()
            },
        );
        assert!(sheet.can_win_by_self_draw);
        assert_eq!(sheet.fan_total, 2, "平胡 1 + 自摸 1");
        assert!(fan_ids(&sheet).contains(&"ping_hu"));
    }

    #[test]
    fn ping_hu_with_pass_can_win_by_discard() {
        let sheet = sheet_of(
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13],
            9,
            WinFlags {
                has_pass: true,
                ..Default::default()
            },
        );
        assert!(sheet.can_win_by_discard);
        assert!(sheet.gate_reason.is_none());
    }

    #[test]
    fn qing_qi_dui_prefers_combined_fan() {
        // 清七对：1p1p 2p2p 3p3p 5p5p 6p6p 8p8p 9p9p
        let indices = [
            9, 9, 10, 10, 11, 11, 13, 13, 14, 14, 16, 16, 17, 17,
        ];
        let sheet = sheet_of(&indices, 17, WinFlags::default());
        assert_eq!(fan_ids(&sheet), vec!["qing_qi_dui"], "应取清七对(20)而非清一色+七对(20) 两番");
        assert_eq!(sheet.main_fan_total, 20);
        assert!(sheet.can_win_by_discard);
    }

    #[test]
    fn qing_long_qi_dui_with_quad() {
        // 清龙背：1m×4 + 2m2m 3m3m 4m4m 5m5m 6m6m = 14
        let indices = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5];
        let sheet = sheet_of(&indices, 0, WinFlags::default());
        assert_eq!(fan_ids(&sheet), vec!["qing_long_qi_dui"]);
        assert_eq!(sheet.main_fan_total, 30);
    }

    #[test]
    fn long_qi_dui_without_single_suit() {
        // 龙七对：1m×4 + 2m2m 3m3m 1p1p 2p2p 3p3p
        let indices = [0, 0, 0, 0, 1, 1, 2, 2, 9, 9, 10, 10, 11, 11];
        let sheet = sheet_of(&indices, 0, WinFlags::default());
        let ids = fan_ids(&sheet);
        assert!(ids.contains(&"long_qi_dui"));
        assert_eq!(sheet.main_fan_total, 20);
    }

    #[test]
    fn qing_da_dui_prefers_combined() {
        // 清大对：111m 222m 333m 444m 55m，和牌张 4m 补成刻子（非单钓）
        let indices = [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4];
        let sheet = sheet_of(&indices, 3, WinFlags::default());
        let ids = fan_ids(&sheet);
        assert!(ids.contains(&"qing_da_dui"), "应命中清大对，实际 {:?}", ids);
        assert!(!ids.contains(&"dan_diao"));
        assert_eq!(sheet.main_fan_total, 15);
    }

    #[test]
    fn single_wait_excludes_all_triplets() {
        // 111m 222m 333m 456p + 5s 单钓 5s（非清一色）
        let mut indices = vec![0, 0, 0, 1, 1, 1, 2, 2, 2, 12, 13, 14, 26, 26];
        indices.sort_unstable();
        let sheet = sheet_of(&indices, 26, WinFlags::default());
        let ids = fan_ids(&sheet);
        assert!(ids.contains(&"dan_diao"), "实际 {:?}", ids);
        assert!(!ids.contains(&"da_dui_zi"), "单钓不计大对子");
        assert_eq!(sheet.main_fan_total, 10);
    }

    #[test]
    fn qing_dan_diao() {
        // 清一色单钓：123m 456m 789m 123m? 构造 111m 222m 333m 444m 单钓 5m 已是清大对
        // 改用顺子型清一色单钓：123m 456m 789m 123m(?) 用 123 456 789 123 + 5 单钓 → 111 234 567 89? 简化：
        // 123m 123m 123m 456m + 单钓 7m
        let mut indices = vec![0, 1, 2, 0, 1, 2, 0, 1, 2, 3, 4, 5, 6, 6];
        indices.sort_unstable();
        let sheet = sheet_of(&indices, 6, WinFlags::default());
        let ids = fan_ids(&sheet);
        assert!(ids.contains(&"qing_dan_diao"), "实际 {:?}", ids);
        assert_eq!(sheet.main_fan_total, 20);
    }

    #[test]
    fn all_triplets_is_five_fan_and_can_win_by_discard() {
        // 111m 222m 333m 444p + 5s5s 点胡 5s（非清一色，非单钓？和牌张 5s 与将：pre count = 1 → 单钓！）
        // 所以改用 111m 222m 333m 444p + 55s，和牌张为 4p 的一部分? 用 444p 中的 4p 和牌，将牌是已有的 55s
        let mut indices = vec![0, 0, 0, 1, 1, 1, 2, 2, 2, 21, 21, 21, 22, 22];
        indices.sort_unstable();
        let sheet = sheet_of(&indices, 21, WinFlags::default());
        let ids = fan_ids(&sheet);
        assert!(ids.contains(&"da_dui_zi"), "实际 {:?}", ids);
        assert!(!ids.contains(&"dan_diao"));
        assert_eq!(sheet.main_fan_total, 5);
        assert!(sheet.can_win_by_discard);
    }

    #[test]
    fn heavenly_hand_takes_highest() {
        let indices = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5];
        let sheet = sheet_of(
            &indices,
            0,
            WinFlags {
                self_draw: true,
                heavenly: true,
                ..Default::default()
            },
        );
        assert_eq!(fan_ids(&sheet), vec!["tian_hu"]);
        assert_eq!(sheet.fan_total, 31, "天胡 30 + 自摸 1");
    }

    #[test]
    fn di_long_single_quad() {
        // 1111m 123m 456p 789p 55s，和牌张 3m：1m 四归一，20 番
        let mut indices = vec![0, 0, 0, 0, 1, 2, 12, 13, 14, 15, 16, 17, 22, 22];
        indices.sort_unstable();
        let sheet = sheet_of(&indices, 2, WinFlags::default());
        assert_eq!(fan_ids(&sheet), vec!["di_long"]);
        assert_eq!(sheet.main_fan_total, 20);
    }

    #[test]
    fn di_long_stacks_with_qing_yi_se() {
        // 1111m 123m 456m 789m 99m：地龙 20 + 清一色 10
        let mut indices = vec![0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 8, 8];
        indices.sort_unstable();
        let sheet = sheet_of(&indices, 2, WinFlags::default());
        assert_eq!(fan_ids(&sheet), vec!["di_long", "qing_yi_se"]);
        assert_eq!(sheet.main_fan_total, 30);
    }

    #[test]
    fn shuang_di_long() {
        // 1111m 2222m 3m 456p 99s：两组四归一，双地龙 30
        let mut indices = vec![0, 0, 0, 0, 1, 1, 1, 1, 2, 12, 13, 14, 26, 26];
        indices.sort_unstable();
        let sheet = sheet_of(&indices, 2, WinFlags::default());
        assert_eq!(fan_ids(&sheet), vec!["shuang_di_long"]);
        assert_eq!(sheet.main_fan_total, 30);
    }

    #[test]
    fn san_di_long_beats_qing_long_qi_dui() {
        // 1111m 2222m 3333m 55m：七对拆法为清龙背 30；标准型拆法为三地龙 40 + 清一色 10
        let mut indices = vec![0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4];
        indices.sort_unstable();
        let sheet = sheet_of(&indices, 2, WinFlags::default());
        assert_eq!(fan_ids(&sheet), vec!["san_di_long", "qing_yi_se"]);
        assert_eq!(sheet.main_fan_total, 50);
    }

    #[test]
    fn declared_gang_does_not_count_as_di_long() {
        // 杠出的四张不在暗手，不计地龙（豆分另行结算）
        let concealed = counts_of(&[1, 2, 3, 4, 5, 6, 12, 13, 14, 22, 22]);
        let hand = HandView::new(
            concealed,
            vec![crate::hand::Meld::new(
                crate::hand::MeldKind::GangAn,
                Tile(0),
            )],
        );
        let sheet = score_win(
            &hand,
            Tile(14),
            WinFlags {
                has_pass: true,
                ..Default::default()
            },
            default_ruleset(),
        )
        .expect("应为和牌");
        assert!(
            !fan_ids(&sheet).iter().any(|id| id.ends_with("di_long")),
            "杠出四归一不应计地龙: {:?}",
            fan_ids(&sheet)
        );
    }

    #[test]
    fn kong_related_additives() {
        // 标准平胡 + 杠上开花
        let indices = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13];
        let sheet = sheet_of(
            &indices,
            9,
            WinFlags {
                self_draw: true,
                after_kong: true,
                ..Default::default()
            },
        );
        let ids: Vec<&str> = sheet.lines.iter().map(|l| l.id.as_str()).collect();
        assert!(ids.contains(&"zi_mo"));
        assert!(ids.contains(&"gang_shang_hua"));

        let sheet = sheet_of(
            &indices,
            9,
            WinFlags {
                after_kong: true,
                has_pass: true,
                ..Default::default()
            },
        );
        let ids: Vec<&str> = sheet.lines.iter().map(|l| l.id.as_str()).collect();
        assert!(ids.contains(&"gang_shang_pao"));
        assert!(!ids.contains(&"zi_mo"));

        let sheet = sheet_of(
            &indices,
            9,
            WinFlags {
                rob_kong: true,
                has_pass: true,
                ..Default::default()
            },
        );
        let ids: Vec<&str> = sheet.lines.iter().map(|l| l.id.as_str()).collect();
        assert!(ids.contains(&"qiang_gang_hu"));
    }

    #[test]
    fn declared_ting_allows_ping_hu_discard_win() {
        let indices = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13];
        let sheet = sheet_of(
            &indices,
            9,
            WinFlags {
                declared_ting: true,
                has_pass: false,
                ..Default::default()
            },
        );
        assert!(sheet.can_win_by_discard, "报听可无豆平胡");
        assert_eq!(sheet.fan_total, 11, "平胡 1 + 报听 10");
    }
}
