//! 麻将核心引擎（纯 Rust，无 IO / 无 Tauri 依赖）。
//!
//! M1 范围：牌编码、牌墙与可复现发牌、规则预设、胡牌拆解、向听、进张、听牌、
//! 番型检测与计分、手牌分析与打牌建议。

pub mod advisor;
pub mod bot;
pub mod coach;
pub mod decision;
pub mod decompose;
pub mod drill;
pub mod fan;
pub mod hand;
pub mod learn;
pub mod lookahead;
pub mod phase;
pub mod read;
pub mod replay;
pub mod rules;
pub mod route;
pub mod settle;
pub mod shape;
pub mod shanten;
pub mod state;
pub mod tenpai;
pub mod tile;
pub mod ukeire;
pub mod variant;
pub mod wall;

pub use rules::{
    all_rulesets, builtin_rulesets, default_ruleset, find_ruleset, RuleConfig, RulesetMeta,
};
pub use tile::{
    Suit, Tile, TileCounts, KIND_COUNT, SUITED_KINDS, TILE_COPIES, WU_GU_JI, YAO_JI,
};
pub use wall::{build_wall, deal, shuffled_wall, Dealt, PLAYERS};
