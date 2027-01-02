//! 麻将玩法（麻将类型）与教学策略档案。
//!
//! 教学层不应把“贵州捉鸡”的规则和策略写死在各个页面里：
//! - 每个玩法由 `VariantProfile` 描述规则特征与教学策略；
//! - 当前只实现贵州捉鸡（`Implemented`），川麻 / 国标以 `Planned` 方式预留统一扩展位；
//! - 后续接入新玩法时，注册一个 profile + 规则预设 + 对应教学包即可，共用同一套教学/练习/教练管线。

use std::sync::OnceLock;

use crate::rules::{find_ruleset, RuleConfig};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VariantKind {
    /// 贵州捉鸡麻将
    Zhuaji,
    /// 四川麻将（血战到底）
    Sichuan,
    /// 国标麻将（MCR）
    Mcr,
}

impl VariantKind {
    pub fn key(self) -> &'static str {
        match self {
            VariantKind::Zhuaji => "zhuaji",
            VariantKind::Sichuan => "sichuan",
            VariantKind::Mcr => "mcr",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VariantKind::Zhuaji => "贵州捉鸡麻将",
            VariantKind::Sichuan => "四川麻将（血战到底）",
            VariantKind::Mcr => "国标麻将（MCR）",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariantStatus {
    /// 已实现完整教学与对局支持
    Implemented,
    /// 已预留教学策略，待接入规则预设与引擎检测器
    Planned,
}

impl VariantStatus {
    pub fn label(self) -> &'static str {
        match self {
            VariantStatus::Implemented => "已支持",
            VariantStatus::Planned => "规划中",
        }
    }
}

/// 单个玩法的教学策略档案。
#[derive(Clone, Debug)]
pub struct VariantProfile {
    pub kind: VariantKind,
    pub key: &'static str,
    /// 展示全名
    pub name: &'static str,
    /// 短名（UI 标签 / 切换按钮）
    pub short_name: &'static str,
    /// 对应规则配置 id；规划中的玩法可为 None
    pub ruleset_id: Option<&'static str>,
    pub status: VariantStatus,
    /// 牌张构成说明
    pub tile_set: &'static str,
    /// 规则关键点（教学第一课要讲清的差异）
    pub key_rules: &'static [&'static str],
    /// 教学主线（这个玩法应该先教什么、重心是什么）
    pub stance: &'static str,
    /// 当前教学重点（由浅入深的抓手）
    pub teaching_focus: &'static [&'static str],
    /// 玩法专属策略与易错点
    pub variant_notes: &'static [&'static str],
    /// 防守与控损提示
    pub defense_notes: &'static [&'static str],
    /// 做牌路线优先级
    pub route_priorities: &'static [&'static str],
}

impl VariantProfile {
    pub fn rules(&self) -> Option<&'static RuleConfig> {
        self.ruleset_id.and_then(find_ruleset)
    }

    pub fn has_chicken(&self) -> bool {
        self.rules().map(|r| r.has_chicken()).unwrap_or(false)
    }

    pub fn has_pass_gate(&self) -> bool {
        self.rules().map(|r| r.requires_pass_for_ron()).unwrap_or(false)
    }

    pub fn fan_value(&self, fan_id: &str) -> Option<u32> {
        self.rules().and_then(|r| {
            r.fans
                .iter()
                .chain(r.additives.iter())
                .find(|f| f.id == fan_id)
                .map(|f| f.value)
        })
    }
}

/// 由规则预设推导出的玩法策略说明。
///
/// **单一数据源**：规则数值在 `data/rules/*.toml`，策略文案在这里按预设字段拼出来，
/// 教学页 / 变体卡片 / 路线说明都读这一份——不再为每个预设各写一段静态文案，
/// 预设改番值 / 门槛 / 鸡豆参数后，策略说明会自动跟着变。
#[derive(Clone, Debug)]
pub struct VariantStrategy {
    pub name: String,
    pub short_name: String,
    pub tile_set: String,
    pub key_rules: Vec<String>,
    pub stance: String,
    pub teaching_focus: Vec<String>,
    pub variant_notes: Vec<String>,
    pub defense_notes: Vec<String>,
    pub route_priorities: Vec<String>,
}

fn fan_list(rules: &RuleConfig, ids: &[&str]) -> String {
    ids.iter()
        .filter_map(|id| rules.fan_display(id))
        .collect::<Vec<_>>()
        .join("、")
}

/// 把规则预设翻译成玩法策略（全部数值/开关都读自 `RuleConfig`，不写死）。
pub fn strategy_for_rules(rules: &RuleConfig) -> VariantStrategy {
    let name = rules.name.clone();
    let short_name = name.split('（').next().unwrap_or(&name).trim().to_string();
    let gate = rules.win_gate.min_fan_by_discard;
    let self_gate = rules.win_gate.min_fan_by_self_draw;
    let pass_gate = rules.requires_pass_for_ron();
    let chicken = rules.has_chicken();
    let cfg = &rules.chicken;

    let mut key_rules = Vec::new();
    if pass_gate {
        key_rules.push(if rules.gang.grants_pass {
            format!(
                "无通行证（豆）时点胡需 ≥{} 番、自摸 ≥{} 番；任意杠可获得通行证，有通行证或报听后点胡不限番",
                gate, self_gate
            )
        } else {
            format!("点胡需 ≥{} 番、自摸 ≥{} 番", gate, self_gate)
        });
    } else {
        key_rules.push(format!(
            "和牌门槛：点胡 ≥{} 番、自摸 ≥{} 番（未启用通行证门槛）",
            gate, self_gate
        ));
    }
    if rules.gang.grants_pass {
        key_rules.push(format!(
            "杠（点豆 {} / 闷豆 {} / 转弯豆 {} 倍）可获得通行证；豆分需听牌或和牌后才生效（包杠 {}）",
            rules.gang.dian_dou,
            rules.gang.men_dou,
            rules.gang.zhuanwan_dou,
            if rules.gang.valid_only_when_ting { "开启" } else { "关闭" }
        ));
    } else {
        key_rules.push(format!(
            "杠分：点豆 {} / 闷豆 {} / 转弯豆 {} 倍",
            rules.gang.dian_dou, rules.gang.men_dou, rules.gang.zhuanwan_dou
        ));
    }
    if chicken {
        key_rules.push(format!(
            "鸡牌：幺鸡 {} 番/张、乌骨鸡 {} 番/张；金鸡 {} / {} 番；冲锋鸡 {} / {} 番；责任鸡 {} / {} 番{}",
            cfg.yaoji_fan,
            cfg.wuguji_fan,
            cfg.gold_yaoji_fan,
            cfg.gold_wuguji_fan,
            cfg.chongfeng_yaoji,
            cfg.chongfeng_wuguji,
            cfg.zeren_yaoji,
            cfg.zeren_wuguji,
            if cfg.baoji { "；包鸡开启" } else { "" }
        ));
    }
    if rules.furiten.pass_win_block {
        key_rules.push("过水（同巡禁胡）：能点胡却放弃后，到再次摸牌 / 碰杠前不能再点胡".to_string());
    }
    key_rules.push(format!(
        "{} 个主番 + {} 个附加番；主番取高不重复，附加番可叠加",
        rules.fans.len(),
        rules.additives.len()
    ));

    let stance = match (pass_gate, chicken) {
        (true, true) => "速度优先 + 早下叫保听，再叠加通行证门槛与鸡牌收益做路线取舍".to_string(),
        (true, false) => "速度优先 + 早下叫保听，再叠加点胡门槛做路线取舍".to_string(),
        (false, true) => "速度优先 + 早下叫保听，再叠加鸡牌收益做路线取舍".to_string(),
        (false, false) => "速度优先 + 早下叫保听，再按番值做路线取舍".to_string(),
    };

    let mut teaching_focus = vec![
        "先学向听与快速下叫：平胡速攻是主线，早下叫、别拖到后盘".to_string(),
    ];
    if pass_gate {
        teaching_focus.push(if rules.gang.grants_pass {
            format!(
                "通行证（豆）：无豆平胡只能自摸；能杠就杠，或做 ≥{} 番牌型（{}）",
                gate,
                fan_list(rules, &["da_dui_zi", "dan_diao", "qi_dui"])
            )
        } else {
            format!(
                "点胡门槛：点胡需 ≥{} 番，凑够门槛再下叫（{}）",
                gate,
                fan_list(rules, &["da_dui_zi", "dan_diao", "qi_dui"])
            )
        });
    }
    if chicken {
        teaching_focus.push(
            "鸡牌与查叫：听牌 / 和牌才结算鸡分；未听牌时鸡分会变成赔给听牌者的失血点"
                .to_string(),
        );
    }
    teaching_focus.push(format!(
        "做牌路线：平胡速攻为默认，大牌路线不慢于最快向听才做（{}）",
        fan_list(rules, &["da_dui_zi", "qi_dui", "qing_yi_se"])
    ));

    let mut variant_notes = Vec::new();
    if pass_gate {
        variant_notes.push(format!(
            "无豆时平胡只能自摸，所以「有豆 / ≥{} 番点胡」价值远高于无豆平胡",
            gate
        ));
    }
    variant_notes.push(
        "绝张与大牌路线：大牌路线慢于最快向听 ≥2 步或关键张已绝，立即回到平胡速攻".to_string(),
    );
    if chicken {
        variant_notes.push(format!(
            "鸡牌：留鸡吃鸡分，未听牌时亮鸡可能包给听牌者；首张鸡打出有责任鸡风险（{} / {} 番）",
            cfg.zeren_yaoji, cfg.zeren_wuguji
        ));
    }

    let mut defense_notes = vec![
        "后期同牌类生张点炮率明显高于熟张，中张 > 二八 > 幺九".to_string(),
    ];
    if chicken {
        defense_notes.push("未听牌是鸡分最大失血点，保听牌优先于贪鸡".to_string());
    }
    defense_notes.push("下家做清一色 / 大牌时控制碰牌与出牌节奏，优先打熟张".to_string());

    let mut route_priorities = vec![format!(
        "平胡速攻（默认，{} 番，先下叫）",
        rules.fan_value("ping_hu").max(1)
    )];
    if let Some(d) = rules.fan_display("da_dui_zi") {
        let note = if pass_gate && rules.fan_value("da_dui_zi") >= gate {
            "正好满足点胡门槛"
        } else if pass_gate {
            "点胡需凑门槛或配通行证"
        } else {
            "刻子路线顺路做"
        };
        route_priorities.push(format!("大对子（{}，{}）", d, note));
    }
    let seven = fan_list(rules, &["qi_dui", "long_qi_dui"]);
    if !seven.is_empty() {
        route_priorities.push(format!("七对系（{}）", seven));
    }
    let flush = fan_list(
        rules,
        &[
            "qing_yi_se",
            "qing_qi_dui",
            "qing_da_dui",
            "qing_dan_diao",
        ],
    );
    if !flush.is_empty() {
        route_priorities.push(format!("清一色及组合（{}）", flush));
    }

    VariantStrategy {
        name,
        short_name,
        tile_set: rules.tile_set_summary(),
        key_rules,
        stance,
        teaching_focus,
        variant_notes,
        defense_notes,
        route_priorities,
    }
}

fn profiles() -> &'static [VariantProfile] {
    static PROFILES: OnceLock<Vec<VariantProfile>> = OnceLock::new();
    PROFILES.get_or_init(|| {
        vec![
            VariantProfile {
                kind: VariantKind::Zhuaji,
                key: "zhuaji_guiyang",
                name: "贵州捉鸡麻将（贵阳）",
                short_name: "贵州捉鸡",
                ruleset_id: Some("zhuaji_guiyang"),
                status: VariantStatus::Implemented,
                tile_set: "108 张（万 / 筒 / 条，无字牌）；不能吃，可碰、杠",
                key_rules: &[
                    "无通行证（豆）时，平胡点胡不合法，只能自摸；点胡需 ≥5 番或报听 / 有豆",
                    "杠（明杠 / 暗杠 / 补杠）可拿通行证；豆分需听牌或和牌后生效（包杠）",
                    "幺鸡 / 乌骨鸡 / 翻牌鸡 / 金鸡 / 冲锋鸡 / 责任鸡 / 包鸡",
                    "10 万局实测：平胡占和牌 86.7%；听牌未和场均 -0.29，未听牌 -13.27",
                ],
                stance: "速度优先 + 早下叫保听，再叠加通行证门槛与鸡牌收益做路线取舍",
                teaching_focus: &[
                    "先学向听与快速下叫：平胡速攻是主线，早下叫（≤8 弃牌）和牌率 48.5%",
                    "通行证（豆）：无豆平胡只能自摸；能杠就杠，或做 ≥5 番（大对子 / 单钓 / 七对）",
                    "鸡牌与查叫：听牌 / 和牌才结算鸡分；未听牌鸡分场均 -8.90，是最大失血点",
                    "做牌路线：平胡速攻为默认，七对 / 大对子 / 清一色不慢于最快向听才做",
                ],
                variant_notes: &[
                    "无豆时平胡只能自摸，所以「有豆 / ≥5 番点胡」价值远高于无豆平胡",
                    "绝张与大牌路线：大牌路线慢于最快向听 ≥2 步或关键张已绝，立即回到平胡速攻",
                    "鸡牌：留鸡吃鸡分，未听牌时亮鸡可能包给听牌者；首张鸡打出有责任鸡风险",
                ],
                defense_notes: &[
                    "后期同牌类生张点炮率约为熟张的 1.6–2.3 倍，中张 > 二八 > 幺九",
                    "起手 3 向听以上先控损；未听牌是鸡分最大失血点（场均 -8.90）",
                    "下家做清一色 / 大牌时控制碰牌与出牌节奏，优先打熟张",
                ],
                route_priorities: &[
                    "平胡速攻（默认，1 番，先下叫）",
                    "大对子（5 番，正好无豆可点胡）",
                    "七对 / 龙七对（10 / 20 番）",
                    "清一色及组合（清七对 / 清大对 / 清单钓，15–30 番）",
                ],
            },
            VariantProfile {
                kind: VariantKind::Sichuan,
                key: "sichuan_blood_battle",
                name: "四川麻将（血战到底）",
                short_name: "川麻",
                ruleset_id: None,
                status: VariantStatus::Planned,
                tile_set: "108 张（万 / 筒 / 条，无字牌）；不能吃，可碰、杠",
                key_rules: &[
                    "开局定缺：必须打光缺门花色才能胡牌",
                    "血战到底：一家胡牌后继续打，直到剩最后一家或牌墙摸完",
                    "刮风下雨（杠分）+ 查叫 / 查花猪",
                ],
                stance: "定缺与缺门防守优先；血战到底要算「点炮风险 × 多家和牌」，速度与控损并重",
                teaching_focus: &[
                    "先教定缺：根据起手牌型选缺门，缺门牌优先打光",
                    "教血战到底的生存逻辑：别人和牌后仍要继续，防守不是可选项",
                    "番型与收益：清一色 / 七对 / 大对子 / 清一色带根等",
                    "查叫与花猪：未听牌赔付与缺门违规的代价",
                ],
                variant_notes: &[
                    "定缺不是随便选：优先缺张数最少、对子最少、搭子最少的花色",
                    "缺门牌先打，但注意熟张 / 生张与下家需求",
                    "血战到底中后期以免炮和保听优先于贪大牌",
                ],
                defense_notes: &[
                    "有人定缺某门 → 该门牌通常较安全但也要防清一色对手",
                    "多家未和时点炮成本更高，后期生张危险度上升",
                ],
                route_priorities: &[
                    "定缺后平胡速攻 / 缺门线",
                    "清一色（同花色集中且不慢于最快向听）",
                    "七对 / 龙七对",
                    "大对子（碰牌顺、副露多）",
                ],
            },
            VariantProfile {
                kind: VariantKind::Mcr,
                key: "mcr",
                name: "国标麻将（MCR）",
                short_name: "国标",
                ruleset_id: None,
                status: VariantStatus::Planned,
                tile_set: "144 张（万 / 筒 / 条 + 风牌 / 箭牌 + 花牌）；可吃、碰、杠",
                key_rules: &[
                    "8 番起和：和牌番数不足 8 番不能胡",
                    "81 个番种与不重复原则：同一牌型取最高组合",
                    "花牌补花；计分制（自摸三家付、点炮一家付）",
                ],
                stance: "以 8 番门槛倒推路线：先凑番种组合，再谈速度；字牌与门清 / 副露取舍是核心",
                teaching_focus: &[
                    "先教 8 番起和：每个决定都要问「现在几番、离 8 番差多少」",
                    "教番种组合：不重复原则、高番与低番叠加、门清与副露的番差",
                    "教字牌与花牌：字牌搭子 / 对子 / 刻子的价值与安全度",
                    "教读牌与防守：中张危险度、现物、对手副露与花色判断",
                ],
                variant_notes: &[
                    "先规划番种路线再拆牌；为凑 2 番而破坏 8 番路线是常见错误",
                    "门清有额外番值，副露会降番；吃碰前先算番数账",
                    "字牌不是废牌：风箭对子 / 刻子常是高番组合的关键",
                ],
                defense_notes: &[
                    "后期生张中张危险度高；现物与字牌安全度要结合对手副露判断",
                    "对手做大牌（清一色 / 混一色 / 碰碰和）时优先打现物与已断张",
                ],
                route_priorities: &[
                    "先按起手牌定 8 番组合方向（清一色 / 混一色 / 碰碰和 / 七对）",
                    "门清路线（平和 + 一杯口 / 二杯口 / 断幺等）",
                    "副露路线（役牌 / 混一色 / 碰碰和）",
                    "特殊牌（十三幺 / 七对 / 全不靠）仅在起手极集中时考虑",
                ],
            },
        ]
    })
}

/// 全部玩法档案（已实现在前，规划中在后）。
pub fn all_profiles() -> &'static [VariantProfile] {
    profiles()
}

/// 当前默认玩法（贵州捉鸡）。
pub fn current_profile() -> &'static VariantProfile {
    all_profiles()
        .iter()
        .find(|p| p.status == VariantStatus::Implemented)
        .expect("至少需要一个已实现的玩法档案")
}

/// 按规则配置 id 查找玩法档案；`zhuaji_*` 预设归入贵州捉鸡。
pub fn profile_for_ruleset(ruleset_id: &str) -> Option<&'static VariantProfile> {
    all_profiles().iter().find(|p| {
        p.ruleset_id == Some(ruleset_id)
            || (p.kind == VariantKind::Zhuaji && ruleset_id.starts_with("zhuaji_"))
    })
}

pub fn profile_by_key(key: &str) -> Option<&'static VariantProfile> {
    all_profiles().iter().find(|p| p.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{builtin_rulesets, default_ruleset};

    #[test]
    fn current_profile_matches_default_ruleset() {
        let p = current_profile();
        assert_eq!(p.kind, VariantKind::Zhuaji);
        assert_eq!(p.status, VariantStatus::Implemented);
        assert_eq!(p.ruleset_id, Some(default_ruleset().id.as_str()));
        assert!(p.has_chicken());
        assert!(p.has_pass_gate());
        assert!(!p.teaching_focus.is_empty());
        assert!(!p.route_priorities.is_empty());
        assert!(!p.defense_notes.is_empty());
        // 所有内置规则预设都应能映射到玩法档案
        for r in builtin_rulesets() {
            assert!(
                profile_for_ruleset(&r.id).is_some(),
                "规则 {} 没有对应玩法档案",
                r.id
            );
        }
    }

    #[test]
    fn strategy_text_is_derived_from_ruleset_values() {
        let online = crate::rules::find_ruleset("zhuaji_guiyang_online").unwrap();
        let s = strategy_for_rules(online);
        assert_eq!(s.name, "贵阳捉鸡（线上兼容）");
        assert!(
            s.key_rules
                .iter()
                .any(|r| r.contains("点胡需 ≥5 番") && r.contains("自摸 ≥1 番")),
            "{:?}",
            s.key_rules
        );
        assert!(s.variant_notes.iter().any(|r| r.contains("≥5 番")));
        assert!(s.route_priorities.iter().any(|r| r.contains("七对")));

        // 关掉鸡牌后，策略里不再出现鸡牌规则条目
        let mut no_chicken = online.clone();
        no_chicken.chicken = Default::default();
        let s2 = strategy_for_rules(&no_chicken);
        assert!(!s2.key_rules.iter().any(|r| r.contains("鸡牌")));
        assert!(!s2.stance.contains("鸡牌"));
    }

    #[test]
    fn planned_variants_have_strategy_and_future_rules() {
        let planned: Vec<_> = all_profiles()
            .iter()
            .filter(|p| p.status == VariantStatus::Planned)
            .collect();
        assert_eq!(planned.len(), 2);
        let kinds: Vec<_> = planned.iter().map(|p| p.kind).collect();
        assert!(kinds.contains(&VariantKind::Sichuan));
        assert!(kinds.contains(&VariantKind::Mcr));
        for p in planned {
            assert!(p.ruleset_id.is_none());
            assert!(!p.key_rules.is_empty());
            assert!(!p.teaching_focus.is_empty());
            assert!(!p.stance.is_empty());
        }
    }
}
