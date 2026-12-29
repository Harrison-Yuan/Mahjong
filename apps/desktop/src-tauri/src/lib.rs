//! Tauri 2 薄壳：只做命令转发、DTO 序列化与会话状态保存，麻将逻辑全部在 `mahjong-core`。

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use mahjong_core::{builtin_rulesets, deal, Dealt, Tile};
use serde::Serialize;
use tauri::State;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TileView {
    pub index: u8,
    pub suit: String,
    pub rank: u8,
    pub label: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerView {
    pub seat: u8,
    pub is_dealer: bool,
    pub hand: Vec<TileView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableView {
    pub seed: u64,
    pub dealer: u8,
    pub wall_remaining: usize,
    pub ruleset: String,
    pub ruleset_name: String,
    pub players: Vec<PlayerView>,
}

struct AppState {
    round: Mutex<Option<Dealt>>,
}

fn tile_view(t: Tile) -> TileView {
    TileView {
        index: t.0,
        suit: t.suit().as_str().to_string(),
        rank: t.rank(),
        label: t.label(),
    }
}

fn table_view(dealt: &Dealt) -> TableView {
    let ruleset = builtin_rulesets()
        .into_iter()
        .find(|r| r.is_default)
        .expect("默认规则预设缺失");

    TableView {
        seed: dealt.seed,
        dealer: dealt.dealer,
        wall_remaining: dealt.wall_remaining,
        ruleset: ruleset.id,
        ruleset_name: ruleset.name,
        players: (0..dealt.hands.len())
            .map(|seat| PlayerView {
                seat: seat as u8,
                is_dealer: seat as u8 == dealt.dealer,
                hand: dealt.hands[seat].iter().copied().map(tile_view).collect(),
            })
            .collect(),
    }
}

/// 生成一个 JS 安全整数范围内的随机种子（< 2^53）。
fn generate_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    (nanos as u64) % 10_000_000_000
}

/// 随机发牌一局；传入 seed 可复现同一副牌。
#[tauri::command]
fn new_round(seed: Option<u64>, state: State<'_, AppState>) -> TableView {
    let seed = seed.unwrap_or_else(generate_seed);
    let dealt = deal(seed);
    let view = table_view(&dealt);
    *state.round.lock().expect("round mutex poisoned") = Some(dealt);
    view
}

/// 读取当前牌局（未发牌时为 null）。
#[tauri::command]
fn current_table(state: State<'_, AppState>) -> Option<TableView> {
    state
        .round
        .lock()
        .expect("round mutex poisoned")
        .as_ref()
        .map(table_view)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState {
            round: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![new_round, current_table])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
