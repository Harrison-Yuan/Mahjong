//! 麻将核心引擎（纯 Rust，无 IO / 无 Tauri 依赖）。
//!
//! M0 范围：牌编码、牌墙与可复现发牌、规则预设元信息。

pub mod rules;
pub mod tile;
pub mod wall;

pub use rules::{builtin_rulesets, RulesetMeta};
pub use tile::{Suit, Tile, TileCounts, TILE_COPIES, KIND_COUNT, SUITED_KINDS, WU_GU_JI, YAO_JI};
pub use wall::{build_wall, deal, shuffled_wall, Dealt, PLAYERS};
