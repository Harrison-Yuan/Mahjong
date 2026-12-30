//! 完整牌局流程与结算的集成测试（状态机 + 结算 + Bot 自对弈）。

use mahjong_core::bot::{Bot, ShantenBot};
use mahjong_core::hand::Meld;
use mahjong_core::hand::MeldKind;
use mahjong_core::rules::default_ruleset;
use mahjong_core::settle::{settle_win, Outcome, WinInput};
use mahjong_core::state::{
    apply, legal_actions, start_hand, Action, ChickenRound, GangKind, GangRecord, Phase,
    PlayerState, Seat, TableState,
};
use mahjong_core::tile::{Tile, TileCounts};

fn counts(indices: &[u8]) -> TileCounts {
    let mut c = TileCounts::default();
    for &i in indices {
        c.add(Tile(i));
    }
    c
}

fn player(indices: &[u8]) -> PlayerState {
    let mut p = PlayerState::empty();
    p.hand = counts(indices);
    p
}

#[allow(clippy::too_many_arguments)]
fn custom_state(
    dealer: u8,
    current: u8,
    hands: [&[u8]; 4],
    wall: &[u8],
) -> TableState {
    let players: [PlayerState; 4] = std::array::from_fn(|i| player(hands[i]));
    TableState {
        ruleset_id: "zhuaji_guiyang".into(),
        seed: 0,
        wall: wall.iter().map(|&t| Tile(t)).collect(),
        wall_head: 0,
        dealer: Seat(dealer),
        current: Seat(current),
        phase: Phase::Discard,
        players,
        chickens: ChickenRound::default(),
        gangs: Vec::new(),
        lian_zhuang: 0,
        discards_total: 5,
        drawn_tile: None,
        after_kong: false,
        can_self_draw: true,
        winning_tile: None,
        last_action: None,
        action_log: Vec::new(),
        events: Vec::new(),
        settlement: None,
    }
}

#[test]
fn start_hand_deals_correctly_and_is_deterministic() {
    let a = start_hand("zhuaji_guiyang", 12345, Some(Seat(0)), 0);
    assert_eq!(a.players[0].hand.total(), 14);
    for s in 1..4 {
        assert_eq!(a.players[s].hand.total(), 13);
    }
    assert_eq!(a.wall_remaining(), 55);
    assert_eq!(a.dealer, Seat(0));
    assert_eq!(a.current, Seat(0));
    assert_eq!(a.phase, Phase::Discard);

    let b = start_hand("zhuaji_guiyang", 12345, Some(Seat(0)), 0);
    for s in 0..4 {
        assert_eq!(a.players[s].hand, b.players[s].hand);
    }
    assert_eq!(a.wall, b.wall);
}

#[test]
fn plain_ping_hu_discard_is_blocked_without_pass() {
    let rules = default_ruleset();
    // 座位1：123m 456m 789m 23p 55p，听 1p / 4p
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 0, 3, 3, 6, 6, 9, 10, 12, 14, 15, 17, 20, 21], // 庄家 14 张
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13],
            &[1, 2, 4, 5, 7, 8, 11, 12, 14, 15, 17, 19, 20],
            &[2, 4, 5, 7, 8, 12, 14, 15, 17, 19, 20, 21, 22],
        ],
        &[17],
    );
    // 庄家打出 1p(9)：无豆平胡点胡不可行，窗口不会出现胡牌选项
    apply(&mut state, rules, Seat(0), Action::Discard { tile: Tile(9) }).unwrap();
    match &state.phase {
        Phase::Claim(w) => {
            assert_ne!(w.current().map(|c| c.seat), Some(Seat(1)));
        }
        Phase::Discard => {}
        Phase::Settled => {}
    }
}

#[test]
fn ping_hu_discard_win_with_pass_settles_correctly() {
    let rules = default_ruleset();
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 0, 3, 3, 6, 6, 9, 10, 12, 14, 15, 17, 20, 21],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13],
            &[1, 2, 4, 5, 7, 8, 11, 12, 14, 15, 17, 19, 20],
            &[2, 4, 5, 7, 8, 12, 14, 15, 17, 19, 20, 21, 22],
        ],
        &[14], // 指示牌 6p → 翻牌鸡为 7p（听牌玩家无人持有）
    );
    state.players[1].has_pass = true;
    state.players[1].turns = 1;
    for s in 0..4 {
        state.players[s].turns = state.players[s].turns.max(1);
    }
    state.discards_total = 5;

    apply(&mut state, rules, Seat(0), Action::Discard { tile: Tile(9) }).unwrap();
    let legal = legal_actions(&state, rules, Seat(1));
    assert!(legal.contains(&Action::Win), "有豆时平胡点胡应合法: {:?}", legal);
    apply(&mut state, rules, Seat(1), Action::Win).unwrap();

    let s = state.settlement.clone().expect("应有结算");
    assert!(matches!(
        s.outcome,
        Outcome::Win { winner, self_draw: false, .. } if winner == Seat(1)
    ));
    let sheet = s.fan_sheet.as_ref().unwrap();
    assert_eq!(sheet.main_fan_total, 1);
    assert_eq!(s.net, [-1, 1, 0, 0], "纯平胡点胡 1 番");
    assert_eq!(s.net.iter().sum::<i64>(), 0);
    assert_eq!(s.next_dealer, Seat(1), "胡牌者接庄");
    assert_eq!(s.next_lian_zhuang, 0);
}

#[test]
fn self_draw_settlement_doubles_and_zero_sum() {
    let rules = default_ruleset();
    // 座位0 庄家：123m 456m 789m 123p 55p，摸到 1p(9) 自摸平胡
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13],
            &[1, 2, 4, 5, 7, 8, 11, 12, 14, 15, 17, 19, 20],
            &[2, 4, 5, 7, 8, 12, 14, 15, 17, 19, 20, 21, 22],
            &[1, 3, 4, 6, 7, 9, 10, 12, 14, 19, 20, 21, 23],
        ],
        &[14], // 指示牌 6p → 翻牌鸡 7p（无人持有）
    );
    state.drawn_tile = Some(Tile(9));
    state.can_self_draw = true;

    let legal = legal_actions(&state, rules, Seat(0));
    assert!(legal.contains(&Action::Win));
    apply(&mut state, rules, Seat(0), Action::Win).unwrap();

    let s = state.settlement.clone().unwrap();
    assert!(matches!(
        s.outcome,
        Outcome::Win { winner, self_draw: true, .. } if winner == Seat(0)
    ));
    let sheet = s.fan_sheet.as_ref().unwrap();
    assert_eq!(sheet.main_fan_total, 1);
    assert_eq!(sheet.fan_total, 2, "平胡 1 + 自摸 1");
    // 每家付 2×2=4
    assert_eq!(s.net, [12, -4, -4, -4]);
    assert_eq!(s.net.iter().sum::<i64>(), 0);
}

#[test]
fn peng_then_discard_flow() {
    let rules = default_ruleset();
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13], // 庄家含 55p
            &[12, 12, 12, 14, 15, 16, 19, 20, 21, 22, 23, 24, 25], // 3 张 5p？改为 55p 对子
            &[1, 2, 4, 5, 7, 8, 11, 12, 14, 15, 17, 19, 20],
            &[2, 4, 5, 7, 8, 12, 14, 15, 17, 19, 20, 21, 22],
        ],
        &[0, 1, 2, 3],
    );
    // 座位1 需要 2 张 5p(13) 才能碰：修正手牌
    state.players[1].hand = counts(&[13, 13, 0, 1, 2, 3, 4, 5, 6, 7, 8, 19, 20]);
    // 庄家打出 5p(13)
    apply(&mut state, rules, Seat(0), Action::Discard { tile: Tile(13) }).unwrap();
    let legal = legal_actions(&state, rules, Seat(1));
    assert!(legal.contains(&Action::Peng { tile: Tile(13) }), "{:?}", legal);
    apply(&mut state, rules, Seat(1), Action::Peng { tile: Tile(13) }).unwrap();
    assert_eq!(state.current, Seat(1));
    assert_eq!(state.phase, Phase::Discard);
    assert_eq!(state.players[1].melds.len(), 1);
    assert_eq!(state.players[1].melds[0].kind, MeldKind::Peng);
    assert_eq!(state.players[1].hand.total(), 11);

    // 碰后必须出牌
    let legal = legal_actions(&state, rules, Seat(1));
    assert!(legal.iter().any(|a| matches!(a, Action::Discard { .. })));
    apply(&mut state, rules, Seat(1), Action::Discard { tile: Tile(20) }).unwrap();
    assert!(matches!(state.phase, Phase::Claim(_) | Phase::Discard));
}

#[test]
fn ming_gang_grants_pass_and_draws_replacement() {
    let rules = default_ruleset();
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13],
            &[13, 13, 13, 0, 2, 4, 6, 8, 19, 20, 21, 22, 23],
            &[1, 2, 4, 5, 7, 8, 11, 12, 14, 15, 17, 19, 20],
            &[2, 4, 5, 7, 8, 12, 14, 15, 17, 19, 20, 21, 22],
        ],
        &[24, 25, 26],
    );
    apply(&mut state, rules, Seat(0), Action::Discard { tile: Tile(13) }).unwrap();
    let legal = legal_actions(&state, rules, Seat(1));
    assert!(legal.contains(&Action::GangMing { tile: Tile(13) }), "{:?}", legal);
    apply(&mut state, rules, Seat(1), Action::GangMing { tile: Tile(13) }).unwrap();

    assert!(state.players[1].has_pass, "点杠获得通行证");
    assert_eq!(state.players[1].melds.len(), 1);
    assert_eq!(state.players[1].melds[0].kind, MeldKind::GangMing);
    assert_eq!(state.gangs.len(), 1);
    assert_eq!(state.gangs[0].kind, GangKind::Ming);
    assert_eq!(state.gangs[0].from, Some(Seat(0)));
    assert!(state.after_kong, "杠后补牌应标记杠上状态");
    assert!(state.drawn_tile.is_some());
    assert_eq!(state.current, Seat(1));
}

#[test]
fn an_gang_and_bu_gang_flow() {
    let rules = default_ruleset();
    // 座位0：暗杠 1m×4
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 13],
            &[9, 10, 11, 19, 20, 21, 22, 23, 24, 25, 26, 14, 15],
            &[1, 2, 4, 5, 7, 8, 11, 12, 14, 15, 17, 19, 20],
            &[2, 4, 5, 7, 8, 12, 14, 15, 17, 19, 20, 21, 22],
        ],
        &[16, 17, 18],
    );
    let legal = legal_actions(&state, rules, Seat(0));
    assert!(legal.contains(&Action::GangAn { tile: Tile(0) }), "{:?}", legal);
    apply(&mut state, rules, Seat(0), Action::GangAn { tile: Tile(0) }).unwrap();
    assert!(state.players[0].has_pass);
    assert_eq!(state.players[0].melds[0].kind, MeldKind::GangAn);
    assert_eq!(state.gangs.len(), 1);
    assert!(state.after_kong);
    assert!(state.drawn_tile.is_some());

    // 补杠：座位0 已有碰 1m，手中再有 1m
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13],
            &[14, 15, 16, 19, 20, 21, 22, 23, 24, 25, 26, 12, 17],
            &[1, 2, 4, 5, 7, 8, 11, 12, 14, 15, 17, 19, 20],
            &[2, 4, 5, 7, 8, 12, 14, 15, 17, 19, 20, 21, 22],
        ],
        &[16, 17, 18],
    );
    // 手动构造：碰 1m + 暗手 11 张（含 1m）=> 结构 14 张
    state.players[0].melds = vec![Meld::new(MeldKind::Peng, Tile(0))];
    state.players[0].hand = counts(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 13]);
    let legal = legal_actions(&state, rules, Seat(0));
    assert!(legal.contains(&Action::GangBu { tile: Tile(0) }), "{:?}", legal);
    apply(&mut state, rules, Seat(0), Action::GangBu { tile: Tile(0) }).unwrap();
    assert_eq!(state.players[0].melds[0].kind, MeldKind::GangBu);
    assert_eq!(state.gangs[0].kind, GangKind::Bu);
    assert!(state.after_kong);
}

#[test]
fn rob_kong_settles_with_package_three() {
    let rules = default_ruleset();
    let mut state = custom_state(
        0,
        0,
        [
            // 座位0：碰 4p(12) + 暗手 11 张（含 4p）→ 结构 14
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            // 座位1：清七对听 4p(12)：1p1p 2p2p 3p3p 5p5p 6p6p 9p9p + 4p
            &[9, 9, 10, 10, 11, 11, 13, 13, 14, 14, 17, 17, 12],
            &[1, 2, 4, 5, 7, 8, 11, 14, 15, 19, 20, 21, 22],
            &[2, 4, 5, 7, 8, 12, 14, 15, 19, 20, 21, 22, 23],
        ],
        &[8], // 指示牌 9m → 翻牌鸡 1m(0)，仅座位0持有且会被全烧
    );
    state.players[0].melds = vec![Meld::new(MeldKind::Peng, Tile(12))];
    state.players[0].hand = counts(&[12, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    // 座位0 之前暗杠过一次（豆分应被全烧）
    state.gangs.push(GangRecord {
        seat: Seat(0),
        kind: GangKind::An,
        tile: Tile(3),
        from: None,
    });

    let legal = legal_actions(&state, rules, Seat(0));
    assert!(legal.contains(&Action::GangBu { tile: Tile(12) }), "{:?}", legal);
    apply(&mut state, rules, Seat(0), Action::GangBu { tile: Tile(12) }).unwrap();
    // 应进入抢杠窗口，轮到座位1
    match &state.phase {
        Phase::Claim(w) => {
            assert_eq!(w.current().map(|c| c.seat), Some(Seat(1)));
        }
        other => panic!("应进入抢杠窗口，实际 {:?}", other),
    }
    let legal = legal_actions(&state, rules, Seat(1));
    assert!(legal.contains(&Action::Win));
    apply(&mut state, rules, Seat(1), Action::Win).unwrap();

    let s = state.settlement.clone().unwrap();
    assert!(matches!(
        s.outcome,
        Outcome::Win { winner, rob_kong: true, .. } if winner == Seat(1)
    ));
    let sheet = s.fan_sheet.as_ref().unwrap();
    assert_eq!(sheet.main_fan_total, 20, "清七对");
    assert_eq!(sheet.fan_total, 21, "清七对 20 + 抢杠胡 1");
    // 包三家：被抢者付 3×21=63
    assert_eq!(s.net[0], -63);
    assert_eq!(s.net[1], 63);
    assert_eq!(s.net[2], 0);
    assert_eq!(s.net[3], 0);
    assert_eq!(s.net.iter().sum::<i64>(), 0);
    // 全烧：被抢者的暗杠豆分与鸡分作废
    assert!(
        !s.lines.iter().any(|l| l.kind == "gang" || (l.kind == "chicken" && l.to == Seat(0))),
        "被抢者鸡/豆应全烧: {:?}",
        s.lines
    );
}

#[test]
fn kong_discard_win_burns_discarder() {
    let rules = default_ruleset();
    let mut state = custom_state(
        0,
        0,
        [
            // 座位0：123m 456m 789m 12p 55p + 4p（打出 4p 后听 3p）
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 13, 13, 12],
            // 座位1：123m 456m 789m 23p 55p，有豆，可点胡 1p/4p
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13],
            &[1, 2, 4, 5, 7, 8, 11, 14, 15, 19, 20, 21, 22],
            &[2, 4, 5, 7, 8, 12, 14, 15, 19, 20, 21, 22, 23],
        ],
        &[17], // 指示牌 9p → 翻牌鸡 1p(9)，座位0(听牌)持有，应随全烧作废
    );
    state.players[1].has_pass = true;
    state.players[1].turns = 1;
    state.players[0].turns = 1;
    state.players[2].turns = 1;
    state.players[3].turns = 1;
    state.discards_total = 5;
    state.after_kong = true; // 模拟杠后打出的牌
    state.gangs.push(GangRecord {
        seat: Seat(0),
        kind: GangKind::An,
        tile: Tile(3),
        from: None,
    });

    apply(&mut state, rules, Seat(0), Action::Discard { tile: Tile(12) }).unwrap();
    let legal = legal_actions(&state, rules, Seat(1));
    assert!(legal.contains(&Action::Win), "{:?}", legal);
    apply(&mut state, rules, Seat(1), Action::Win).unwrap();

    let s = state.settlement.clone().unwrap();
    let sheet = s.fan_sheet.as_ref().unwrap();
    assert_eq!(sheet.main_fan_total, 1);
    assert!(sheet.lines.iter().any(|l| l.id == "gang_shang_pao"));
    // 座位0 是杠上炮点炮者：鸡/豆全烧，仅付牌型分 1+1=2
    assert_eq!(s.net, [-2, 2, 0, 0], "全烧后 only 杠上炮牌型分: {:?}", s.lines);
    assert!(s.lines.iter().any(|l| l.id == "quanshao"));
    assert!(!s.lines.iter().any(|l| l.kind == "gang"));
}

#[test]
fn drawn_game_chajiao_settlement() {
    let rules = default_ruleset();
    // 座位0 与 座位1 听牌，座位2/3 未听；牌墙为空 → 打出一张后流局查叫
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 13, 13, 12], // 打 4p 后听 3p
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13],   // 听 1p/4p
            &[0, 2, 4, 6, 8, 10, 12, 14, 19, 21, 23, 25, 26],
            &[1, 3, 5, 7, 9, 11, 13, 15, 19, 20, 22, 24, 26],
        ],
        &[], // 牌墙为空
    );
    state.lian_zhuang = 1;
    // 修正座位2/3 手牌确保未听
    state.players[2].hand = counts(&[0, 2, 4, 6, 8, 10, 12, 14, 19, 21, 23, 25, 26]);
    state.players[3].hand = counts(&[1, 3, 5, 7, 9, 11, 13, 15, 19, 20, 22, 24, 26]);
    for s in 0..4 {
        state.players[s].turns = 1;
    }
    apply(&mut state, rules, Seat(0), Action::Discard { tile: Tile(12) }).unwrap();

    let s = state.settlement.clone().expect("流局应有结算");
    assert!(matches!(s.outcome, Outcome::Draw));
    assert!(s.chajiao);
    assert!(s.ting[0], "座位0 听牌");
    assert!(s.ting[1], "座位1 听牌");
    assert!(!s.ting[2]);
    assert!(!s.ting[3]);
    // 座位2/3 各向座位0/1 赔付 1 番
    assert_eq!(s.net, [2, 2, -2, -2]);
    assert_eq!(s.net.iter().sum::<i64>(), 0);
    assert_eq!(s.next_dealer, Seat(0), "流局庄家连庄");
    assert_eq!(s.next_lian_zhuang, 2, "连庄数 +1");
}

#[test]
fn chicken_holdings_and_chongfeng_settlement() {
    let rules = default_ruleset();
    // 座位0 和牌手牌：123m 456m 789m 123s(含幺鸡) 55p，和牌张 1s(18)
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 18, 19, 20, 13, 13],
            &[1, 2, 4, 5, 7, 8, 11, 12, 14, 15, 17, 19, 20],
            &[2, 4, 5, 7, 8, 12, 14, 15, 19, 20, 21, 22, 23],
            &[1, 3, 4, 6, 7, 9, 10, 12, 14, 19, 20, 21, 22],
        ],
        &[22], // 指示牌 5s → 翻牌鸡 6s(23)，无人持有
    );
    state.discards_total = 5;
    for s in 0..4 {
        state.players[s].turns = 1;
    }
    state.chickens.first_yaoji_discard = Some(Seat(0));

    let input = WinInput {
        winner: Seat(0),
        win_tile: Tile(18),
        from: Some(Seat(1)),
        self_draw: false,
        rob_kong: false,
        after_kong: false,
    };
    let s = settle_win(&mut state, rules, &input);
    assert!(matches!(s.outcome, Outcome::Win { .. }));
    // 座位0 持有 1 张幺鸡(1番)，且为冲锋鸡(+3番) → 每位其他玩家付 4
    assert!(s.lines.iter().any(|l| l.id == "chicken_hold" && l.amount == 1));
    assert!(s.lines.iter().any(|l| l.id == "chongfeng_yaoji" && l.amount == 3));
    // 牌型分 1（平胡）由座位1 支付；鸡分每人 4
    // 座位0：+1 + 3*4 = +13；座位1：-1 -4 = -5；座位2/3：-4
    assert_eq!(s.net, [13, -5, -4, -4]);
    assert_eq!(s.net.iter().sum::<i64>(), 0);
}

#[test]
fn zeren_chicken_transfers_from_discarder_to_caller() {
    let rules = default_ruleset();
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 18, 19, 20, 13, 13],
            &[1, 2, 4, 5, 7, 8, 11, 12, 14, 15, 17, 19, 20],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13], // 座位2 听牌（平胡）
            &[1, 3, 4, 6, 7, 9, 10, 12, 14, 19, 20, 21, 22],
        ],
        &[22],
    );
    state.discards_total = 5;
    for s in 0..4 {
        state.players[s].turns = 1;
    }
    state.chickens.first_yaoji_discard = Some(Seat(1));
    state.chickens.yaoji_called_by = Some(Seat(2));

    let input = WinInput {
        winner: Seat(0),
        win_tile: Tile(18),
        from: Some(Seat(1)),
        self_draw: false,
        rob_kong: false,
        after_kong: false,
    };
    let s = settle_win(&mut state, rules, &input);
    let zeren = s
        .lines
        .iter()
        .find(|l| l.id == "zeren_yaoji")
        .expect("应有责任鸡流水");
    assert_eq!(zeren.from, Some(Seat(1)));
    assert_eq!(zeren.to, Seat(2));
    assert_eq!(zeren.amount, 2);
}

#[test]
fn self_play_with_bots_always_settles_with_zero_sum() {
    let rules = default_ruleset();
    let bot = ShantenBot;
    for seed in 0..30u64 {
        let mut state = start_hand("zhuaji_guiyang", seed, None, 0);
        let mut steps = 0;
        while state.phase != Phase::Settled {
            steps += 1;
            assert!(steps < 800, "seed={seed} 牌局未收敛（死循环？）");
            let seat = state.acting_seat().expect("非终局应有人行动");
            let action = bot.choose(&state, rules, seat);
            apply(&mut state, rules, seat, action)
                .unwrap_or_else(|e| panic!("seed={seed} step={steps} seat={seat} 动作非法: {e}"));
        }
        let s = state.settlement.expect("终局必须有结算");
        assert_eq!(s.net.iter().sum::<i64>(), 0, "seed={seed} 结算不守恒");
        assert!(s.next_dealer.0 < 4);
        // 行金额与流水一致
        let mut recomputed = [0i64; 4];
        for l in &s.lines {
            if let Some(f) = l.from {
                recomputed[f.index()] -= l.amount;
            }
            recomputed[l.to.index()] += l.amount;
        }
        assert_eq!(recomputed, s.net, "seed={seed} 流水与净分不一致");
    }
}

#[test]
fn passed_win_blocks_same_turn_ron_until_own_draw() {
    let rules = default_ruleset();
    // 座位2：123m 456m 789m 23p 55p，听 1p / 4p；有豆保证点胡合法
    let mut state = custom_state(
        0,
        0,
        [
            &[9, 8, 14, 15, 16, 17, 18, 19, 20, 21, 22, 24, 25, 26],
            &[9, 0, 3, 6, 10, 13, 16, 19, 22, 25, 4, 7, 14],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13],
            &[0, 1, 2, 3, 4, 5, 6, 7, 10, 11, 13, 14, 15],
        ],
        &[20, 21, 22, 23, 24, 25, 26, 0, 1, 2],
    );
    state.players[2].has_pass = true;
    state.players[2].turns = 3;
    state.players[1].turns = 2;

    // 庄家打 1p：座位2 可点胡
    apply(&mut state, rules, Seat(0), Action::Discard { tile: Tile(9) }).unwrap();
    match &state.phase {
        Phase::Claim(w) => {
            assert_eq!(w.current().map(|c| c.seat), Some(Seat(2)));
            assert!(w.current().unwrap().can_win, "过水前应可点胡");
        }
        other => panic!("应进入点胡窗口，实际 {:?}", other),
    }
    // 选择过水
    apply(&mut state, rules, Seat(2), Action::Pass).unwrap();
    assert!(state.player(Seat(2)).passed_win);
    // 下家摸牌并打出 1p：座位2 本巡不能再胡，窗口不会出现，直接轮到座位2摸牌
    assert_eq!(state.phase, Phase::Discard);
    assert_eq!(state.current, Seat(1));
    apply(&mut state, rules, Seat(1), Action::Discard { tile: Tile(9) }).unwrap();
    assert_eq!(state.phase, Phase::Discard, "过水期间不应再出现点胡窗口");
    assert_eq!(state.current, Seat(2), "应直接轮到座位2摸牌");
    assert!(!state.player(Seat(2)).passed_win, "自己摸牌后应解除过水");
    // 动作已进入牌谱记录（出牌、过、出牌）
    assert_eq!(state.action_log.len(), 3);
}

#[test]
fn haidi_self_draw_adds_additive_fan() {
    let rules = default_ruleset();
    let mut state = custom_state(
        0,
        0,
        [
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 13],
            &[14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26],
            &[14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26],
            &[14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26],
        ],
        &[],
    );
    state.players[0].turns = 3;
    state.drawn_tile = Some(Tile(13));
    state.can_self_draw = true;
    apply(&mut state, rules, Seat(0), Action::Win).unwrap();
    let sheet = state
        .settlement
        .as_ref()
        .and_then(|s| s.fan_sheet.clone())
        .expect("自摸应有算番单");
    assert!(
        sheet.lines.iter().any(|l| l.id == "haidi_laoyue"),
        "牌墙最后一张自摸应计海底捞月: {:?}",
        sheet.lines
    );
}

#[test]
fn hedi_discard_win_adds_additive_fan() {
    let rules = default_ruleset();
    let mut state = custom_state(
        0,
        0,
        [
            &[9, 8, 14, 15, 16, 17, 18, 19, 20, 21, 22, 24, 25, 26],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 13],
            &[14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26],
            &[14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26],
        ],
        &[],
    );
    state.players[1].has_pass = true;
    state.players[1].turns = 2;
    apply(&mut state, rules, Seat(0), Action::Discard { tile: Tile(9) }).unwrap();
    match &state.phase {
        Phase::Claim(w) => {
            assert_eq!(w.current().map(|c| c.seat), Some(Seat(1)));
            assert!(w.current().unwrap().can_win);
        }
        other => panic!("应进入点胡窗口，实际 {:?}", other),
    }
    apply(&mut state, rules, Seat(1), Action::Win).unwrap();
    let sheet = state
        .settlement
        .as_ref()
        .and_then(|s| s.fan_sheet.clone())
        .expect("点胡应有算番单");
    assert!(
        sheet.lines.iter().any(|l| l.id == "hedi_laoyu"),
        "和最后一张弃牌应计河底捞鱼: {:?}",
        sheet.lines
    );
}
