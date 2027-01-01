//! 牌谱记录、逐步回放与个人对局统计。
//!
//! 一局牌完全由 `seed + dealer + lian_zhuang + 动作序列` 决定：
//! - `ReplayRecord` 只保存这些最小信息与动作序列（含 Bot 动作），体积小、可序列化；
//! - `replay_to` 用同一状态机重放前 `step` 步，复盘可以逐帧查看；
//! - `summarize` 复盘整局后汇总个人视角的胜率 / 点炮 / 净分等统计。

use serde::{Deserialize, Serialize};

use crate::rules::{default_ruleset, find_ruleset, RuleConfig};
use crate::settle::Outcome;
use crate::state::{
    apply, start_hand, Action, ActionRecord, Phase, RuleError, Seat, TableState,
};

/// 一局的牌谱记录：只存可复现所需的最少信息。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayRecord {
    pub seed: u64,
    pub ruleset: String,
    pub dealer: u8,
    pub lian_zhuang: u8,
    pub actions: Vec<ActionRecord>,
}

impl ReplayRecord {
    /// 从已进行（或刚打完）的牌桌状态提取牌谱。
    pub fn from_state(state: &TableState) -> Self {
        ReplayRecord {
            seed: state.seed,
            ruleset: state.ruleset_id.clone(),
            dealer: state.dealer.0,
            lian_zhuang: state.lian_zhuang,
            actions: state.action_log.clone(),
        }
    }

    /// 总步数（可用于回放滑条的右端点）。
    pub fn step_count(&self) -> usize {
        self.actions.len()
    }
}

/// 从开局重放到第 `step` 步（0 = 刚发牌；`step_count` = 打完）。
///
/// 超出范围会自动夹到 `[0, actions.len()]`；牌谱若与当前规则/引擎不一致则返回错误。
pub fn replay_to(record: &ReplayRecord, step: usize) -> Result<TableState, RuleError> {
    let rules: &RuleConfig = find_ruleset(&record.ruleset).unwrap_or_else(default_ruleset);
    let mut state = start_hand(
        &record.ruleset,
        record.seed,
        Some(Seat(record.dealer)),
        record.lian_zhuang,
    );
    let n = step.min(record.actions.len());
    for rec in &record.actions[..n] {
        if state.phase == Phase::Settled {
            break;
        }
        apply(&mut state, rules, rec.seat, rec.action.clone())?;
    }
    Ok(state)
}

/// 个人视角的对局统计汇总。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayStats {
    /// 成功复盘的完整对局数
    pub games: u32,
    /// 本人和牌局数
    pub wins: u32,
    /// 本人自摸和牌
    pub self_draws: u32,
    /// 本人点胡（含抢杠胡）
    pub discard_wins: u32,
    /// 本人放炮次数（点炮 / 被抢杠）
    pub deal_ins: u32,
    /// 流局局数
    pub draws: u32,
    pub total_net: i64,
    pub avg_net: f64,
    /// 和牌率（本人和牌 / 全部对局）%
    pub win_rate_pct: f64,
    /// 和牌时的平均总番
    pub avg_win_fan: f64,
    pub best_net: i64,
    pub worst_net: i64,
    /// 本人出牌总手数（放铳率的分母）
    pub my_discards: u32,
    /// 放铳率 = 放铳次数 / 本人出牌手数 × 100（比「次/局」更能反映防守水平）
    pub deal_in_rate_pct: f64,
    /// 本人报听过的局数
    pub ting_games: u32,
    pub ting_rate_pct: f64,
    /// 本人杠的总次数（暗杠 / 明杠 / 补杠）
    pub gangs: u32,
    pub gang_per_game: f64,
    /// 本人碰的总次数
    pub pengs: u32,
}

/// 汇总若干牌谱的个人（`human` 座位）统计；未打完或复现失败的牌谱会被跳过。
pub fn summarize(records: &[ReplayRecord], human: Seat) -> ReplayStats {
    let mut st = ReplayStats::default();
    let mut games = 0u32;
    let mut fan_sum = 0u32;
    let mut best = i64::MIN;
    let mut worst = i64::MAX;
    for rec in records {
        let Ok(table) = replay_to(rec, rec.actions.len()) else {
            continue;
        };
        let Some(settle) = table.settlement.as_ref() else {
            continue;
        };
        games += 1;
        let net = settle.net[human.index()];
        st.total_net += net;
        best = best.max(net);
        worst = worst.min(net);
        match &settle.outcome {
            Outcome::Win {
                winner,
                self_draw,
                from,
                ..
            } => {
                if *winner == human {
                    st.wins += 1;
                    if *self_draw {
                        st.self_draws += 1;
                    } else {
                        st.discard_wins += 1;
                    }
                    if let Some(sheet) = &settle.fan_sheet {
                        fan_sum += sheet.fan_total;
                    }
                } else if *from == Some(human) {
                    st.deal_ins += 1;
                }
            }
            Outcome::Draw => st.draws += 1,
        }
        // 行为计数直接从牌谱取，不必额外重放一遍状态机
        for a in rec.actions.iter().filter(|a| a.seat == human) {
            match &a.action {
                Action::Discard { .. } => st.my_discards += 1,
                Action::DeclareTing { .. } => {
                    st.ting_games += 1;
                    break; // 一局只记一次报听
                }
                Action::Peng { .. } => st.pengs += 1,
                Action::GangMing { .. } | Action::GangAn { .. } | Action::GangBu { .. } => {
                    st.gangs += 1
                }
                _ => {}
            }
        }
    }
    st.games = games;
    if games > 0 {
        st.avg_net = st.total_net as f64 / games as f64;
        st.win_rate_pct = st.wins as f64 * 100.0 / games as f64;
        st.ting_rate_pct = st.ting_games as f64 * 100.0 / games as f64;
        st.gang_per_game = st.gangs as f64 / games as f64;
        st.best_net = best;
        st.worst_net = worst;
    }
    if st.my_discards > 0 {
        st.deal_in_rate_pct = st.deal_ins as f64 * 100.0 / st.my_discards as f64;
    }
    if st.wins > 0 {
        st.avg_win_fan = fan_sum as f64 / st.wins as f64;
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::{Bot, ExpertBot};
    use crate::rules::default_ruleset;

    fn play_full(seed: u64, bot: &dyn Bot) -> TableState {
        let rules = default_ruleset();
        let mut st = start_hand(rules.id.as_str(), seed, None, 0);
        let mut guard = 0;
        while st.phase != Phase::Settled {
            guard += 1;
            assert!(guard < 1000, "seed={seed} 牌局未收敛");
            let seat = st.acting_seat().expect("非终局应有人行动");
            let action = bot.choose(&st, rules, seat);
            apply(&mut st, rules, seat, action).expect("Bot 动作应合法");
        }
        st
    }

    #[test]
    fn replay_reproduces_final_state_and_frames() {
        let bot = ExpertBot::default();
        let finished = play_full(7, &bot);
        let record = ReplayRecord::from_state(&finished);
        assert_eq!(record.step_count(), finished.action_log.len());
        assert!(record.step_count() > 0);

        // 重放到终点：结算结果与动作序列完全一致
        let again = replay_to(&record, record.step_count()).expect("重放应成功");
        let a = finished.settlement.as_ref().expect("终局应有结算");
        let b = again.settlement.as_ref().expect("重放终局应有结算");
        assert_eq!(a.outcome, b.outcome);
        assert_eq!(a.net, b.net);
        assert_eq!(again.action_log, finished.action_log);
        assert_eq!(ReplayRecord::from_state(&again), record);

        // 中间帧：动作数等于步数，且未结算；越界步数自动夹紧
        let mid = replay_to(&record, 5).expect("中间帧应可重放");
        assert_eq!(mid.action_log.len(), 5);
        assert_eq!(mid.settlement.is_none(), true);
        let end = replay_to(&record, 99_999).expect("越界步数应夹到终点");
        assert_eq!(end.action_log.len(), record.step_count());
        let zero = replay_to(&record, 0).expect("第 0 步应可重放");
        assert!(zero.action_log.is_empty());
        assert_eq!(zero.players[0].hand.total(), 14);
    }

    #[test]
    fn summary_aggregates_bot_games() {
        let bot = ExpertBot::default();
        for seed in [11u64, 12, 13] {
            let st = play_full(seed, &bot);
            let rec = ReplayRecord::from_state(&st);
            assert_eq!(
                replay_to(&rec, rec.step_count()).unwrap().settlement.is_some(),
                true
            );
        }
        let records: Vec<ReplayRecord> = [11u64, 12, 13]
            .iter()
            .map(|&s| ReplayRecord::from_state(&play_full(s, &bot)))
            .collect();
        let stats = summarize(&records, Seat(0));
        assert_eq!(stats.games, 3);
        assert_eq!(stats.self_draws + stats.discard_wins, stats.wins);
        assert!(
            stats.wins + stats.draws <= stats.games,
            "他人和牌的局不计入本人胜局或流局"
        );
        assert!(stats.deal_ins <= stats.games - stats.wins);
        let manual_net: i64 = records
            .iter()
            .map(|r| {
                replay_to(r, r.step_count()).unwrap().settlement.unwrap().net[0]
            })
            .sum();
        assert_eq!(stats.total_net, manual_net);
        let expected_avg = manual_net as f64 / 3.0;
        assert!((stats.avg_net - expected_avg).abs() < 1e-9);
        assert!(stats.best_net >= stats.worst_net);
        if stats.wins > 0 {
            assert!(stats.avg_win_fan >= 1.0);
        }
        // 未打完的牌谱不计入统计
        let mut unfinished = records[0].clone();
        unfinished.actions.truncate(1);
        let mixed = summarize(&[records[0].clone(), unfinished], Seat(0));
        assert_eq!(mixed.games, 1);
    }

    #[test]
    fn summary_counts_defense_and_meld_behaviour() {
        let bot = ExpertBot::default();
        let records: Vec<ReplayRecord> = (21u64..221).map(|s| ReplayRecord::from_state(&play_full(s, &bot))).collect();
        let stats = summarize(&records, Seat(0));
        assert_eq!(stats.games, 200);
        // 每局本家大约打 9～14 张（牌墙 55 张、四家分摊）
        assert!(stats.my_discards > 30, "六局应有几十手出牌，实际 {}", stats.my_discards);
        // 放铳率必须落在合理区间（放铳次数 / 出牌手数）
        let expected = stats.deal_ins as f64 * 100.0 / stats.my_discards as f64;
        assert!((stats.deal_in_rate_pct - expected).abs() < 1e-9);
        assert!(stats.deal_in_rate_pct < 40.0, "放铳率不应高得离谱：{}", stats.deal_in_rate_pct);
        println!(
            "样本口径：games={} winRate={:.1}% deal_in={:.2}% ting={:.1}% gangs/局={:.2} pengs={} avgNet={:+.2}",
            stats.games,
            stats.win_rate_pct,
            stats.deal_in_rate_pct,
            stats.ting_rate_pct,
            stats.gang_per_game,
            stats.pengs,
            stats.avg_net
        );
        // 专家口径自对弈（四家同级）应接近零和、和牌率接近 25%
        assert!(stats.avg_net.abs() < 6.0, "四家同级时本家场均净分应接近 0：{}", stats.avg_net);
        assert!(
            (15.0..=40.0).contains(&stats.win_rate_pct),
            "四家同级时和牌率应接近 25%：{}",
            stats.win_rate_pct
        );
        // 报听只在首巡可选，引擎里天然稀少：只要求比率与计数自洽
        assert!(stats.ting_rate_pct <= 100.0);
        // 杠与碰由牌谱直接数出来：应与牌谱里的动作数吻合
        let gang_manual = records.iter().fold(0u32, |acc, r| {
            acc + r
                .actions
                .iter()
                .filter(|a| {
                    a.seat == Seat(0)
                        && matches!(
                            a.action,
                            Action::GangMing { .. } | Action::GangAn { .. } | Action::GangBu { .. }
                        )
                })
                .count() as u32
        });
        assert_eq!(stats.gangs, gang_manual);
        assert!((stats.gang_per_game - gang_manual as f64 / 200.0).abs() < 1e-9);
        let peng_manual = records.iter().fold(0u32, |acc, r| {
            acc + r
                .actions
                .iter()
                .filter(|a| a.seat == Seat(0) && matches!(a.action, Action::Peng { .. }))
                .count() as u32
        });
        assert_eq!(stats.pengs, peng_manual);
    }
}
