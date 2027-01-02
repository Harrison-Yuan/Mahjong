//! 规则配置数据结构（对应 `data/rules/*.toml`）。

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RuleConfig {
    pub id: String,
    pub name: String,
    pub summary: String,
    /// 展示用牌张构成说明（可由预设提供；缺省时按人数 / 吃碰规则推导）
    #[serde(default)]
    pub tile_set: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    pub players: u8,
    pub allow_chi: bool,
    pub missing_suit: MissingSuitMode,
    pub win_mode: WinMode,
    pub multi_win_policy: String,
    pub win_gate: WinGateConfig,
    #[serde(default)]
    pub furiten: FuritenConfig,
    #[serde(default)]
    pub chicken: ChickenConfig,
    #[serde(default)]
    pub gang: GangConfig,
    #[serde(default)]
    pub settlement: SettlementConfig,
    #[serde(default)]
    pub fans: Vec<FanConfig>,
    #[serde(default)]
    pub additives: Vec<FanConfig>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingSuitMode {
    None,
    DeclareAtStart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WinMode {
    SingleWinner,
    BloodBattle,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WinGateConfig {
    /// 点胡最低番数（默认 5 = 大对子及以上）
    pub min_fan_by_discard: u32,
    /// 自摸最低番数（默认 1）
    pub min_fan_by_self_draw: u32,
    /// 无通行证（豆）时低番点胡是否受限
    #[serde(default)]
    pub pass_required_for_low_fan: bool,
}

/// 过水 / 同巡禁胡：放弃一次可胡的牌后，到本人再次摸牌（含碰 / 杠拿牌）之前不能再点胡。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct FuritenConfig {
    /// 是否启用过水禁胡（点胡 / 抢杠；自摸不受限）
    pub pass_win_block: bool,
}

impl Default for FuritenConfig {
    fn default() -> Self {
        FuritenConfig {
            pass_win_block: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FanConfig {
    pub id: String,
    pub name: String,
    pub value: u32,
    #[serde(default)]
    pub excludes: Vec<String>,
    #[serde(default)]
    pub detail: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ChickenConfig {
    pub yaoji_fan: u32,
    pub wuguji_fan: u32,
    pub gold_yaoji_fan: u32,
    pub gold_wuguji_fan: u32,
    pub reveal_after_win: bool,
    pub next_tile_fan: u32,
    pub chongfeng_yaoji: u32,
    pub chongfeng_wuguji: u32,
    pub zeren_yaoji: u32,
    pub zeren_wuguji: u32,
    pub baoji: bool,
    pub requires_ting: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct GangConfig {
    /// 点豆（明杠）：放杠者付的倍数
    pub dian_dou: u32,
    /// 闷豆（暗杠）：其他三家各付的倍数
    pub men_dou: u32,
    /// 转弯豆（补杠）：其他三家各付的倍数
    pub zhuanwan_dou: u32,
    /// 憨包豆（不赢分但给通行证）
    pub hanbao_dou: u32,
    pub grants_pass: bool,
    /// 豆分须听牌/和牌后才结算（包杠）
    pub valid_only_when_ting: bool,
}

impl Default for GangConfig {
    fn default() -> Self {
        GangConfig {
            dian_dou: 1,
            men_dou: 2,
            zhuanwan_dou: 3,
            hanbao_dou: 0,
            grants_pass: true,
            valid_only_when_ting: true,
        }
    }
}

/// 结算参数：底分固定为 1（学习软件仅用虚拟番数）；自摸每家按基础分 ×2。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SettlementConfig {
    pub base: i64,
    pub self_draw_multiplier: i64,
}

impl Default for SettlementConfig {
    fn default() -> Self {
        SettlementConfig {
            base: 1,
            self_draw_multiplier: 2,
        }
    }
}

impl RuleConfig {
    pub fn fan(&self, id: &str) -> Option<&FanConfig> {
        self.fans
            .iter()
            .chain(self.additives.iter())
            .find(|f| f.id == id)
    }

    pub fn main_fan(&self, id: &str) -> Option<&FanConfig> {
        self.fans.iter().find(|f| f.id == id)
    }

    pub fn additive(&self, id: &str) -> Option<&FanConfig> {
        self.additives.iter().find(|f| f.id == id)
    }

    pub fn fan_value(&self, id: &str) -> u32 {
        self.fan(id).map(|f| f.value).unwrap_or(0)
    }

    /// 番种名（找不到时回退成 id 本身）。
    pub fn fan_name(&self, id: &str) -> String {
        self.fan(id).map(|f| f.name.clone()).unwrap_or_else(|| id.to_string())
    }

    /// 「名称（番值）」格式，用于提示文案拼接。
    pub fn fan_display(&self, id: &str) -> Option<String> {
        self.main_fan(id)
            .map(|f| format!("{}（{} 番）", f.name, f.value))
    }

    /// 是否启用鸡牌规则（任一项鸡番 / 包鸡开启）。
    pub fn has_chicken(&self) -> bool {
        let c = &self.chicken;
        c.yaoji_fan > 0
            || c.wuguji_fan > 0
            || c.gold_yaoji_fan > 0
            || c.gold_wuguji_fan > 0
            || c.chongfeng_yaoji > 0
            || c.chongfeng_wuguji > 0
            || c.zeren_yaoji > 0
            || c.zeren_wuguji > 0
            || c.baoji
            || c.requires_ting
    }

    /// 是否启用「点胡需要通行证（豆）/ 高番门槛」这一套规则。
    pub fn requires_pass_for_ron(&self) -> bool {
        self.win_gate.pass_required_for_low_fan
            && self.win_gate.min_fan_by_discard > self.win_gate.min_fan_by_self_draw
    }

    /// 点胡最低番数（未启用门槛时返回 0）。
    pub fn ron_gate(&self) -> u32 {
        if self.win_gate.pass_required_for_low_fan {
            self.win_gate.min_fan_by_discard
        } else {
            0
        }
    }

    /// 牌张构成展示文案：预设优先，缺省按人数 / 是否可吃推导。
    pub fn tile_set_summary(&self) -> String {
        if let Some(s) = &self.tile_set {
            if !s.trim().is_empty() {
                return s.clone();
            }
        }
        format!(
            "{} 人；{}",
            self.players,
            if self.allow_chi {
                "可吃、碰、杠"
            } else {
                "只能碰、杠，不能吃"
            }
        )
    }
}
