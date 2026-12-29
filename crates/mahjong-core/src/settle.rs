//! 局末结算：牌型分 / 豆分 / 鸡分 / 包鸡 / 责任鸡 / 冲锋鸡 / 全烧 / 查叫 / 连庄。
//!
//! 采用显式流水账（`SettleLine`）模型：每一笔转移都记录 `from -> to` 与番数、金额、说明，
//! `net` 由流水汇总得出，恒满足 `sum(net) == 0`，便于 UI 逐项展示与测试校验。

use serde::{Deserialize, Serialize};

use crate::fan::{score_win, ScoreSheet, WinFlags};
use crate::hand::MeldKind;
use crate::rules::RuleConfig;
use crate::state::{build_win_flags, is_tenpai_player, PlayerState, Seat, TableState};
use crate::tenpai;
use crate::tile::{Tile, TileCounts, KIND_COUNT, YAO_JI, WU_GU_JI};

/// 一笔结算流水。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleLine {
    pub id: String,
    pub label: String,
    pub detail: String,
    /// "fan" | "gang" | "chicken" | "chajiao" | "penalty"
    pub kind: String,
    pub fan: u32,
    /// 付款方（None 表示仅说明性记录）
    pub from: Option<Seat>,
    /// 收款方
    pub to: Seat,
    /// 实际分值（正数表示 from 付给 to）
    pub amount: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Win {
        winner: Seat,
        self_draw: bool,
        rob_kong: bool,
        from: Option<Seat>,
        win_tile: Tile,
    },
    Draw,
}

/// 一局结算结果。
#[derive(Clone, Debug)]
pub struct Settlement {
    pub outcome: Outcome,
    pub winner: Option<Seat>,
    pub win_tile: Option<Tile>,
    /// 和牌者的算番单（点胡 / 自摸口径与和牌方式一致）
    pub fan_sheet: Option<ScoreSheet>,
    pub lines: Vec<SettleLine>,
    pub net: [i64; 4],
    pub gang_points: i64,
    pub chicken_points: i64,
    pub ting: [bool; 4],
    pub next_dealer: Seat,
    pub next_lian_zhuang: u8,
    pub indicator: Option<Tile>,
    pub chicken_tile: Option<Tile>,
    pub gold_yaoji: bool,
    pub gold_wuguji: bool,
    /// 是否按查叫结算
    pub chajiao: bool,
}

/// 和牌结算输入（由状态机在终局时构造）。
#[derive(Clone, Debug)]
pub struct WinInput {
    pub winner: Seat,
    pub win_tile: Tile,
    /// 点胡 / 抢杠的来源玩家；自摸为 None
    pub from: Option<Seat>,
    pub self_draw: bool,
    pub rob_kong: bool,
    pub after_kong: bool,
}

/// 和牌结算入口。
pub fn settle_win(state: &mut TableState, rules: &RuleConfig, input: &WinInput) -> Settlement {
    let winner = input.winner;
    state.winning_tile = Some(input.win_tile);
    let flags = build_win_flags(
        state,
        winner,
        input.self_draw,
        input.from,
        input.after_kong,
        input.rob_kong,
    );
    let hand = state.player(winner).hand_view();
    let sheet = score_win(&hand, input.win_tile, flags, rules).expect("和牌手牌必须可算番");

    // 翻牌鸡 / 金鸡（胡牌后翻开牌墙顶指示牌）
    let (indicator, chicken_tile, gold_yaoji, gold_wuguji) = reveal_chicken(state, rules);
    state.chickens.indicator = indicator;
    state.chickens.chicken_tile = chicken_tile;
    state.chickens.gold_yaoji = gold_yaoji;
    state.chickens.gold_wuguji = gold_wuguji;

    let mut ting = [false; 4];
    for s in 0..4 {
        let seat = Seat(s as u8);
        ting[s] = seat == winner || is_tenpai_player(state, rules, seat);
    }

    let base = rules.settlement.base;
    let mut lines: Vec<SettleLine> = Vec::new();

    // 1) 牌型分
    let total_fan = sheet.fan_total as i64;
    let summary = fan_summary(&sheet);
    if input.self_draw {
        let amount = total_fan * rules.settlement.self_draw_multiplier * base;
        for s in 0..4 {
            let q = Seat(s as u8);
            if q == winner {
                continue;
            }
            lines.push(SettleLine {
                id: "fan".into(),
                label: format!("自摸 {} 番 ×{}", sheet.fan_total, rules.settlement.self_draw_multiplier),
                detail: summary.clone(),
                kind: "fan".into(),
                fan: sheet.fan_total,
                from: Some(q),
                to: winner,
                amount,
            });
        }
    } else if input.rob_kong {
        let from = input.from.expect("抢杠胡必须有被抢者");
        lines.push(SettleLine {
            id: "fan".into(),
            label: format!("抢杠胡 {} 番（包三家）", sheet.fan_total),
            detail: summary.clone(),
            kind: "fan".into(),
            fan: sheet.fan_total,
            from: Some(from),
            to: winner,
            amount: total_fan * base * 3,
        });
    } else {
        let from = input.from.expect("点胡必须有放炮者");
        lines.push(SettleLine {
            id: "fan".into(),
            label: format!("点胡 {} 番", sheet.fan_total),
            detail: summary.clone(),
            kind: "fan".into(),
            fan: sheet.fan_total,
            from: Some(from),
            to: winner,
            amount: total_fan * base,
        });
    }

    // 2) 豆分（仅听牌 / 和牌玩家结算）
    add_gang_lines(state, rules, &ting, &mut lines);

    // 3) 鸡分（常鸡 / 翻牌鸡 / 金鸡 / 冲锋鸡 / 责任鸡 / 包鸡）
    add_chicken_lines(
        state,
        rules,
        &ting,
        gold_yaoji,
        gold_wuguji,
        chicken_tile,
        &mut lines,
    );

    // 4) 被杀报：报听玩家被他人和牌，额外赔给胡牌者
    let bao_ting_fan = rules.fan_value("bao_ting");
    if bao_ting_fan > 0 {
        for s in 0..4 {
            let ds = Seat(s as u8);
            if ds != winner && state.player(ds).declared_ting {
                lines.push(SettleLine {
                    id: "sha_bao".into(),
                    label: format!("被杀报 +{} 番", bao_ting_fan),
                    detail: "报听玩家被他人和牌，额外赔给胡牌者".into(),
                    kind: "penalty".into(),
                    fan: bao_ting_fan,
                    from: Some(ds),
                    to: winner,
                    amount: bao_ting_fan as i64 * base,
                });
            }
        }
    }

    // 5) 全烧：杠上炮点炮者 / 抢杠胡被抢者，鸡分与豆分全部作废
    let burn = if input.rob_kong || (input.after_kong && !input.self_draw) {
        input.from
    } else {
        None
    };
    apply_burn(&mut lines, burn);

    let (net, gang_points, chicken_points) = summarize_lines(&lines);

    let next_dealer = if winner == state.dealer {
        state.dealer
    } else {
        winner
    };
    let next_lian_zhuang = if winner == state.dealer {
        state.lian_zhuang + 1
    } else {
        0
    };

    let settlement = Settlement {
        outcome: Outcome::Win {
            winner,
            self_draw: input.self_draw,
            rob_kong: input.rob_kong,
            from: input.from,
            win_tile: input.win_tile,
        },
        winner: Some(winner),
        win_tile: Some(input.win_tile),
        fan_sheet: Some(sheet),
        lines,
        net,
        gang_points,
        chicken_points,
        ting,
        next_dealer,
        next_lian_zhuang,
        indicator,
        chicken_tile,
        gold_yaoji,
        gold_wuguji,
        chajiao: false,
    };
    state.phase = crate::state::Phase::Settled;
    state.settlement = Some(settlement.clone());
    settlement
}

/// 流局（牌墙耗尽）结算：查叫 / 包鸡 / 听牌者豆分。
pub fn settle_draw(state: &mut TableState, rules: &RuleConfig) -> Settlement {
    let mut ting = [false; 4];
    for s in 0..4 {
        ting[s] = is_tenpai_player(state, rules, Seat(s as u8));
    }
    let any_ting = ting.iter().any(|&t| t);
    let all_ting = ting.iter().all(|&t| t);

    let base = rules.settlement.base;
    let mut lines: Vec<SettleLine> = Vec::new();
    let mut chajiao = false;

    if any_ting && !all_ting {
        chajiao = true;
        // 未听者向每个听牌者赔付其"听牌型番值"
        for p in 0..4 {
            if !ting[p] {
                continue;
            }
            let p_seat = Seat(p as u8);
            let fan_val = max_wait_fan(state, rules, p_seat);
            for q in 0..4 {
                if q == p || ting[q] {
                    continue;
                }
                lines.push(SettleLine {
                    id: "chajiao".into(),
                    label: format!("查叫赔付 {} 番", fan_val),
                    detail: format!(
                        "{} 未听牌，向听牌玩家 {} 赔付其听牌型 {} 番",
                        Seat(q as u8),
                        p_seat,
                        fan_val
                    ),
                    kind: "chajiao".into(),
                    fan: fan_val,
                    from: Some(Seat(q as u8)),
                    to: p_seat,
                    amount: fan_val as i64 * base,
                });
            }
        }
        add_gang_lines(state, rules, &ting, &mut lines);
        add_chicken_lines(state, rules, &ting, false, false, None, &mut lines);
    }
    // 四人全听或全未听 → 平局：不产生任何流水，庄家连庄

    let (net, gang_points, chicken_points) = summarize_lines(&lines);

    let settlement = Settlement {
        outcome: Outcome::Draw,
        winner: None,
        win_tile: None,
        fan_sheet: None,
        lines,
        net,
        gang_points,
        chicken_points,
        ting,
        next_dealer: state.dealer,
        next_lian_zhuang: state.lian_zhuang + 1,
        indicator: None,
        chicken_tile: None,
        gold_yaoji: false,
        gold_wuguji: false,
        chajiao,
    };
    state.phase = crate::state::Phase::Settled;
    state.settlement = Some(settlement.clone());
    settlement
}

fn fan_summary(sheet: &ScoreSheet) -> String {
    sheet
        .lines
        .iter()
        .map(|l| format!("{}+{}", l.label, l.value))
        .collect::<Vec<_>>()
        .join("、")
}

fn reveal_chicken(
    state: &TableState,
    rules: &RuleConfig,
) -> (Option<Tile>, Option<Tile>, bool, bool) {
    if !rules.chicken.reveal_after_win {
        return (
            state.chickens.indicator,
            state.chickens.chicken_tile,
            state.chickens.gold_yaoji,
            state.chickens.gold_wuguji,
        );
    }
    let indicator = if state.wall_head < state.wall.len() {
        Some(state.wall[state.wall_head])
    } else {
        state.wall.last().copied()
    };
    let Some(ind) = indicator else {
        return (None, None, false, false);
    };
    let suit = ind.suit_index();
    let next_rank = if ind.rank() == 9 { 1 } else { ind.rank() + 1 };
    let chicken_tile = Tile::from_suited(suit, next_rank);
    (
        Some(ind),
        Some(chicken_tile),
        chicken_tile == YAO_JI,
        chicken_tile == WU_GU_JI,
    )
}

fn others(seat: Seat) -> Vec<Seat> {
    (0..4u8)
        .map(Seat)
        .filter(|&s| s != seat)
        .collect()
}

fn add_gang_lines(
    state: &TableState,
    rules: &RuleConfig,
    ting: &[bool; 4],
    lines: &mut Vec<SettleLine>,
) {
    let base = rules.settlement.base;
    for gr in &state.gangs {
        if rules.gang.valid_only_when_ting && !ting[gr.seat.index()] {
            continue;
        }
        let (mult, id, label, payers): (u32, &str, &str, Vec<Seat>) = match gr.kind {
            crate::state::GangKind::Ming => (
                rules.gang.dian_dou,
                "dian_dou",
                "点豆",
                gr.from.into_iter().collect(),
            ),
            crate::state::GangKind::An => (
                rules.gang.men_dou,
                "men_dou",
                "闷豆",
                others(gr.seat),
            ),
            crate::state::GangKind::Bu => (
                rules.gang.zhuanwan_dou,
                "zhuanwan_dou",
                "转弯豆",
                others(gr.seat),
            ),
        };
        if mult == 0 {
            continue;
        }
        for q in payers {
            lines.push(SettleLine {
                id: id.into(),
                label: format!("{} {} 番", label, mult),
                detail: format!(
                    "{} {}（{}）",
                    match gr.kind {
                        crate::state::GangKind::Ming => "点杠",
                        crate::state::GangKind::An => "暗杠",
                        crate::state::GangKind::Bu => "补杠",
                    },
                    gr.tile.label(),
                    if gr.kind == crate::state::GangKind::Ming {
                        "放杠者付"
                    } else {
                        "其他三家各付"
                    }
                ),
                kind: "gang".into(),
                fan: mult,
                from: Some(q),
                to: gr.seat,
                amount: mult as i64 * base,
            });
        }
    }
}

fn chicken_fan(
    tile: Tile,
    rules: &RuleConfig,
    gold_yaoji: bool,
    gold_wuguji: bool,
    revealed: Option<Tile>,
) -> u32 {
    let cfg = &rules.chicken;
    if tile == YAO_JI {
        return if gold_yaoji {
            cfg.gold_yaoji_fan
        } else {
            cfg.yaoji_fan
        };
    }
    if tile == WU_GU_JI {
        return if gold_wuguji {
            cfg.gold_wuguji_fan
        } else {
            cfg.wuguji_fan
        };
    }
    if revealed == Some(tile) {
        return cfg.next_tile_fan;
    }
    0
}

fn held_counts(player: &PlayerState) -> TileCounts {
    let mut counts = player.hand;
    for meld in &player.melds {
        for t in meld.tiles() {
            counts.add(t);
        }
    }
    counts
}

fn exposed_counts(player: &PlayerState) -> TileCounts {
    let mut counts = TileCounts::default();
    for d in &player.discards {
        counts.add(d.tile);
    }
    for meld in &player.melds {
        for t in meld.tiles() {
            counts.add(t);
        }
    }
    counts
}

#[allow(clippy::too_many_arguments)]
fn add_chicken_lines(
    state: &TableState,
    rules: &RuleConfig,
    ting: &[bool; 4],
    gold_yaoji: bool,
    gold_wuguji: bool,
    revealed: Option<Tile>,
    lines: &mut Vec<SettleLine>,
) {
    let base = rules.settlement.base;
    let cfg = &rules.chicken;

    // 听牌玩家（requires_ting=false 时全员）持有鸡牌，向其他三家收取
    let mut collect = [true; 4];
    if cfg.requires_ting {
        collect = *ting;
    }

    for p in 0..4 {
        if !collect[p] {
            continue;
        }
        let p_seat = Seat(p as u8);
        let counts = held_counts(state.player(p_seat));
        let mut total = 0u32;
        let mut parts: Vec<String> = Vec::new();
        for kind in 0..KIND_COUNT as u8 {
            let t = Tile(kind);
            let c = counts.count(t);
            if c == 0 {
                continue;
            }
            let v = chicken_fan(t, rules, gold_yaoji, gold_wuguji, revealed);
            if v > 0 {
                total += c as u32 * v;
                parts.push(format!("{}×{}({}番)", t.label(), c, v));
            }
        }
        if total > 0 {
            let detail = parts.join("、");
            for q in others(p_seat) {
                lines.push(SettleLine {
                    id: "chicken_hold".into(),
                    label: format!("持有鸡牌 {} 番", total),
                    detail: detail.clone(),
                    kind: "chicken".into(),
                    fan: total,
                    from: Some(q),
                    to: p_seat,
                    amount: total as i64 * base,
                });
            }
        }
        // 冲锋鸡：本局首张打出的幺鸡/乌骨鸡未被碰杠，打出者计额外番
        if state.chickens.first_yaoji_discard == Some(p_seat)
            && state.chickens.yaoji_called_by.is_none()
            && cfg.chongfeng_yaoji > 0
        {
            for q in others(p_seat) {
                lines.push(SettleLine {
                    id: "chongfeng_yaoji".into(),
                    label: format!("冲锋鸡（幺鸡）+{} 番", cfg.chongfeng_yaoji),
                    detail: "本局首张打出的幺鸡未被碰/杠，打出者计冲锋鸡".into(),
                    kind: "chicken".into(),
                    fan: cfg.chongfeng_yaoji,
                    from: Some(q),
                    to: p_seat,
                    amount: cfg.chongfeng_yaoji as i64 * base,
                });
            }
        }
        if state.chickens.first_wuguji_discard == Some(p_seat)
            && state.chickens.wuguji_called_by.is_none()
            && cfg.chongfeng_wuguji > 0
        {
            for q in others(p_seat) {
                lines.push(SettleLine {
                    id: "chongfeng_wuguji".into(),
                    label: format!("冲锋鸡（乌骨鸡）+{} 番", cfg.chongfeng_wuguji),
                    detail: "本局首张打出的乌骨鸡未被碰/杠，打出者计冲锋鸡".into(),
                    kind: "chicken".into(),
                    fan: cfg.chongfeng_wuguji,
                    from: Some(q),
                    to: p_seat,
                    amount: cfg.chongfeng_wuguji as i64 * base,
                });
            }
        }
    }

    // 责任鸡：首张幺鸡 / 乌骨鸡被碰或杠走，打出者赔碰/杠者
    if let (Some(d), Some(c)) = (
        state.chickens.first_yaoji_discard,
        state.chickens.yaoji_called_by,
    ) {
        if d != c && cfg.zeren_yaoji > 0 {
            lines.push(SettleLine {
                id: "zeren_yaoji".into(),
                label: format!("责任鸡（幺鸡）{} 番", cfg.zeren_yaoji),
                detail: format!("{} 打出的首张幺鸡被 {} 碰/杠，转责任鸡", d, c),
                kind: "chicken".into(),
                fan: cfg.zeren_yaoji,
                from: Some(d),
                to: c,
                amount: cfg.zeren_yaoji as i64 * base,
            });
        }
    }
    if let (Some(d), Some(c)) = (
        state.chickens.first_wuguji_discard,
        state.chickens.wuguji_called_by,
    ) {
        if d != c && cfg.zeren_wuguji > 0 {
            lines.push(SettleLine {
                id: "zeren_wuguji".into(),
                label: format!("责任鸡（乌骨鸡）{} 番", cfg.zeren_wuguji),
                detail: format!("{} 打出的首张乌骨鸡被 {} 碰/杠，转责任鸡", d, c),
                kind: "chicken".into(),
                fan: cfg.zeren_wuguji,
                from: Some(d),
                to: c,
                amount: cfg.zeren_wuguji as i64 * base,
            });
        }
    }

    // 包鸡：未听牌玩家已亮出（打出/碰/杠）的幺鸡、乌骨鸡赔给听牌玩家
    if cfg.baoji && cfg.requires_ting {
        for q in 0..4 {
            if ting[q] {
                continue;
            }
            let q_seat = Seat(q as u8);
            let exposed = exposed_counts(state.player(q_seat));
            let mut total = 0u32;
            let mut parts: Vec<String> = Vec::new();
            for t in [YAO_JI, WU_GU_JI] {
                let c = exposed.count(t);
                if c == 0 {
                    continue;
                }
                let v = chicken_fan(t, rules, gold_yaoji, gold_wuguji, revealed);
                if v > 0 {
                    total += c as u32 * v;
                    parts.push(format!("{}×{}({}番)", t.label(), c, v));
                }
            }
            if total == 0 {
                continue;
            }
            let detail = format!("未听牌，已亮出 {}", parts.join("、"));
            for p in 0..4 {
                if !ting[p] {
                    continue;
                }
                lines.push(SettleLine {
                    id: "baoji".into(),
                    label: format!("包鸡 {} 番", total),
                    detail: detail.clone(),
                    kind: "chicken".into(),
                    fan: total,
                    from: Some(q_seat),
                    to: Seat(p as u8),
                    amount: total as i64 * base,
                });
            }
        }
    }
}

fn apply_burn(lines: &mut Vec<SettleLine>, burn: Option<Seat>) {
    let Some(b) = burn else {
        return;
    };
    let before = lines.len();
    lines.retain(|l| !(l.to == b && (l.kind == "gang" || l.kind == "chicken")));
    if lines.len() != before {
        lines.push(SettleLine {
            id: "quanshao".into(),
            label: "鸡 / 豆全烧".into(),
            detail: "杠上炮 / 抢杠胡：该玩家鸡分与豆分全部作废".into(),
            kind: "penalty".into(),
            fan: 0,
            from: None,
            to: b,
            amount: 0,
        });
    }
}

fn summarize_lines(lines: &[SettleLine]) -> ([i64; 4], i64, i64) {
    let mut net = [0i64; 4];
    let mut gang_points = 0i64;
    let mut chicken_points = 0i64;
    for l in lines {
        if let Some(f) = l.from {
            net[f.index()] -= l.amount;
        }
        net[l.to.index()] += l.amount;
        if l.kind == "gang" {
            gang_points += l.amount;
        } else if l.kind == "chicken" {
            chicken_points += l.amount;
        }
    }
    (net, gang_points, chicken_points)
}

fn max_wait_fan(state: &TableState, rules: &RuleConfig, seat: Seat) -> u32 {
    let p = state.player(seat);
    let hand = p.hand_view();
    let flags = WinFlags {
        has_pass: p.has_pass,
        declared_ting: p.declared_ting,
        ..Default::default()
    };
    let visible = hand.visible_counts();
    tenpai::waits(&hand, &visible, flags, rules)
        .iter()
        .map(|w| w.by_discard.fan_total)
        .max()
        .unwrap_or(1)
}

/// 供 UI 展示的副露中文名。
pub fn meld_kind_label(kind: MeldKind) -> &'static str {
    match kind {
        MeldKind::Peng => "碰",
        MeldKind::GangMing => "点杠",
        MeldKind::GangAn => "暗杠",
        MeldKind::GangBu => "补杠",
    }
}
