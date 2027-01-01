# 麻将高手成长学习软件 — 详细设计文档

> 版本：v0.1（2026-12-29）
> 定位：面向"从入门到高段位"的麻将学习软件，桌面（Windows / macOS）+ Android
> 首发规则：贵州捉鸡麻将（贵阳基准），架构上预留四川麻将、国标麻将（MCR）扩展位
> 技术栈：Tauri 2 + Rust（纯引擎 crate）+ Vue 3 / TypeScript

---

## 0. 结论摘要

1. **技术选型可行，采用**：`Tauri 2 + Rust 核心引擎 + Vue3/TS`。本产品是"计算密集、渲染轻量"的学习工具（向听、进张、番型识别、弃牌评估、对手推断全部在毫秒级完成），WebView 渲染瓶颈几乎不存在；一套代码覆盖 Windows / macOS / Android，且 Rust 引擎与 Tauri 进程内直调，无 FFI 胶水。
2. **关键约束先定死**：所有麻将逻辑（规则、状态机、算番、结算、分析、AI）放在**不依赖 Tauri 的纯 Rust crate** `mahjong-core` 中，Tauri 薄壳只做命令转发与序列化。这样 Core 可单测、可 benchmark、未来可编译 WASM / 供其他端复用。
3. **规则必须数据驱动，默认口径按通例锁定**：贵州捉鸡本身存在地区/平台口径差异（定缺、番值、通行证、鸡/豆细节），且后续要接川麻、国标。用 `RuleSet trait + RuleConfig（TOML 预设）+ 番型检测器注册表` 建模；默认 preset 一律取认可度最高的通用标准（贵阳捉鸡通例，见 §2.5 决策表），地方/平台变体走兼容 preset，再逐步加 `sichuan`、`mcr` preset。
4. **核心难点排序**：
   - 番型判定与冲突消解（捉鸡简单，国标最难：81 番 + "不计"规则 + 取最高）；
   - 打牌优先级（多目标：速度 / 番型 / 防守 / 鸡牌期望，且必须给出可解释理由）；
   - 对手手牌推断（研究性最强，分阶段：确定性约束 → 启发式规则 → 采样/模型）；
   - Android 端构建链（用 M0 里程碑尽早验证，避免后期踩坑）。
5. **合规**：纯学习/训练工具，仅使用虚拟积分与"番数/分数"，不涉及真钱、下注、房卡等任何赌博元素。

---

## 1. 产品范围与学习闭环

### 1.1 核心能力 → 模块映射

| 用户能力诉求 | 对应模块 | 前台呈现 |
| --- | --- | --- |
| 随机发牌，这手牌适合做什么牌型、多少番 | `deal` + `fan_potential` + `hand_analysis` | "随机牌局"页：发牌后右侧分析面板 |
| 胡牌类型有哪些 | `tenpai`（听牌集合）+ `decompose`（胡牌拆解） | 听牌列表：每张和牌 × 番型 × 番数 |
| 打牌优先级 | `advisor::discard` | 手牌上方推荐标记 + 候选评分表 + 理由 |
| 根据别人打出的牌判断对方手牌 | `opponent`（硬约束 + 启发式 + 采样） | 每个对手的"疑似牌型 / 危险牌 / 证据链" |
| 成长为高段位 | 题库、对局演练、复盘、错题本、成长体系 | 练习 / 演练 / 复盘 / 我的 |

### 1.2 MVP 范围（第一期）

- 贵州捉鸡（贵阳基准）完整单机规则：发牌、摸打、碰、杠（点/暗/补）、胡、独胜结算、查叫、捉鸡结算、豆分、通行证。
- 随机牌局分析：向听、进张、听牌、番型潜力、打牌优先级（含解释）。
- 牌型图鉴（番型/鸡/豆 图文）。
- 人机对局演练（3 个启发式 bot）+ 提示抽屉。
- 本地档案与错题记录。

### 1.3 非目标（本期不做）

- 联网对战、账号体系、云同步；真实货币/任何博弈变现；观战/直播；iOS（架构不排斥，本期不投入）。
- 国标 81 番完整版（M4 里程碑）。

---

## 2. 规则建模：先贵州捉鸡，后川麻 / 国标

### 2.1 为什么先做规则抽象

三套规则的差异不在"算法"而在"规则参数与流程"：

| 维度 | 贵州捉鸡（贵阳） | 四川麻将（血战/血流） | 国标 MCR |
| --- | --- | --- | --- |
| 牌池 | 108（万筒条） | 108（万筒条） | 144（含风箭 + 8 花） |
| 吃 | 否 | 否 | 是 |
| 定缺 | 多数线上版要求缺一门（可配置） | 必须定缺 | 无 |
| 和牌门槛 | 通行证/最低番（见 §2.3） | 无番限制（按倍数） | ≥8 番 |
| 胡牌方式 | 独胜制 | 血战：胡后退出继续打，最多 3 家 | 单局单胡（可一炮多响按规则） |
| 计分模型 | 番/倍 + 鸡分 + 豆分 | 倍数（封顶、刮风下雨、退税） | 81 番分 + 不计原则 |
| 特殊机制 | 鸡（幺鸡/乌骨鸡/翻牌鸡/金鸡/冲锋鸡/责任鸡/包鸡）、豆（杠=通行证）、查叫 | 定缺、查花猪、查大叫、血战/血流 | 门风圈风、花牌、组合龙/全不靠/七星不靠/十三幺、8 番起和 |

因此把"变化的部分"下沉为配置与检测器，把"不变的部分"（牌、手牌、拆解、向听、进张、听牌、弃牌评分框架）做成共享能力。

### 2.2 抽象结构

```rust
// crates/mahjong-core/src/rules/mod.rs（草案）
pub trait RuleSet: Send + Sync {
    fn id(&self) -> &'static str;               // "zhuaji_guiyang" | "sichuan_xuezhan" | "mcr"
    fn config(&self) -> &RuleConfig;

    /// 动作是否合法（吃/碰/杠/胡/过/定缺/报听…）
    fn legal_actions(&self, table: &TableState, seat: Seat) -> Vec<Action>;
    fn validate(&self, table: &TableState, action: &Action) -> Result<(), RuleError>;

    /// 胡牌判定（含规则门槛：番数下限、通行证、自摸/点胡差异）
    fn try_win(&self, ctx: &WinContext) -> Option<WinResult>;

    /// 算番 + 计分（返回可解释的 ScoreSheet）
    fn score(&self, ctx: &ScoreContext) -> ScoreSheet;

    /// 状态推进（摸打/碰杠/结算/黄牌查叫…），返回产生的事件流
    fn apply(&self, table: &mut TableState, action: Action) -> Vec<GameEvent>;

    /// 局末结算（捉鸡结算 / 血战结算 / 国标结算）
    fn settle(&self, table: &TableState) -> Settlement;

    /// 番种目录（供图鉴、解释、AI 使用）
    fn fan_catalog(&self) -> &FanCatalog;

    /// 分析器扩展点（向听/进张/潜力默认实现，规则可覆盖特殊牌型）
    fn special_shanten(&self, _hand: &HandView) -> Option<u8> { None }
}
```

`RuleConfig` 用 TOML 预设落地（`rules/zhuaji_guiyang.toml`），改规则不改代码：

```toml
id = "zhuaji_guiyang"
name = "贵阳捉鸡麻将"
tiles = { suits = ["m", "p", "s"], honors = false, copies = 4, flowers = 0 }
players = 4
allow_chi = false
allow_peng = true
allow_gang = true

# 定缺：贵阳通例不做定缺（定缺属川麻机制；地方牌桌自加时改为 "DeclareAtStart"）
missing_suit = "None"

# 胡牌门槛（通行证：无豆点胡须 ≥5 番，自摸不限；有豆点胡不限番）
[win_gate]
by_discard = { mode = "pass_or_min_fan", pass_flag = "has_gang", min_fan = 5 }
by_self_draw = { mode = "any_fan", min_fan = 1 }

# 胡牌形态：SingleWinner（独胜制；一炮多响按下家优先截胡）
win_mode = "SingleWinner"
multi_win_policy = "nearest_clockwise"

# 番种（贵阳通例口径，取值依据见 §2.5 决策表）
[[fans]]
id = "tian_hu"        name = "天胡"       value = 30  additive = false
[[fans]]
id = "qing_long_qi_dui" name = "清龙背（清龙七对）" value = 30  excludes = ["qing_yi_se", "long_qi_dui", "qi_dui"]
[[fans]]
id = "di_hu"          name = "地胡"       value = 20
[[fans]]
id = "san_di_long"    name = "三地龙"     value = 40  excludes = ["di_long", "shuang_di_long"]
[[fans]]
id = "shuang_di_long" name = "双地龙"     value = 30  excludes = ["di_long", "san_di_long"]
[[fans]]
id = "di_long"        name = "地龙"       value = 20  excludes = ["shuang_di_long", "san_di_long"]
[[fans]]
id = "qing_qi_dui"    name = "清七对"     value = 20  excludes = ["qing_yi_se", "qi_dui"]
[[fans]]
id = "long_qi_dui"    name = "龙七对"     value = 20  excludes = ["qi_dui"]
[[fans]]
id = "qing_dan_diao"  name = "清单钓"     value = 20  excludes = ["qing_yi_se", "dan_diao"]
[[fans]]
id = "qing_da_dui"    name = "清大对"     value = 15  excludes = ["qing_yi_se", "da_dui_zi"]
[[fans]]
id = "dan_diao"       name = "单钓"       value = 10  excludes = ["da_dui_zi"]
[[fans]]
id = "qing_yi_se"     name = "清一色"     value = 10
[[fans]]
id = "qi_dui"         name = "七对"       value = 10
[[fans]]
id = "da_dui_zi"      name = "大对子"     value = 5
[[fans]]
id = "ping_hu"        name = "平胡"       value = 1
# 附加（可叠加）
[[additives]]
id = "zi_mo"          name = "自摸"       value = 1
[[additives]]
id = "gang_shang_hua" name = "杠上开花"   value = 1
[[additives]]
id = "qiang_gang_hu"  name = "抢杠胡"     value = 1
[[additives]]
id = "gang_shang_pao" name = "杠上炮"     value = 1
[[additives]]
id = "lian_zhuang"    name = "连庄"       value = 1   stackable = true
[[additives]]
id = "bao_ting"       name = "报听"       value = 10

# 鸡牌（捉鸡）
[chicken]
yaoji          = { tile = "s1", fan = 1, gold_fan = 2 }        # 幺鸡 = 1 条
wuguji         = { tile = "p8", fan = 2, gold_fan = 4 }        # 乌骨鸡 = 8 筒
reveal_after_win = true                                        # 胡牌后翻牌墙顶指示牌定捉鸡牌（同花色 +1，9→1）
next_tile_fan  = 1                                             # 翻牌鸡：每张 1 番
chongfeng      = { yaoji = 3, wuguji = 6 }                     # 冲锋鸡：本局首张打出者计 +3 / +6 番
zeren          = { yaoji = 2, wuguji = 4, replaces_chongfeng = true } # 被碰/杠则转责任鸡：打出者赔碰/杠者 2 / 4 番，不再计冲锋番
baoji          = true                                          # 包鸡：未听者已亮出的幺鸡/乌骨鸡赔给听牌者
requires_ting  = true                                          # 听牌后鸡牌才生效

# 豆（杠）
[gang]
dian_dou      = { fan_mult = 1, payer = "discarder" }          # 点豆：放杠者付 1× 底分
men_dou       = { fan_mult = 2, payer = "all_others" }         # 闷豆：其他三家各付 2× 底分
zhuanwan_dou  = { fan_mult = 3, payer = "all_others" }         # 转弯豆（补杠）：其他三家各付 3× 底分
hanbao_dou    = { fan_mult = 0, grants_pass = true }           # 憨包豆：不赢分但给通行证
pass_flag     = "any_gang"                                     # 通行证 = 任意杠
quanshao_on_kong_pao = true                                    # 杠上炮：点炮者鸡/豆全烧
baojia_on_rob_kong   = true                                    # 抢杠胡：被抢者包三家、鸡/豆全烧
valid_only_when_ting = true                                    # 豆分须听牌/胡牌后结算，否则不计（包杠）

# 结算
[settlement]
base = 1
self_draw_multiplier = 2                                       # 自摸：每家按基础分 ×2
lian_zhuang_stackable = true                                   # 连庄 +1 番可逐庄叠加
```

### 2.3 贵阳捉鸡默认预设（通例口径）

> 口径来源：以贵阳通例为准——知乎高赞《贵阳捉鸡麻将规则和打法》（2024 年贵阳本地发布）、百度百科《贵阳捉鸡麻将》、多篇贵阳捉鸡指南的"基准版本"综述（108 张、只碰杠不吃、独胜制、豆豆通行证、翻牌定鸡、**不做定缺**）。平台/地方变体不删除，用兼容 preset 覆盖（§2.5）。

- **牌**：108 张（万/筒/条 各 1-9×4），无字牌、无花牌；4 人；庄 14 张、闲 13 张，牌墙余 55 张（108 − 13×4 − 1）。
- **动作**：摸、打、碰、杠（点杠/暗杠/补杠）、胡、过；不可吃；不做定缺。
- **庄与连庄**：首局随机定庄；胡牌者接庄；流局庄家连庄；连庄 +1 番（可逐庄叠加）。
- **通行证（豆）**：任意杠（点/暗/补，含憨包豆）获得"通行证"；无通行证时**点胡**只能胡 ≥5 番（大对子及以上），**自摸**任意番型可胡；有通行证任意番型可点胡。
- **过水（同巡禁胡）**：能点胡却选择「过」后，在本人再次摸牌 / 碰杠之前不能再点胡（也不抢杠），自摸不受限；配置项 `[furiten] pass_win_block`（两套预设默认开启），对局界面以「过水」标签提示。
- **独胜制**：一局一个赢家，胡牌即进入捉鸡结算；一炮多响按"出牌者逆时针最近一家"截胡。
- **鸡**：

| 项目 | 通例口径（默认值） |
| --- | --- |
| 常鸡 | 幺鸡（1 条）1 番/张；乌骨鸡（8 筒）2 番/张 |
| 翻牌鸡（捉鸡） | 胡牌后翻开牌墙顶指示牌，同花色 +1（9→1）为鸡牌，每张 1 番/张 |
| 金鸡 | 翻出的指示牌恰好使鸡牌为 1 条 / 8 筒 时，常鸡升级：金幺鸡 2 番/张、金乌骨鸡 4 番/张 |
| 冲锋鸡 | 本局最先打出的幺鸡/乌骨鸡：打出者计 冲幺鸡 +3 番、冲乌骨鸡 +6 番 |
| 责任鸡 | 冲锋牌若被碰/杠走：转为责任鸡——打出者额外赔碰/杠者 幺鸡 2 番、乌骨鸡 4 番，不再计冲锋番 |
| 包鸡 | 有人胡牌时，未听牌玩家已亮出（打出/碰/杠）的幺鸡、乌骨鸡按其分数赔给听牌玩家 |
| 生效条件 | 鸡牌仅在听牌/胡牌后生效；未听牌者按包鸡/查叫反赔 |

- **番型表（默认取值）**：

| 类别 | 番种 | 番值 | 互斥（"不计"） |
| --- | --- | --- | --- |
| 主番 | 天胡（庄家起手即胡） | 30 | 与其他主番取高 |
| 主番 | 清龙背（清一色 + 龙七对） | 30 | 不计 清一色、龙七对、七对 |
| 主番 | 地胡（闲家首巡自摸/胡庄家首张） | 20 | 与其他主番取高 |
| 主番 | 地龙（标准型，暗手含一整副未杠出的四张同牌/根） | 20 | 与双/三地龙取高；可叠清一色 +10 |
| 主番 | 双地龙（标准型，暗手含两组四归一） | 30 | 不与地龙叠加；可叠清一色 +10 |
| 主番 | 三地龙（标准型，暗手含三组四归一） | 40 | 不与地龙叠加；可叠清一色 +10 |
| 主番 | 清七对（清一色 + 七对） | 20 | 不计 清一色、七对 |
| 主番 | 龙七对（七对且含四归一，未杠未碰） | 20 | 不计 七对、不计根 |
| 主番 | 清单钓（清一色 + 单钓） | 20 | 不计 清一色、单钓 |
| 主番 | 清大对（清一色 + 大对子） | 15 | 不计 清一色、大对子 |
| 主番 | 单钓（副露 4 组、暗手单吊将） | 10 | 不计 大对子 |
| 主番 | 清一色 | 10 | — |
| 主番 | 七对 | 10 | — |
| 主番 | 大对子（4 刻子/杠 + 将） | 5 | — |
| 主番 | 平胡 | 1 | 未命中其他主番时才计 |
| 附加 | 自摸 | 1 | 可叠加；结算时每家按基础分 ×2 |
| 附加 | 杠上开花 | 1 | 可叠加 |
| 附加 | 抢杠胡 | 1 | 可叠加；被抢者包三家、鸡/豆全烧 |
| 附加 | 杠上炮 | 1 | 可叠加；点炮者鸡/豆全烧 |
| 附加 | 连庄 | 1 | 可逐庄叠加 |
| 附加 | 报听 | 10 | 首巡听牌可报听；此后摸打不换牌、不杠；可无豆平胡；被杀报方额外赔 10 番给胡牌者 |
| 附加 | 海底捞月 | 1 | 摸到牌墙最后一张牌自摸和牌 |
| 附加 | 河底捞鱼 | 1 | 和牌张是牌墙最后一张打出的弃牌 |

- **豆分（杠）**：点豆（明杠）= 放杠者付 1×底分；闷豆（暗杠）= 其他三家各付 2×底分；转弯豆（补杠）= 其他三家各付 3×底分；憨包豆（摸到杠牌即杠）不赢分但仍给通行证；豆分须听牌/胡牌后结算，未听/未胡不计（包杠）；热炮（杠上炮）= 点炮者鸡/豆全烧并 +1 番；抢杠胡 = 被抢者包三家、鸡/豆全烧并 +1 番。
- **查叫（黄牌流局）**：无人胡牌时亮牌判听：四人全听或全未听 → 平局（庄家连庄）；部分听 → 未听牌者分别向每个听牌者赔付其"听牌型番值"（无豆平胡听牌按 1 番计），同时未听者已亮出的鸡按包鸡赔给听牌者。
- **结算公式（学习软件展示）**：`胡牌分 =（主番 + 附加番）× 底分`（自摸时每家 ×2）；`豆分 + 鸡分` 另按项累加；底分固定为 1，全部以"番"呈现，不设充值/房卡/真钱入口。

### 2.4 扩展位：川麻 / 国标如何落到同一抽象

| 扩展点 | 四川（血战/血流） | 国标 MCR |
| --- | --- | --- |
| 牌池 | `honors=false, flowers=0`（同 108） | `honors=true, flowers=8`（144） |
| 动作 | `allow_chi=false` + 定缺 `DeclareAtStart` | `allow_chi=true` |
| 门槛 | `win_gate = any`（无番限制，按倍数） | `win_gate.by_any = min_fan(8)` |
| 多胡 | `win_mode = BloodBattle`（胡后进入已胡态、牌桌继续、最多 3 家） | `SingleWinner` + 规则化一炮多响 |
| 计分 | `FanValue::Multiplier` + 封顶 + 刮风下雨/退税 | `FanValue::Points` + 不计原则（`excludes`/全局冲突表） |
| 特种判定 | 定缺花色、查大叫/查花猪、根 | 组合龙、全不靠、七星不靠、十三幺、连七对、门风/圈风、花牌 |
| 结算 | `BloodBattleSettlement` | `McrSettlement` + 段位分 |

实现策略：`mahjong-core` 中 `decompose` / `shanten` / `tenpai` 走通用实现 + 规则钩子（`special_forms` 列表：标准型、七对、十三幺、全不靠/七星不靠、组合龙）；番种检测器以枚举 `Detector` 注册，捉鸡约 20 个、国标 81 个，按规则裁剪。

### 2.5 通例口径决策表（已锁定：通用标准、认可度最高优先）

> 原则：同一参数存在多个地区/平台口径时，取**流传最广、被百度百科 / 知乎高赞规则 / 多篇贵阳捉鸡指南一致记载**的"贵阳通例"为默认值；其余口径不删除，以 `data/rules/*.toml` 兼容 preset 保留。下表即默认 preset `zhuaji_guiyang` 的固化取值，直接写入 golden tests。

| # | 参数 | 采用值（默认 preset） | 依据 |
| --- | --- | --- | --- |
| 1 | 定缺 | **不做定缺**（胡牌不要求缺门） | 贵阳通例明确不做定缺，定缺是川麻机制；多篇指南对比表亦标注"定缺 ❌" |
| 2 | 番值表 | 天胡 30、清龙背 30、地胡 20、地龙 20（双地龙 30 / 三地龙 40，叠清一色再 +10）、清七对 20、龙七对 20、清单钓 20、清大对 15、单钓 10、清一色 10、七对 10、大对子 5、平胡 1；附加：自摸 1、杠上开花 1、抢杠胡 1、杠上炮 1、连庄 1、报听 10、海底捞月 1、河底捞鱼 1 | 知乎高赞完整规则（2024·贵阳本地发布）与百度百科口径一致；地龙取线上指南口径（标准型暗手四归一/根，七对含四归一仍走龙七对/清龙背）；海底/河底为常见补充口径；平台变体（天胡 33 / 地胡 23 / 清七对 17 / 七对 7 等）保留为 `zhuaji_guiyang_online` |
| 3 | 自摸 | 计自摸 +1 番；结算每家按基础分 ×2 | 多篇线上/线下规则一致 |
| 4 | 通行证 | 任意杠（点/暗/补，含憨包豆）得通行证；无豆点胡须 ≥5 番（大对子及以上），自摸不限；有豆点胡不限番 | 知乎 / 百科 / 指南一致 |
| 5 | 查叫 | 黄牌亮牌：全员听或全员未听 → 平局；部分听 → 未听者向每个听牌者赔其"听牌型番值"；未听者已亮出的鸡另按包鸡赔付 | 百度百科 / 知乎问答结算条款（"先计算叫牌玩家手中牌的番值，没叫牌的玩家分别给每个叫牌玩家对应的番值"） |
| 6 | 冲锋鸡 / 责任鸡 | 加分制：本局首张幺鸡/乌骨鸡打出者计 +3 / +6 番；若被碰/杠 → 转责任鸡：打出者额外赔碰/杠者 2 / 4 番，不再计冲锋番 | 知乎高赞规则第七、八节；备选"未碰减 1 / 责任转移"口径保留为兼容 preset |
| 7 | 一炮多响 | 独胜制：出牌者逆时针最近一家截胡 | 独胜制的自然约定（无人截胡时不存在双响） |
| 8 | 报听 / 杀报 | 启用：庄起手或闲家首摸听牌可报听（此后摸打不换牌、不杠），可无豆平胡，报听 +10 番；被杀报方额外赔 10 番给胡牌者 | 知乎 / 百科一致 |
| 9 | 全烧 | 杠上炮：点炮者鸡分/豆分全烧并 +1 番；抢杠胡：被抢者包三家、鸡/豆全烧并 +1 番 | 知乎规则第三节第 6/7 条 |
| 10 | 庄 / 连庄 | 首局随机；胡牌者接庄；流局庄家连庄；连庄 +1 番可叠加 | 知乎 / 百科 |
| 11 | 鸡的生效 | 鸡分仅听牌/胡牌者生效；未听者已亮出的幺鸡/乌骨鸡按包鸡赔给听牌者 | 知乎 / 百科 |
| 12 | 底分 | 学习软件固定 1 分 = 1 番，全部用虚拟番数呈现 | 产品定位（不涉及真钱） |
| 13 | 过水 / 海底 | 过水：能点胡却放弃后，到本人再次摸牌 / 碰杠前不能再点胡（不限制自摸）；海底捞月：自摸牌墙最后一张 +1 番；河底捞鱼：胡牌墙最后一张弃牌 +1 番 | 常见贵阳 / 川麻补充口径；配置化 `[furiten]` 与 additive，两套预设同时启用；最后一张牌在牌桌显示「海底牌 / 河底弃牌」标记 |

**后续规则同原则**：四川麻将取「血战到底」通用版（定缺、只碰杠不吃、胡后退出继续打、查大叫/查花猪、倍数封顶）；国标取「国标麻将官方规则（MCR，81 番、8 番起和、五大计番原则）」。地方变体一律走兼容 preset（改 toml，不改引擎代码）。

---

## 3. 技术选型与总体架构

### 3.1 选型结论与对比

| 方案 | 优点 | 代价 / 风险 | 结论 |
| --- | --- | --- | --- |
| **Tauri 2 + Rust Core + Vue3/TS** | 桌面/Android 共用一套 UI 与 Rust 引擎；进程内调用无 FFI 胶水；包体小、内存低；Web 生态做牌桌/图表/复盘快 | Android 依赖系统 WebView（需测旧机）；牌面动效上限低于原生；需 `cargo-ndk`/Android SDK | **采用** |
| Flutter + Rust（flutter_rust_bridge） | 移动端 UI 一致性强、动画顺滑 | 多一层 Rust↔Dart 绑定与构建链；桌面端与移动端打包成本更高 | 备选（若后期动画/触控要求苛刻再评估） |
| Compose Multiplatform + Rust | Kotlin 统一、桌面体验好 | 需 JNI/UniFFI 绑定；iOS 侧生态弱；团队要维护第二语言 | 不采用 |
| Rust（egui / iced / Slint）+ 自绘 | 单语言 | 中文排版、复杂列表/图表、无障碍、移动端手势支持弱，UI 开发效率低 | 不采用 |

> 说明：本产品的计算量（见 §8 性能预算）远高于渲染量，UI 层以"信息卡片 + SVG 牌面 + 少量动效"为主，WebView 足够；真正需要性能的 AI 与搜索全部在 Rust 线程。

### 3.2 分层架构

```
┌──────────────────────── 前端 src (Vue3 + TS + Vite) ─────────────────────────────────────┐
│ 页面: 随机牌局分析 / 对局演练 / 牌型图鉴 / 复盘 / 我的成长                                   │
│ 组件: 牌桌 TileBoard · 牌面 Tile(SVG) · 分析面板 AnalysisPanel · 推荐卡 AdviceCard          │
│       Scoring 计分单 · 对手推断 OpponentPanel · 鸡豆追踪 ChickenTracker                      │
│ 状态: Pinia store（只存视图态，牌局真值始终在 Rust 侧）                                      │
└───────────────▲──────────────── invoke<T>(cmd) / event 推送 ───────────────┬───────────────┘
                │                                                          │
┌───────────────┴──────────────── Tauri 2 壳 src-tauri ────────▼────────────────────────────┐
│ command 层（薄）: serde 参数/返回值、错误映射、AppState<Mutex<Session>>、异步 spawn_blocking │
│ 能力: 文件/本地 SQLite、窗口与菜单、Android 生命周期                                        │
└──────────────────────────────────★ 纯 Rust 依赖 ★──────────────────────────────────────────┘
┌──────────────────────────── crates/mahjong-core（无 IO / 无 Tauri）───────────────────────┐
│ tile · wall · rng(dealt seed) · table(状态机) · event · rules(zhuaji/sichuan/mcr)          │
│ decompose · shanten · ukeire · tenpai · fan(检测器+冲突消解) · score · settlement           │
│ advisor: discard 评分 / 路线规划 / 鸡牌期望 / 危险度                                         │
│ opponent: 硬约束 · 启发式证据链 · 采样(Monte Carlo determinization)                          │
│ bots: Random / ShantenBot / HeuristicBot · sim(self-play) · drill(出题) · replay(复盘)      │
└───────────────────────────────────────────────────────────────────────────────────────────┘
                                 │ rusqlite
                       本地 SQLite（档案 / 进度 / 错题 / 回放 / 设置）
```

设计约束：

- 前端不实现任何麻将规则，仅渲染 `TableSnapshot` 与调用 command；避免双份规则漂移。
- 每个 command 接收/返回 `*View` DTO（`#[derive(Serialize, Deserialize, specta::Type)]`），由 `tauri-specta` 生成 TS 类型，保证前后端类型一致。
- 牌局进度、随机种子、动作流可序列化（回放与出题依赖确定性）。

### 3.3 仓库结构

```
Mahjong/
├─ Cargo.toml                      # workspace
├─ crates/
│  └─ mahjong-core/
│     ├─ Cargo.toml
│     ├─ src/
│     │  ├─ lib.rs
│     │  ├─ tile.rs                # 牌编码、花色/点数、牌墙计数
│     │  ├─ wall.rs                # 洗牌/发牌（seed 可复现）
│     │  ├─ state.rs               # TableState / PlayerState / Action / GameEvent
│     │  ├─ rules/                 # RuleSet + RuleConfig + 预设 toml
│     │  ├─ decompose.rs           # 胡牌拆解（标准/七对/特殊）
│     │  ├─ shanten.rs             # 向听（标准型、七对，预留国标特殊型）
│     │  ├─ ukeire.rs              # 进张/有效牌（按可见牌计数）
│     │  ├─ tenpai.rs              # 听牌集合 + 每张和的番型
│     │  ├─ fan/                   # 检测器、冲突消解、番型目录
│     │  ├─ score.rs               # 计分与结算（鸡/豆/查叫/独胜）
│     │  ├─ advisor/               # 弃牌优先级、路线、鸡牌期望、安全度
│     │  ├─ opponent/              # 对手推断
│     │  ├─ bot/                   # 机器玩家
│     │  ├─ sim/                   # 自对弈、出题、判分
│     │  └─ replay.rs
│     └─ tests/                    # golden 牌例、property tests
├─ apps/
│  └─ desktop/
│     ├─ src/                      # Vue3 + TS（页面/组件/store）
│     ├─ src-tauri/                # Tauri 2 壳（commands、capabilities、icons）
│     ├─ package.json / vite.config.ts
│     └─ gen/android/              # tauri android init 生成
├─ docs/design.md
└─ data/rules/*.toml               # 规则预设（可外置热更新）
```

> Android 复用仓库根的同一前端 `src/` 与 `src-tauri/` 壳，由 `tauri android` 初始化 `gen/android` 工程，无需第二套代码。若后续要独立目录，再拆 `apps/mobile`。

---

## 4. 核心数据模型

### 4.1 牌编码

```rust
// tile.rs
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
#[repr(transparent)]
pub struct Tile(pub u8);
// 0..=8   万 (m1..m9)
// 9..=17  筒 (p1..p9)   乌骨鸡 = 8筒 = 16
// 18..=26 条 (s1..s9)   幺鸡   = 1条 = 18
// 27..=30 风 (东 南 西 北)  // 未来国标
// 31..=33 箭 (中 发 白)     // 未来国标
// 34..=41 花                // 未来国标

pub const KIND_COUNT_108: usize = 27;
pub const KIND_COUNT_FULL: usize = 42;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Suit { Wan, Tong, Tiao, Wind, Dragon, Flower }

impl Tile {
    pub const fn suit(self) -> Suit { /* self.0 / 9 ... */ }
    pub const fn rank(self) -> u8 { /* 1..=9 */ }
    pub const fn is_terminal(self) -> bool { /* 1 or 9 of suits */ }
}

/// 手牌/桌面计数（固定长度数组，拷贝廉价）
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct TileCounts(pub [u8; KIND_COUNT_FULL]);
```

要点：
- 用 `counts: [u8; 42]` 而不是 `Vec<Tile>` 做算法输入，向听/进张全部在这个紧凑结构上跑；展示时再展开排序。
- 幺鸡/乌骨鸡/金鸡判定只是对特定 `Tile` 的取值比较（18、16），不写死魔法数，集中定义 `const YAO_JI: Tile = Tile(18); const WU_GU_JI: Tile = Tile(16);`。

### 4.2 状态与事件

```rust
// state.rs
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seat(pub u8);            // 0..3（本家=0 视角，逆时针）

#[derive(Clone, Debug)]
pub struct PlayerState {
    pub hand: TileCounts,           // 暗手（不含副露）
    pub hand_concealed: Vec<Tile>,  // 仅用于展示/回放，逻辑以 counts 为准
    pub melds: Vec<Meld>,           // 碰/杠（含来源座位）
    pub discards: Vec<Tile>,        // 牌河（按时间序）
    pub discards_from: Vec<DiscardKind>, // 摸切/手切（对手推断强特征）
    pub missing_suit: Option<Suit>, // 定缺（川麻/定缺版捉鸡）
    pub declared_ting: bool,        // 报听
    pub has_gang: bool,             // 通行证
    pub is_winner: bool,            // 血战用
}

#[derive(Clone, Copy, Debug)]
pub enum MeldKind { Peng, GangMing, GangAn, GangBu } // 碰 / 点杠 / 暗杠 / 补杠

#[derive(Clone, Debug)]
pub struct Meld { pub kind: MeldKind, pub tile: Tile, pub from: Option<Seat>, pub from_discard: bool }

#[derive(Clone, Debug)]
pub struct HandView {              // 供拆解/算番使用的归一化手牌视图
    pub concealed: TileCounts,
    pub melds: Vec<Meld>,
    pub winning_tile: Option<Tile>, // 和牌张（和牌时才 Some）
}

#[derive(Clone, Debug)]
pub struct TableState {
    pub ruleset: &'static str,
    pub seed: u64,
    pub wall: Vec<Tile>,            // 牌墙（后进先出或指定游标）
    pub wall_head: usize,
    pub dealer: Seat,
    pub current: Seat,
    pub phase: Phase,               // Dealing | Playing | AwaitingAction | ChickenReveal | Settled
    pub players: [PlayerState; 4],
    pub round: RoundFlags,          // 连庄数、首巡、是否最后一摸 …
    pub chicken: Option<ChickenRound>, // 翻鸡指示牌/鸡牌
    pub last_action: Option<Action>,
    pub log: Vec<GameEvent>,        // 供回放与对手推断重放
}

#[derive(Clone, Debug)]
pub struct ChickenRound {
    pub indicator: Tile,            // 翻出的指示牌
    pub chicken_tile: Tile,         // 同花色+1
    pub gold_yaoji: bool,           // 金幺鸡
    pub gold_wuguji: bool,          // 金乌骨鸡
    pub first_yaoji_discard: Option<Seat>,      // 冲锋鸡归属
    pub first_wuguji_discard: Option<Seat>,
    pub chongfeng_penalty: [u8; 4],
}

#[derive(Clone, Debug)]
pub enum Action {
    Discard(Tile),
    Peng { tile: Tile, from: Seat },
    Gang(GangChoice),               // 明杠/暗杠/补杠
    Win(WinClaim),                  // 自摸/点胡/抢杠
    Pass,
    DeclareMissing(Suit),           // 定缺（可选规则）
    DeclareTing,                    // 报听（可选规则）
}

#[derive(Clone, Debug)]
pub enum GameEvent {
    Dealt { seat: Seat, tiles: Vec<Tile> },
    Drawn { seat: Seat, tile: Tile, from: DrawSource }, // from: Wall | KongReplacement
    Discarded { seat: Seat, tile: Tile, tsumogiri: bool },
    Called { seat: Seat, from: Seat, kind: MeldKind, tile: Tile },
    ChickenRevealed(ChickenRound),
    Won { seat: Seat, source: WinSource, sheet: ScoreSheet },
    DrawnGame { ting_status: [bool; 4] },
    Settled(Settlement),
}
```

### 4.3 确定性随机

- 洗牌使用 `rand_chacha::ChaCha8Rng::seed_from_u64(seed)`，`seed` 记录在 `TableState`，保证同一局可完全复现（出题、复盘、缺陷复现依赖）。
- 发牌采用 Fisher–Yates；同时导出 `DealProof`（首次发牌序列哈希）用于自测与公平性展示。

---

## 5. 核心算法设计

### 5.1 胡牌拆解与听牌

```rust
// decompose.rs
#[derive(Clone, Debug)]
pub struct Decomposition {
    pub melds: Vec<Set>,      // 4 组面子（顺子/刻子；含副露）
    pub pair: Option<Tile>,   // 将牌；特殊牌型可为 None
    pub form: HandForm,       // Standard | SevenPairs { quad_kinds: Vec<Tile> } | ThirteenOrphans | Knitted ...
}

/// 返回全部合法拆解（同手牌可能有多种拆法，对应不同番型，算番取最高）
pub fn decompose_all(hand: &HandView, forms: &[HandFormMask]) -> Vec<Decomposition>;
```

- **标准型**：枚举将牌（≤27 种）→ 每花色剩余牌做 DFS（顺子/刻子），剪枝条件：剩余张数 % 3 == 0；副露数量决定暗手需要的面子数。
- **七对**：所有 count 均为偶数且共 7 对；`quad_kinds` 记录 4 张同牌的种类 → 直接支撑 **龙七对 / 清七对 / 清龙七对**。
- **特殊型（国标预留）**：十三幺、全不靠/七星不靠（`form` 扩展）、组合龙（拆解时可与标准型并存，取高）。
- **听牌** `tenpai.rs`：

```rust
pub struct Wait {
    pub tile: Tile,
    pub remaining: u8,             // 结合己方手牌+副露+牌河+对手亮牌后的理论剩余（不含未知）
    pub best: WinResult,           // 该张和牌的最佳番型与番数（含 ScoreSheet）
    pub alternatives: Vec<WinResult>, // 其他可行拆解/番型，供 UI "胡牌类型有哪些"
}
pub fn waits(hand: &HandView, visible: &TileCounts, ruleset: &dyn RuleSet) -> Vec<Wait>;
```

- 实现：遍历 27 种牌（count < 4），加入后调用 `try_win`（内含拆解、番型、门槛校验）；门槛区分自摸/点胡：列表里标注 `can_win_by_discard` / `can_win_by_self_draw`（对应通行证规则），供"听牌但只能自摸"的精确教学。

### 5.2 向听数与进张

- **标准向听**：`shanten_standard(counts, meld_count) = 8 - 2*meld_count - melds - taatsu - has_pair` 类经典公式；实现采用"花色内 DFS 枚举 (面子数, 搭子数, 将牌占用)" 后跨花色做最大值合并，附带剪枝与 `memo`。
- **七对向听**：`6 - pairs + max(0, 7 - distinct_kinds)`（仅考虑可成对的手牌；有副露时该路线不成立）。
- 取两条路线最小值作为当前向听；`-1` 表示已和牌。
- **进张（ukeire）** `ukeire.rs`：

```rust
pub struct Ukeire {
    pub total: u16,                 // 有效牌理论剩余总枚数
    pub tiles: Vec<(Tile, u8)>,     // (有效牌, 剩余枚数)
}
/// 手牌在弃掉/摸入某张后的向听与进张
pub fn ukeire_for(counts: &TileCounts, meld_count: u8, visible: &TileCounts, target: u8) -> Ukeire;
```

- 剩余枚数 = `4 - 己方持有 - 副露(含各家) - 牌河 - 对手明牌/鸡牌调整`，统一从 `visible: TileCounts`（全局可见计数，由 `TableState` 派生）扣减。
- 性能：`shanten` 用紧凑数组 + 花色表/剪枝，目标单次 ≤ 5µs；一次完整弃牌分析（14 张 × 27 种验证）≤ 3ms（见 §8）。

### 5.3 番型判定与计分

#### 检测器

```rust
// fan/mod.rs
#[derive(Clone, Debug)]
pub struct FanDef {
    pub id: FanId,
    pub name: &'static str,
    pub value: FanValue,            // Fixed(u16) | Multiplier(u16)（川麻）| Points(u16)（国标）
    pub detector: Detector,         // 枚举：由规则 preset 绑定
    pub excludes: Vec<FanId>,       // "不计"关系（单向：命中本番则不再计列出的番）
    pub additive: bool,             // false=牌型主番（互斥取高），true=附加番（可叠加）
}

pub struct ScoreContext<'a> {
    pub hand: &'a HandView,
    pub win_tile: Tile,
    pub source: WinSource,          // SelfDraw | Discard{from} | RobKong{from} | KongDraw
    pub flags: WinFlags,            // 首巡、末张、报听、连庄、憨包豆、热炮、全烧 …
    pub chicken: Option<&'a ChickenRound>,
    pub gangs: &'a [GangRecord],
    pub rules: &'a RuleConfig,
}
```

检测器（捉鸡首批）：

| Detector | 对应番型 | 判定要点 |
| --- | --- | --- |
| `AllOneSuit` | 清一色 | 手牌 + 副露所有牌同一花色 |
| `AllTriplets` | 大对子 | 拆解为 4 刻子/杠 + 1 将 |
| `SevenPairs { require_quad }` | 七对 / 龙七对 | 7 对；`require_quad` 时至少 1 个四归一且该四张未杠出/碰出 |
| `SingleWait` | 单钓 / 清单钓 | 副露 4 组，暗手仅 1 张将牌；组合 `AllOneSuit` 得清单钓 |
| `PingHu` | 平胡 | 标准型且未命中其他主番（由 `excludes`/优先级处理） |
| `HeavenlyHand` | 天胡 | 庄家起手即胡（首巡、无副露、牌墙未动） |
| `EarthlyHand` | 地胡 | 闲家首次摸牌自摸胡（可配） |
| `KongDraw` / `RobKong` / `KongDiscard` | 杠上开花 / 抢杠胡 / 杠上炮 | 由 `WinSource` 与 `flags` 判定 |
| `DeclaredTing` | 报听 | 首巡报听并胡牌（可配） |

通用辅助谓词集中在一处（`is_all_one_suit`, `is_all_triplets`, `is_knitted`, `has_quad` …），国标 81 番主要由这些谓词 + 拆解迭代组合而成。

#### 冲突消解与取最高

```rust
pub struct FanHit { pub id: FanId, pub name: String, pub value: u32, pub detail: String }

/// 对每个拆解求最优番型组合；跨拆解取总和最高者
pub fn best_scoring(decomps: &[Decomposition], ctx: &ScoreContext) -> ScoreSheet;
```

算法：

1. 对每个 `Decomposition` 运行全部检测器 → `Vec<FanHit>`（含 additive 与主番）。
2. **主番冲突消解（"不计"/取高）**：主番命中数通常 ≤ 6（国标极端 ≤ 20）。按 `value` 降序贪心接受：若与已接受集合存在 `excludes` 冲突则跳过；对国标注明"不拆移/套算一次"的少数结构，用**回溯求最大权独立集**兜底（冲突图稀疏，分支数可控）。
3. 附加番（自摸、杠上花、连庄等）直接累加。
4. 跨拆解取 `total` 最大者（并列时按规则优先：番数高者优先，其次主番数量少者优先，保证"就高不就低"）。
5. 乘底分/结算：

```rust
pub struct ScoreLine {
    pub source: LineSource,   // Fan(FanId) | Additive(FanId) | Gang(GangKind) | Chicken(ChickenKind) | Penalty(..)
    pub label: String,        // 中文名
    pub value: i64,           // 正负表示收支方向；展示时附说明
    pub detail: String,       // 教学解释："清一色：全部由筒子组成"
}

pub struct ScoreSheet {
    pub lines: Vec<ScoreLine>,   // 逐项列出 → 直接驱动 UI 计分单与图鉴反查
    pub fan_total: u32,          // 牌型+附加番
    pub gang_points: i64,        // 豆分
    pub chicken_points: i64,     // 鸡分（含金鸡/冲锋/责任/包鸡/查叫）
    pub net: [i64; 4],           // 四家净分，恒满足 sum == 0
    pub can_win_by_discard: bool,
    pub gate_reason: Option<String>, // 未达门槛原因："无通行证且番型<5番，仅可自摸"
}
```

要点：
- `ScoreSheet` 是整个"教学解释"的载体：每一条番、每一个鸡、豆都有 `label + detail`，UI 侧不需要二次推理。
- `net` 之和恒为 0（性质测试覆盖）；"全烧"实现为把该玩家鸡分/豆分置零并记一条 `Penalty`。
- 查叫：黄牌时对未听者按听牌者 `fan_total` 或鸡分（配置项）生成 `Penalty` 行。
- 一炮多响/独胜：`SingleWinner` 下按配置选唯一胡家；`BloodBattle` 下各家各自 `ScoreSheet` 后再合并。

### 5.4 打牌优先级（弃牌建议）

#### 输入与输出

```rust
// advisor/discard.rs
pub struct HandAnalysis {
    pub shanten: ShantenInfo,              // 标准向听 / 七对向听 / 当前向听
    pub tenpai: Option<TenpaiInfo>,        // 已听牌：听牌集合 + 每种和的番与门槛
    pub fan_potential: Vec<FanPotential>,  // 这手牌"适合做什么"（可成番型 + 完成度 + 番数区间）
    pub discard_advice: Vec<DiscardCandidate>, // 按综合评分降序（最多 14 项）
    pub routes: Vec<Route>,                // 路线：最快听牌 / 大牌路线（最多 2-3 条）
    pub chicken: ChickenAdvice,            // 幺鸡/乌骨鸡保留价值、冲锋鸡风险
}

pub struct FanPotential {
    pub fan: FanId, pub name: String,
    pub value: u32,                 // 落成番数
    pub progress: f32,              // 0..1 完成度（如清一色已 9/14 张同花色）
    pub distance: u8,               // 做到该牌型的向听（专用模拟）
    pub keep_tiles: Vec<Tile>,      // 需要保留的关键牌
    pub note: String,               // "已有 3 个对子，七对 2 向听"
}

pub struct DiscardCandidate {
    pub tile: Tile,
    pub shanten_after: u8,          // 打完后的向听（不变/退步）
    pub ukeire: Ukeire,             // 有效牌 + 剩余枚数
    pub big_route: Option<RouteSnap>, // 大牌路线向听/进张
    pub danger: DangerScore,        // 放炮风险（0..100 + 证据）
    pub chicken_ev: f32,            // 鸡牌期望（保留/打出/冲锋风险换算成番）
    pub ev: f32,                    // 综合期望（用于排序）
    pub reasons: Vec<Reason>,       // 结构化理由 → UI 展示"为什么打这张"
}
```

#### 评分模型（分层，可解释优先）

1. **硬约束**：打后若进张为 0（纯退步且无大牌逻辑），显著降权；已听牌时以"保持听牌 / 换听"为第一层。
2. **速度层**：`shanten_after` → `ukeire.total`（权重最高）；**同向听、同进张的候选**再用**一层前瞻**（`lookahead::evaluate`）打破平局——模拟下一摸的 27 种可能，对每种摸牌取最优再打，用统一量纲的静态局面评分（听牌看等牌枚数、未听看进张与向听）按剩余枚数加权求期望，并把「改良牌」（摸到后不降向听、但换打后进张变多的牌，如 46 嵌张摸 3/7 变两面）列给用户；前瞻增量缩放到 ±6 分，只做平局取舍，不压过安全度与大牌路线。只做一层是因为每层分支约 27 摸 × 14 打 ≈ 378 倍，两层约 14 万次评估且会放大静态评估误差。
3. **番型层**：对 `FanPotential` 中每个可成番型，用 **专用向听**（如清一色 = 只保留目标花色后的普通向听；七对 = 对子型向听；大对子 = 刻子型向听）计算"大牌路线"：
   - 当大牌向听只比最快路线多 0~1 向听，且番数提升显著（如平胡 1 → 清一色 10），在路线里单列并在 `reasons` 里说明取舍；
   - 不强行用单一分值掩盖取舍：UI 展示两条路线（速度 / 番数），默认高亮速度路线，但若大牌路线期望得分更高则置顶。
4. **鸡牌层**：
   - 手里每保留 1 张幺鸡 ≈ 听牌后 +1 番鸡分期望（金鸡时 +2）；乌骨鸡 +2（金鸡 +4）；打出则贡献给全局"翻牌鸡"期望，边际价值下降。`chicken_ev` 把"留着"与"打出"的期望差量化进排序，并处理**冲锋鸡/责任鸡风险**（本局首个打出幺鸡/乌骨鸡者：计冲幺鸡 +3 / 冲乌骨鸡 +6 番；若被碰/杠则转责任鸡，需额外赔碰/杠者 2 / 4 番；未听牌时鸡分不生效）。
   - 说明：翻牌鸡为随机（概率 ≈ 牌墙中对应指示牌比例），在 UI 中以"前提假设"标注。
5. **防守层**：由 `opponent` 派生每张牌的危险度 `danger`（现物/绝张 → 0；对某家已见多张且其舍牌同花色集中 → 高；定缺花色 → 0）。
   - 独胜制下放炮代价高：`ev = P(win)·(期望番+鸡分) − Σ_opp P(deal_in_to_opp)·expected_loss`，其中 `P(deal_in)` 来自对手模型，`expected_loss` 用"该家若能胡，平均番额"估计。评估为启发式近似，仅用于排序与展示，不承诺精确概率。
6. **解释输出**：所有 `reasons` 采用 `{code, params}` 结构（如 `{"code":"ukeire_max","params":{"total":18}}`），文案在 i18n 表里维护，便于教学口吻统一与本地化。

#### 路线（Route）概念

```rust
pub struct Route {
    pub name: RouteName,          // Fastest | BigHand(FanId) | SevenPairs | ChickenKeep …
    pub shanten: u8,              // 该路线下的向听
    pub ukeire: Ukeire,           // 沿路线的有效牌
    pub expected_fan: (u32, u32), // 番数区间（保守, 乐观）
    pub key_tiles: Vec<Tile>,     // 这条路线要留的牌
    pub recommended_discards: Vec<Tile>,
    pub note: String,
}
```

#### 特例处理（教学价值最高的点）

- 已听牌：不只给"打哪张"，还给"现在听什么、每种的番、自摸/点胡是否可行、是否需要抢豆（做杠）开通行证"。
- 无通行证时：在 `reasons` 里显式提示"当前无豆，点胡需 ≥5 番；可考虑做杠/补杠获得通行证或走自摸"。
- 手握 3 张幺鸡/乌骨鸡：提示冲锋鸡/包鸡风险与留鸡收益。
- 听牌面广 vs 高番窄听：两条都列，显示各自进张枚数与和牌番额。

### 5.5 对手手牌推断

分三层，逐层落地，避免一步到位做重模型：

```rust
// opponent/mod.rs
pub struct OpponentModel {
    pub seat: Seat,
    pub updated_at: u32,                 // 已处理到的 log 序号
    pub tile_hold_prob: [f32; 27],       // P(对手至少持有 1 张 t)
    pub wait_prob: [f32; 27],            // P(对手听 t)
    pub likely_fans: Vec<(FanId, f32)>,  // 疑似牌型与置信度
    pub danger: [u8; 27],                // 危险度 0..100（打这张牌放炮风险）
    pub notes: Vec<InferenceNote>,       // 证据链（可解释）
}

pub struct InferenceNote {
    pub code: String,                    // "no_honors_early" 等
    pub tiles: Vec<Tile>,
    pub text: String,                    // "第 2 巡即打 1 万、3 万，万子门基本放弃"
    pub strength: f32,
}
```

**第 1 层：确定性硬约束（精确，必做）**
- 牌张守恒：4 张扣除可见（牌河/副露/己方手牌/明牌），得到对手可持张数上界；
- 已知信息：对手碰/杠锁定其持有该牌 3/4 张（暗杠 4 张）；定缺花色 = 该花色持有概率 0；缺门未清完则不能胡（可作"该家尚不能胡"的信号，用于抢节奏）；
- 规则约束：无通行证对手点胡需 ≥5 番 → 在 `likely_fans` 中只能保留大对子/清一色/七对及以上；自摸则无此限制（但自摸前无法确知）。
- 实现为 `hard_constraints::apply(&mut model, &table)`，每次事件增量更新（扣减"不可能持有"的计数）。

**第 2 层：启发式证据链（MVP 主力，可解释）**
- 舍牌序列表（含摸切/手切）：
  - 早期（前 3 巡）先切某花色孤张/边张 → 该花色为"非主攻"的置信度上升；
  - 连续切中张/拆搭 → 对方可能已听牌（"早拆早听"）或做七对；
  - 碰后无后续舍牌研究 → 大对子/清一色信号；
  - 绝张、现物、筋/壁、生张等安全度计算（108 无字牌版简化：现物=0；同花色已见 4 张=0；对手缺门=0；对某家牌河同花色少见的生张中张=高）。
- 规则表：`evidence_rules.rs`，每条规则 = 触发条件（事件模式）+ 对 `tile_hold_prob` / `wait_prob` / `likely_fans` / `danger` 的调整量 + 文案模板。数据化后便于根据复盘持续调参。
- `danger` 合成：`danger(t) = max_s wait_prob_s(t) * payoff_scale`，并按独胜制系数放大；副露/清一色迹象时对相应花色加权。

**第 3 层：约束采样（已实现基础版，`read::sample_opponent_deal_in`）**
- **约束**：手牌张数 = 13 − 3×副露组数；每种牌不超过 4 张；只使用本家可见牌（己方暗手 + 四家牌河 + 四家副露，碰/杠认领的弃牌去重）之外的牌。
- **采样**：固定 seed（`seed`/视角座位/对手座位/牌河进度 SplitMix 混合）保证同局面可复现，默认每家 `DEAL_IN_SAMPLES = 48` 手；门清以 10% 概率走七对听牌（6 对 + 单张），其余按「4−副露 组面子 + 将」随机组和牌形后去掉一张成听牌；去重后统计各牌种成为和牌张的条件概率——多面听按 `1/|waits|` 均摊权重，对手自己牌河里的牌按「打过即放弃」（现物安全）不计入和牌张。
- **输出**：`OpponentRead.conditional_pct`（已听牌条件下打各牌被和的条件概率）、`OpponentRead.deal_in_pct`（× 启发式听牌概率，已报听按 100% 计）、`samples_used`；三家并集 `1 − Π(1 − p_i)` 写入 `TileDanger.deal_in_pct`，≥10% 时追加一条可解释文案。对局页在手牌危险角标、教练逐张对比表与读牌面板展示「约 x% 被和」。
- 尚未做：完整 determinization 向前模拟到和牌/流局、期望损失估计、时间预算早停与结果缓存。
- 未来可选：用自对弈数据训练轻量判别模型（先做特征线性/logistic 或小型 GBDT 导出为纯 Rust 系数表，不引入推理框架依赖），预测 `P(持有|历史)` 与 `P(听|历史)`。评估指标：持有预测 log-loss、放炮预测 AUC、按建议防守后的点炮率下降。

**初始化与更新时机**：`Dealt` 后按超几何初始化为均匀分布；每次 `Discarded/Called/Drawn/ChickenRevealed` 增量更新；出牌前调用 `danger_for(t)` 做实时排序。所有输出带 `notes`，让"看别人舍牌判断手牌"成为可学习的内容而非黑箱。

### 5.6 对局模拟与出题引擎

```rust
// bot/mod.rs
pub trait Bot: Send + Sync {
    fn choose(&self, view: &PlayerView, ruleset: &dyn RuleSet) -> Action;
}
pub struct RandomBot;      // 合法随机（基线）
pub struct ShantenBot;     // 最快听牌（向听/进张）
pub struct HeuristicBot;   // 加入大牌路线 / 鸡牌 / 防守（默认对手）
```

- `sim`: 4 个 `Bot` 无 UI 自对弈，产出统计（平均巡目、和牌率、番数分布、点炮率），用于回归测试与难度标定。
- `drill`: 出题器按题型生成确定性题目：

| 题型 | 生成方式 | 校验 |
| --- | --- | --- |
| 看向听数（已实现） | 随机 13 张，标准型不劣于七对 | `shanten` 引擎拆解 |
| 弃牌选择（已实现） | 14 张，最优弃牌后 0/1 向听 | `advisor` 进张对比 |
| 做牌路线（已实现） | 按 seed 轮换四条路线 | `route` 计划与溢价 |
| 数进张（已实现） | 14 张 1 向听，指定最优弃牌问有效牌总数（4 个数字选项）；只出标准型路线清晰、最优领先 ≥2 张的手牌 | `ukeire` 引擎；题型标签：复合形取舍 / 好形一向听 / 普通一向听 / 愚形一向听 |
| 听口识别（已实现） | 13 张听牌手牌多选全部和牌张；模板构造 8 种典型听口（两面/双碰/嵌张/边张/单钓/七对单钓/三面/四面），按 seed 轮换 | `tenpai::waits` 引擎；题型标签即听口形状 |
| 算番门槛（已实现） | 按目标番型教科书式构造（平胡/大对子/七对/龙七对/清一色/单钓/清七对/清龙背）× 点胡/自摸 × 有豆/无豆，算总番数 | `fan::score_win` + 门槛；题型标签为主番名 |
| 对手推测（已实现） | 专家 Bot 自对弈到中盘轮到本家，隐藏三家手牌，问谁最接近听牌；要求读牌启发式与真实答案一致（有据可推） | 对手真实向听（唯一最小值）+ 牌河/副露校验；题型标签：副露领先 / 牌河缺色 / 牌河线索（可带已听牌） |
| 定缺/路线选择 | 含定缺规则的手牌（M4 四川麻将后） | 规则 + 引擎 |

- `grade`: 判分输出 `{correct, score, explanation: ScoreSheet/HandAnalysis, key_points}`，写入错题本。
- 专项练习成长路径（页面按此排序，每项展示训练目的 / 意义 / 要点）：
  ① 看向听数（看懂结构）→ ② 数进张（算清有效牌）→ ③ 快速下叫（切牌决策）→ ④ 听口识别（认全和牌张）→ ⑤ 做牌路线（取舍大牌与速度）→ ⑥ 算番门槛（番值与通行证）→ ⑦ 对手推测（读牌防守）。
- 学习机制（前端本地持久化 `localStorage: mahjong.drill.progress.v1`）：
  - 掌握度：每题型记录近 10 题对错，正确率 ≥90% 标记「已掌握」，成长路径上第一个未掌握项标「推荐」；在未掌握的基础项之前练习时给出学习建议。
  - 错题本 + 间隔重复：答错题按 `kind + seed` 入队（同 seed 原题复现），答错后 1 天复习，复习答对依次间隔 3 天、7 天，连续 3 次答对毕业；复习中答错重置回 1 天。首页显示错题本总数与今日待复习数，可一键开始复习。

---

## 6. Tauri 接口与前端设计

### 6.1 命令（commands）列表

所有 command 位于 `src-tauri/src/`（lib.rs 注册命令，按域拆 play/learn/drill.rs），薄封装核心逻辑；DTO 用 `tauri-specta` 导出 TS 类型。

| Command | 入参 → 出参 | 说明 | 同步/异步 |
| --- | --- | --- | --- |
| `list_rulesets` | `()` → `Vec<RulesetMeta>` | 规则预设列表 | 同步 |
| `start_session` | `StartReq{ruleset, seed?, mode}` → `TableView` | 开新局/随机牌局（发牌即返回） | 同步 |
| `get_table` | `()` → `TableView` | 当前牌桌快照（含各家视角可见信息） | 同步 |
| `legal_actions` | `()` → `Vec<ActionView>` | 当前可行动作（含吃碰杠胡的候选牌） | 同步 |
| `apply_action` | `ActionView` → `ApplyResp{events, table}` | 执行动作并推进（含 bot 轮转可选） | 同步 |
| `analyze_hand` | `()` → `HandAnalysis` | 向听/进张/听牌/番型潜力/打牌优先级/鸡牌建议 | 同步（<5ms） |
| `preview_score` | `ScoreQuery` → `ScoreSheet` | 假设和牌算番（"这手牌做成了多少番"） | 同步 |
| `analyze_opponents` | `{deep: bool}` → `Vec<OpponentModel>` | 对手推断；`deep=true` 触发采样（后台） | 同步/异步 |
| `get_fan_catalog` | `()` → `FanCatalogView` | 图鉴数据 | 同步 |
| `search_fan_examples` | `{fan_id}` → `Vec<ExampleView>` | 图鉴例题（由出题器缓存） | 同步 |
| `generate_drill` | `{kind, difficulty, seed?}` → `DrillView` | 生成题目 | 异步（spawn_blocking） |
| `grade_drill` | `{drill_id, answer}` → `DrillFeedback` | 判分 + 讲解 | 同步 |
| `bot_turn` | `()` → `ApplyResp` | 让当前 bot 行动（对局演练） | 异步 |
| `export_replay` / `load_replay` | `ReplayId` ↔ `ReplayView` | 复盘存取 | 同步 |
| `get_profile` / `save_settings` | ↔ | 档案、成长数据、设置 | 同步 |

状态管理：`AppState { session: Mutex<Option<Session>>, profile: Mutex<Profile>, ... }`；重计算统一 `tauri::async_runtime::spawn_blocking`，绝不在 UI 线程跑采样/搜索；长任务通过 `emit("analysis-progress", …)` 推送进度与取消。

### 6.2 前端结构（Vue3 + TS）

> 早期草案里的 `stores/`（Pinia）、`pages/`、`i18n/` 均未采用：视图态放 `composables/`，页面即 `views/`。下表是当前实际结构。

```
src/
├─ main.ts / App.vue / settlement.ts   # 入口与界面态路由（mode 切换，无 vue-router）
├─ api/            # 手写 TS 类型 + invoke 封装：table / play / learn / drill，index.ts 汇聚
├─ views/          # 页面壳：AnalyzeView / DrillView / PlayView / ReplayView / LearnView / RankView
├─ components/
│  ├─ common/      # TileFace / TileBack（SVG 牌面）、AppKeysModal
│  ├─ analyze/     # AnalysisPanel（向听/进张/听牌/计分单）、TileBoard（四家布局）
│  ├─ play/        # PlayTable3D + Play3DStage（Three.js）、PlayHeader / PlayActionBar / PlayControls
│  │               #   / PlayCoachSide / PlayRiverLine / PlaySettlement / PlayFallbackBoard
│  ├─ replay/      # ReplayBoard
│  ├─ drill/       # DrillProblemCard / DrillOptionPanel / DrillFeedbackPanel / DrillShantenBreakdown
│  │               #   / DrillPurposeCard / DrillReviewCard / DrillSideNotes
│  └─ learn/       # Learn{Basics,Patterns,Tenpai,Decision,Advanced,Terms}Chapter、LearnVariantCard
├─ composables/    # useRank / useDrillProgress / usePlayKeyboard / useReplayHistory / variantStandards
├─ three/          # tableScene.ts / seatPiles.ts（Three.js 场景与牌堆）
└─ styles/         # global.css + 按 feature 分目录（play / drill / learn / replay / analyze）
```

交互原则：
- 牌面用 SVG（而非位图）：任意 DPI 清晰、体积小、颜色可换主题；花色点数用大字号 + 角标，桌面/触屏都能点准。
- "随机牌局"页左牌桌右面板；面板分区固定顺序：**这手牌适合做什么（FanPotential）→ 听牌/胡牌类型（TenpaiList）→ 打牌优先级（AdviceCard + RouteCard）→ 鸡牌与通行证提示**，与用户诉求一一对应。
- 对局演练中提示默认"按需展开"（先自己想，再点开看分析），避免依赖。
- 响应式：桌面三栏/移动两栏 + 底部 tab；触屏交互以"点牌选中 → 再点确认"为主。

### 6.3 数据存储

- Rust 侧 `rusqlite`（bundled），库文件位于 `app_data_dir/mahjong.db`，启动时执行迁移（`user_version`）。
- 表：`profile(id, level, xp, stats_json)`、`drill_attempt(id, kind, drill_json, answer_json, correct, ts)`、`wrong_book(drill_id, fan_ids, due_at, streak)`、`replay(id, seed, ruleset, actions_json, ts)`、`settings(key, value)`。
- 导出/导入 JSON（用户可备份进度）；不存任何账号/联网数据。

---

## 7. 学习体系设计

1. **随机牌局分析（核心）**：一键随机发牌 → 立即给出：适合牌型（`FanPotential` 排序）、听牌/胡牌类型（`TenpaiList`）、打牌优先级（Top 3 + 全部候选评分表 + 理由）。支持"任意改牌/改副露"的自由推演（点选牌增删后重新分析）。
2. **对局演练**：与 3 个启发式 bot 实打（捉鸡完整规则），可随时打开分析面板对照；每局结束生成评估（进张效率、放炮次数、番型完成率、鸡牌损益）。
3. **专项练习（Drill）**：见 §5.6 题型；答错自动进入错题本并按间隔重复（1/3/7 天）复习。
4. **牌型图鉴**：每个番型/鸡种/豆种展示定义、番值、可互斥关系、典型牌例、易错点；支持"从我的对局中找例子"。
5. **复盘与统计（已实现）**：`TableState.action_log` 记录全部动作；`replay::ReplayRecord` 只保存 `seed + dealer + lian_zhuang + 动作序列`，`replay_to(record, step)` 用同一状态机逐帧重放，`summarize` 复盘整局汇总个人胜率 / 自摸点胡 / 放炮 / 场均净分 / 平均和牌番。对局页每局结束自动保存牌谱到本机（localStorage 最近 30 局）；复盘页支持统计卡、历史牌谱列表、步数滑条 / 播放 / 键盘（← → 空格）、显示四家手牌开关与结算明细。后续可叠加关键失误（向听退步 / 放炮）自动打标与逐步引擎分析。
6. **成长体系**：等级/经验、能力雷达（效率、番型意识、防守、鸡牌管理、规则掌握）、周报；不引入金钱或博彩化数值。

---

## 8. 性能预算与测试策略

### 8.1 性能预算（Release，中端 Android 机参考）

| 操作 | 目标 | 备注 |
| --- | --- | --- |
| `shanten`（单次） | ≤ 5µs | 紧凑 `[u8; 42]` + 花色剪枝/表 |
| `analyze_hand`（向听+进张+听牌+候选评分，全部 14 张） | ≤ 5ms | 含对手危险度查表；每帧交互可接受 |
| `preview_score` / `apply_action` | ≤ 1ms | |
| `analyze_opponents(deep)` | 20ms 预算，超时早停 | 后台线程，不阻塞 UI |
| 发牌→首帧可交互 | ≤ 100ms | 含 WebView 渲染 |
| 安装包体积 | 桌面 ≤ 15MB，Android APK ≤ 25MB | 无外置 JS 框架重型依赖，UI 库按需 |

### 8.2 测试策略

- **单元测试（golden）**：按 §2.3 规则口径编写 ≥ 100 条牌例（每个番型、鸡/豆/查叫边界、通行证门槛、金鸡/冲锋鸡/责任鸡），断言 `ScoreSheet.lines` 与 `net` 精确值。
- **性质测试（proptest）**：随机手牌调 `decompose_all` 与独立暴力枚举交叉校验；`shanten` 与"暴力合法性搜索"单调一致；`ScoreSheet.net` 求和为 0；算番幂等（同一输入多次结果一致）；洗牌可复现（同 seed 同牌序）。
- **回归基准（criterion）**：`shanten` / `analyze_hand` / `score` 基准纳入 CI（cargo bench 阈值告警）。
- **自对弈回归**：`sim` 批量跑（固定 seed 集），断言无 panic、无非法动作、无死循环（步数上限）、结算守恒；输出统计与上版本对比防退化。
- **规则一致性**：`RuleConfig` 加载校验（番种 id 唯一、excludes 无自引用、门槛参数合法），预设文件自带 schema 测试。
- **端到端**：Tauri command 层集成测试（不启窗口，直接调用 State 函数）；手动 smoke：Windows / macOS / Android 三端各跑一局完整流程。

---

## 9. 里程碑

| 里程碑 | 内容 | 完成定义（DoD） |
| --- | --- | --- |
| **M0 脚手架** | workspace、`mahjong-core` 骨架、Tauri 2 + Vue3、牌面 SVG、发牌与牌桌渲染；**同时打通 Android 构建**（`tauri android init` + NDK 环境验证） | Windows/macOS/Android 三端均能启动并展示随机发牌结果 |
| **M1 手牌分析** | 胡牌拆解、向听、进张、听牌、番型潜力、打牌优先级（速度 + 大牌路线 + 鸡牌期望/风险）、解释输出；随机牌局分析页 | 任意随机 13/14 张手牌（含副露）一键输出：适合牌型/番数、听牌类型、打牌优先级与理由；`analyze_hand` 达标 ≤5ms |
| **M2 完整规则与计分** | 捉鸡 108 牌全流程状态机、碰/杠/胡/过、独胜、鸡系统、豆系统、通行证、查叫、逐项 `ScoreSheet`；图鉴页；专项练习与判分 | 可完整打完一局并给出逐项可解释结算；7 类题型（向听/弃牌/路线/数进张/听口/算番/对手推测）出题/判分/错题本可用 |
| **M3 对局演练 + 对手推断 + 复盘** | 启发式 bot、对局页、对手面板（硬约束 + 证据链 + 危险度）、采样增强、复盘、成长体系 | 对局演练三端可玩；对手面板能给出疑似牌型与危险牌并附证据；复盘可逐步回看分析 |
| **M4 规则扩展** | 四川麻将（血战/血流、定缺、查大叫/查花猪、倍数与封顶）→ 国标 MCR（144 牌、吃、81 番、不计原则、8 番起和、特殊牌型、花牌、门风圈风） | 新增 preset + 检测器，不改共享引擎；国标 `score` 通过官方口径牌例集回归 |

持续项：兼容 preset 维护（§2.5）、题库扩容、bot 强度与难度曲线、性能基准守护。

---

## 10. 风险与应对

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| 捉鸡地区/平台口径差异导致"算错番" | 用户不信任 | 默认 preset 按通例锁定（§2.5 决策表）+ `RuleConfig` 全量可配 + 兼容 preset；结算单逐项可解释、可查图鉴 |
| Tauri Android 构建链（NDK/SDK/WebView）踩坑 | 阻塞移动端 | M0 就打通三端构建并保留最小 CI 构建脚本；WebView 兼容回退（关键页自测旧 WebView 能力） |
| 对手推断准确率不及预期 | 功能"看起来不准" | 分三层交付；只展示有证据链的结论与置信度；启发式规则用自对弈真值数据回归调参；采样结果做不确定性提示 |
| 打牌建议"单一化"掩盖攻防取舍 | 教学质量差 | 强制输出双路线（速度/大牌）+ 候选全表 + 理由；已听牌/无通行证等特例显式提示 |
| 国标 81 番 + 不计原则实现复杂 | M4 延期 | 共享拆解/向听/冲突消解框架已提前按通用设计（`excludes` + 回溯取高）；国标作为独立 preset 增量接入；先做官方牌例回归集 |
| 性能在低端 Android 退化 | 交互卡顿 | 预算表 + 基准 CI；`spawn_blocking` + 时间预算早停；必要时 `shanten` 查表预计算 |
| 合规风险（棋牌类刻板印象/误读为赌博） | 上架/口碑 | 定位为学习工具：无真钱、无房卡、无提现；积分仅用于学习进度；牌面/图标原创自制 |

---

## 附录 A：捉鸡引擎首批验收牌例（示例）

1. 清龙七对：`1m1m 2m2m 3m3m 4m4m 5m5m 6m6m 9m9m9m9m`（自摸）→ 主番 清龙七对（excludes 清一色/龙七对/七对），附加 自摸。
2. 清七对：`1p1p 2p2p 3p3p 5p5p 6p6p 8p8p 9p9p`（点胡，无豆）→ 主番 清七对，`can_win_by_discard=true`（≥5 番）。
3. 平胡点胡无豆：标准型 1 番 → `can_win_by_discard=false`，`gate_reason` 说明"无通行证，平胡仅可自摸"。
4. 有豆平胡点胡：同上手牌 + 任一杠 → `can_win_by_discard=true`。
5. 大对子 + 碰一条幺鸡：责任鸡/冲锋鸡归属、点杠豆分（放杠者付 1×）、鸡分计算逐行核对。
6. 黄牌查叫：两听两未听 → 未听者向听牌者赔付，全员听/全员未听 → 平局。
7. 抢杠胡：被抢者鸡/豆全烧，包三家；`Penalty` 行明细。

> 上述牌例在 `crates/mahjong-core/tests/golden_zhuaji.rs` 中固化；期望值以 §2.5 决策表为准，新增地方变体只增 toml 预设与对应期望值。
