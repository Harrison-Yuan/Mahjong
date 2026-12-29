//! 规则预设元信息（M0 骨架）。
//!
//! 完整 RuleSet / RuleConfig 在 M1–M2 落地，见 docs/design.md §2.5 决策表。
//! 默认预设：贵阳捉鸡通例（通用标准、认可度最高优先）。

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulesetMeta {
    pub id: String,
    pub name: String,
    pub summary: String,
    /// 是否为当前默认预设。
    pub is_default: bool,
}

/// 内置规则预设列表（M0 仅元信息）。
pub fn builtin_rulesets() -> Vec<RulesetMeta> {
    vec![
        RulesetMeta {
            id: "zhuaji_guiyang".into(),
            name: "贵阳捉鸡（通例）".into(),
            summary: "108 张 · 只能碰杠 · 独胜制 · 豆豆通行证 · 翻牌定鸡 · 不做定缺".into(),
            is_default: true,
        },
        RulesetMeta {
            id: "zhuaji_guiyang_online".into(),
            name: "贵阳捉鸡（线上兼容）".into(),
            summary: "通例基础上采用平台变体番值（天胡 33 / 地胡 23 / 清七对 17 / 七对 7 等）".into(),
            is_default: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_ruleset_is_guiyang_zhuaji() {
        let list = builtin_rulesets();
        let defaults: Vec<_> = list.iter().filter(|m| m.is_default).collect();
        assert_eq!(defaults.len(), 1);
        assert_eq!(defaults[0].id, "zhuaji_guiyang");
    }
}
