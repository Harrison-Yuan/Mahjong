//! 规则配置与预设。
//!
//! 规则数据驱动：番值、互斥、门槛、鸡/豆参数全部落在 `data/rules/*.toml`，
//! 引擎只读取 `RuleConfig`，接入新规则（川麻 / 国标）只新增预设与检测器，不改共享算法。

mod config;

pub use config::{
    ChickenConfig, FanConfig, FuritenConfig, GangConfig, MissingSuitMode, RuleConfig,
    SettlementConfig, WinGateConfig, WinMode,
};

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesetMeta {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub is_default: bool,
    /// 牌张构成说明（预设自带；缺省按人数 / 吃碰规则推导）
    pub tile_set: String,
}

/// 内置预设的原始 TOML（编译期内嵌，离线可用）。
///
/// 列表由 `build.rs` 扫描 `data/rules/*.toml` 自动生成：新增预设只需放一个 toml 文件，
/// 不用再维护一份手写清单（之前手写清单容易漏掉新增文件）。
mod presets {
    include!(concat!(env!("OUT_DIR"), "/rules_presets.rs"));
}
use presets::BUILTIN_PRESET_FILES as BUILTIN_PRESETS;

/// 预设源文件数量（测试用于确认目录里的 toml 都被收进来）。
pub fn builtin_preset_source_count() -> usize {
    BUILTIN_PRESETS.len()
}

fn parse_preset(toml_src: &str) -> RuleConfig {
    toml::from_str(toml_src).expect("内置规则预设解析失败")
}

fn loaded() -> &'static [RuleConfig] {
    static PRESETS: OnceLock<Vec<RuleConfig>> = OnceLock::new();
    PRESETS.get_or_init(|| BUILTIN_PRESETS.iter().map(|s| parse_preset(s)).collect())
}

/// 全部内置规则配置（保持声明顺序，默认预设在前）。
pub fn all_rulesets() -> &'static [RuleConfig] {
    loaded()
}

/// 当前默认规则（贵阳捉鸡通例）。
pub fn default_ruleset() -> &'static RuleConfig {
    all_rulesets()
        .iter()
        .find(|r| r.is_default)
        .expect("默认规则预设缺失")
}

/// 按 id 查找规则。
pub fn find_ruleset(id: &str) -> Option<&'static RuleConfig> {
    all_rulesets().iter().find(|r| r.id == id)
}

/// 内置规则预设元信息。
pub fn builtin_rulesets() -> Vec<RulesetMeta> {
    all_rulesets()
        .iter()
        .map(|r| RulesetMeta {
            id: r.id.clone(),
            name: r.name.clone(),
            summary: r.summary.clone(),
            is_default: r.is_default,
            tile_set: r.tile_set_summary(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn default_ruleset_is_guiyang_zhuaji() {
        let list = builtin_rulesets();
        let defaults: Vec<_> = list.iter().filter(|m| m.is_default).collect();
        assert_eq!(defaults.len(), 1);
        assert_eq!(defaults[0].id, "zhuaji_guiyang");
    }

    #[test]
    fn presets_are_discovered_from_data_dir() {
        // 预设清单由 build.rs 扫描 data/rules/*.toml 生成：目录里每个 toml 都必须被加载，
        // 这样新增规则只要加文件，不会出现「文件在目录里、引擎却看不见」的漂移。
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/rules");
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .expect("规则预设目录应存在")
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        files.sort();
        let mut ids: Vec<String> = all_rulesets().iter().map(|r| r.id.clone()).collect();
        ids.sort();
        assert_eq!(ids, files, "data/rules/*.toml 文件名应与加载的预设 id 一一对应");
        assert_eq!(builtin_preset_source_count(), files.len());
    }

    #[test]
    fn capability_helpers_are_derived_from_preset() {
        for rules in all_rulesets() {
            assert_eq!(rules.has_chicken(), rules.chicken.yaoji_fan > 0 || rules.chicken.baoji);
            assert_eq!(
                rules.requires_pass_for_ron(),
                rules.win_gate.pass_required_for_low_fan
                    && rules.win_gate.min_fan_by_discard > rules.win_gate.min_fan_by_self_draw
            );
            assert!(!rules.tile_set_summary().is_empty());
            assert_eq!(rules.fan_name("ping_hu"), "平胡");
            assert_eq!(rules.fan_name("unknown_id"), "unknown_id");
            assert!(rules.fan_display("ping_hu").unwrap().contains(&rules.fan_value("ping_hu").to_string()));
        }
    }

    #[test]
    fn preset_ids_unique_and_fan_ids_unique_within_preset() {
        let mut ids = HashSet::new();
        for ruleset in all_rulesets() {
            assert!(ids.insert(ruleset.id.clone()), "规则 id 重复: {}", ruleset.id);
            let mut fan_ids = HashSet::new();
            for fan in ruleset.fans.iter().chain(ruleset.additives.iter()) {
                assert!(
                    fan_ids.insert(fan.id.clone()),
                    "{} 中番种 id 重复: {}",
                    ruleset.id,
                    fan.id
                );
                assert!(fan.value > 0, "{} 番值必须为正: {}", ruleset.id, fan.id);
            }
        }
    }

    #[test]
    fn excludes_reference_known_fans_and_never_self() {
        for ruleset in all_rulesets() {
            let known: HashSet<&str> = ruleset
                .fans
                .iter()
                .chain(ruleset.additives.iter())
                .map(|f| f.id.as_str())
                .collect();
            for fan in &ruleset.fans {
                for ex in &fan.excludes {
                    assert_ne!(ex, &fan.id, "{} 不应排除自己: {}", ruleset.id, fan.id);
                    assert!(
                        known.contains(ex.as_str()),
                        "{} 的 {} 引用了未知番种 {}",
                        ruleset.id,
                        fan.id,
                        ex
                    );
                }
            }
        }
    }

    #[test]
    fn default_gate_matches_decision_table() {
        let ruleset = default_ruleset();
        assert_eq!(ruleset.win_gate.min_fan_by_discard, 5);
        assert_eq!(ruleset.win_gate.min_fan_by_self_draw, 1);
        assert!(ruleset.win_gate.pass_required_for_low_fan);
    }

    #[test]
    fn furiten_and_haidi_configured_in_all_presets() {
        for ruleset in all_rulesets() {
            assert!(
                ruleset.furiten.pass_win_block,
                "{} 应默认启用过水禁胡",
                ruleset.id
            );
            assert!(ruleset.additive("haidi_laoyue").is_some());
            assert!(ruleset.additive("hedi_laoyu").is_some());
        }
    }

    #[test]
    fn online_preset_overrides_platform_fan_values() {
        let online = find_ruleset("zhuaji_guiyang_online").expect("缺少线上兼容预设");
        assert_eq!(online.fan("tian_hu").unwrap().value, 33);
        assert_eq!(online.fan("di_hu").unwrap().value, 23);
        assert_eq!(online.fan("qing_qi_dui").unwrap().value, 17);
        assert_eq!(online.fan("qi_dui").unwrap().value, 7);
    }
}
