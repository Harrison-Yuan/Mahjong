import { RANKS, type RankDef } from './useRank'

/**
 * 三玩法分标准：把「本机测得出什么 / 测不出什么」摊开说清楚。
 *
 * 硬事实（`crates/mahjong-core/src/variant.rs`）：
 * - 贵州捉鸡：`ruleset_id = Some("zhuaji_guiyang")`、status = Implemented → 有实测，可判级。
 * - 四川麻将（血战到底）/ 国标 MCR：`ruleset_id = None`、status = Planned → 引擎里只有文案，
 *   **没有任何阈值可以写**。这里每级 `source = 'unset'`，只给口径差异与缺口清单，不编数字。
 *
 * source 三态：
 * - `measured`：本机引擎可复现实测（有 `examples/*.rs` 脚本与样本）；
 * - `public`：公开规则 / 公开数据，只能当口径参照，不是本机阈值；
 * - `unset`：本机测不出、也没法定阈值。
 */

export type GateSource = 'measured' | 'public' | 'unset'

export interface VariantGate {
  /** 该级门槛的简短说法（未接入玩法写「未定：…」并说明缺什么） */
  text: string
  source: GateSource
  /** 这个 source 的依据 / 缺口 */
  basis: string
}

export interface VariantLevelGate {
  rankId: string
  rankName: string
  gate: VariantGate
}

export interface MetricCompare {
  label: string
  /** comparable = 可与捉鸡口径直接比；not-comparable = 口径不同不可比；unmeasurable = 本机测不出 */
  state: 'comparable' | 'not-comparable' | 'unmeasurable'
  note: string
}

export interface VariantReference {
  label: string
  detail: string
  source: GateSource
  url?: string
}

export interface VariantStandard {
  kind: string
  name: string
  shortName: string
  playable: boolean
  status: string
  engineNote: string
  levels: VariantLevelGate[]
  metrics: MetricCompare[]
  whyUnmeasurable: string[]
  missingModules: string[]
  references: VariantReference[]
}

export const SOURCE_LABEL: Record<GateSource, string> = {
  measured: '本机实测',
  public: '公开参照',
  unset: '未定',
}

export const METRIC_STATE_LABEL: Record<MetricCompare['state'], string> = {
  comparable: '可比',
  'not-comparable': '口径不可比',
  unmeasurable: '测不出',
}

/** 从 useRank 的 RANKS 反推捉鸡各级判据文案：改门槛时不会和天梯页两套说法 */
function zhuajiGateText(def: RankDef): string {
  if (def.id === 'novice') return '任一题型累计 ≥10 题定级'
  const parts: string[] = []
  for (const d of def.requires.drills ?? []) {
    parts.push(`${d.label} ≥${d.pct}%（${d.minQuestions} 题）`)
  }
  const g = def.requires.games
  if (g) {
    if (g.minGames !== undefined) parts.push(`≥${g.minGames} 局牌谱`)
    if (g.winRatePctAtLeast !== undefined) parts.push(`和牌率 ≥${g.winRatePctAtLeast}%`)
    if (g.avgNetAtLeast !== undefined) parts.push(`场均净分 ≥${g.avgNetAtLeast}`)
    if (g.allMastered) parts.push('八类题型全掌握')
  }
  return parts.join(' · ')
}

const ZHUJI_BASIS: Record<string, string> = {
  novice: '本机做题记录（任一题型累计 10 题即定级）',
  bronze: '本机专项练习正确率（近 20 题窗口）',
  silver: '本机专项练习正确率（近 20 题窗口）',
  gold: '本机专项练习正确率（近 20 题窗口）',
  platinum: '本机专项 + 牌谱；和牌率基线 23.7～24.6%／家（calibration struct 12000 局实测）',
  diamond: '本机专项 + 牌谱；放铳率仅参考（防守消融实测不分辨实力），防守由专项题考',
  apex: '本机牌谱；1 水准档 ≈ 2.6 分／局（t=33.02），50 局标准误约 ±3 分／局',
}

function zhuajiLevels(): VariantLevelGate[] {
  return RANKS.map((def) => ({
    rankId: def.id,
    rankName: def.name,
    gate: {
      text: zhuajiGateText(def),
      source: 'measured',
      basis: ZHUJI_BASIS[def.id] ?? '本机做题记录与已保存牌谱可直接判定',
    },
  }))
}

function unsetLevels(texts: Record<string, string>): VariantLevelGate[] {
  return RANKS.map((def) => ({
    rankId: def.id,
    rankName: def.name,
    gate: {
      text: texts[def.id] ?? '未定：引擎未接入，本机无法判级',
      source: 'unset',
      basis: '引擎不可玩（ruleset_id = None），本机无实测；公开规则只有文字口径，不能当阈值',
    },
  }))
}

export const VARIANT_STANDARDS: VariantStandard[] = [
  {
    kind: 'zhuaji',
    name: '贵州捉鸡麻将（贵阳）',
    shortName: '贵州捉鸡',
    playable: true,
    status: '已支持',
    engineNote: 'ruleset_id = "zhuaji_guiyang"（Implemented）；本机所有段位判据都在这一玩法下测出。',
    levels: zhuajiLevels(),
    metrics: [
      {
        label: '和牌率',
        state: 'comparable',
        note: '四家同级专家自对弈 12000 局：23.7～24.6%／家（理论零和 25.0%）。',
      },
      {
        label: '场均净分',
        state: 'comparable',
        note: '四家同级 ≈ 0；纯速度 Bot 对专家 Bot 净负约 2.6 分／局（30000 对，t=33.02）。',
      },
      {
        label: '放铳率',
        state: 'comparable',
        note: '本机可测（1.15%／手）但实测不分辨实力（旧防守口径 1.14% vs 关掉防守 1.15%，后者反而多赢），只作参考、不判级。',
      },
    ],
    whyUnmeasurable: [],
    missingModules: [],
    references: [],
  },
  {
    kind: 'sichuan',
    name: '四川麻将（血战到底）',
    shortName: '川麻',
    playable: false,
    status: '规划中',
    engineNote: '只有教学文案：variant.rs 里 ruleset_id = None、status = Planned，没有可运行的规则预设。',
    levels: unsetLevels({
      novice: '未定：引擎未接入，无法定级',
      bronze: '未定：缺门规则改变向听与切牌判断，题库需重做',
      silver: '未定：定缺后少一门进张，有效牌口径要重设',
      gold: '未定：血战多赢家，做牌路线取舍未建模',
      platinum: '未定：番型 / 刮风下雨 / 查叫 / 查花猪 结算未实现',
      diamond: '未定：多家可和改变危险度分布，模型需重标定',
      apex: '未定：和牌率 / 场均净分口径不可与捉鸡互比，需重跑基线',
    }),
    metrics: [
      {
        label: '和牌率',
        state: 'not-comparable',
        note: '血战最多 3 家和牌，结束条件是三家胡牌或摸完牌才结束；「和牌率」的分母与含义都不同。',
      },
      {
        label: '场均净分',
        state: 'not-comparable',
        note: '打缺门 / 刮风下雨（杠分）/ 查花猪 / 查大叫 改变净分构成，不能照抄捉鸡的「1 水准档 ≈ 2.6 分／局」。',
      },
      {
        label: '放铳率',
        state: 'not-comparable',
        note: '多家可和、查叫赔付不进「放铳」统计；连「被谁和」的定义都要重写。',
      },
    ],
    whyUnmeasurable: [
      '没有规则预设：`variant.rs` 里川麻 `ruleset_id = None`、`status = Planned`，只有一个测试主动断言它为 None。',
      '配置字段零消费者：`WinMode::BloodBattle` / `MissingSuitMode::DeclareAtStart` / `multi_win_policy` 在 `rules/config.rs` 声明了，但全库没有任何 `match rules.win_mode`——写一个血战 toml 引擎行为也不会变。',
      '未知 ruleset id 静默回落：`start_hand` 找不到规则就回落到默认捉鸡 → 现在给脚本传 `"sichuan"` 会跑出「标着川麻实为捉鸡」的假基线（接新玩法第一件事是把这个静默回落改成显式报错）。',
      '状态机只支持单赢家：`Phase` 只有 Discard / Claim / Settled，`settle_win` 直接置 Settled；`Settlement.winner` 是单数、`PlayerState` 没有 `is_winner` → 一家和牌即终局，血战要多赢家必须改状态机与结算结构。',
    ],
    missingModules: [
      '显式报错：未知 ruleset id 不再静默回落默认规则。',
      '规则预设：`data/rules/*.toml` 里的血战配置 + 真正消费 `win_mode / missing_suit / multi_win_policy` 的分支。',
      '状态机与结算：多赢家（`is_winner` / 复数 winner）、定缺、刮风下雨、查叫 / 查花猪。',
      '教学与出题：番型表、读牌 / 防守模型、8 类题型生成器按血战重做。',
      '基线脚本：先定义清和牌率 / 放铳率 / 场均净分的新口径，再用 `calibration` 同口径重跑，才谈得上定级。',
    ],
    references: [
      {
        label: '血战到底结束条件',
        detail: '三家胡牌或摸完牌才结束；核心是打缺门 / 刮风下雨 / 查花猪 / 查大叫。',
        source: 'public',
        url: 'https://www.mydown.com/game/470/564276470.shtml',
      },
      {
        label: '贵州捉鸡「和牌率」不可与血战互比',
        detail: '捉鸡是独胜制（一家和牌即终局），血战一家和牌后继续打。',
        source: 'measured',
      },
    ],
  },
  {
    kind: 'mcr',
    name: '国标麻将（MCR）',
    shortName: '国标',
    playable: false,
    status: '规划中',
    engineNote: '只有教学文案：variant.rs 里 ruleset_id = None、status = Planned；教学测试断言 `sample_hands == 0`。',
    levels: unsetLevels({
      novice: '未定：引擎未接入，无法定级',
      bronze: '未定：字牌进向听、花牌补花，题面与评分需重做',
      silver: '未定：144 张牌墙 + 8 番门槛，有效牌口径要重设',
      gold: '未定：可吃与副露降番，拆搭取舍需重新建模',
      platinum: '未定：8 番起和是硬门槛，需先实现番种与不计原则',
      diamond: '未定：有字牌 / 可吃 / 8 番门槛，危险度模型需重标定',
      apex: '未定：应和局口径与计分制不同，需重跑基线',
    }),
    metrics: [
      {
        label: '和牌率',
        state: 'not-comparable',
        note: '144 张（含风箭 + 8 张花牌）、8 番起和硬门槛、流局口径都不同，分母与门槛含义都变了。',
      },
      {
        label: '场均净分',
        state: 'not-comparable',
        note: '计分制（自摸三家付、点炮一家付）叠加 8 番门槛，期望结构不同；捉鸡的「1 水准档 ≈ 2.6 分／局」不适用。',
      },
      {
        label: '放铳率',
        state: 'not-comparable',
        note: '有字牌、可吃、有 8 番门槛；日麻公开数据（表筋 4.3～4.8% vs 无筋 11.9～12.2%）也不能直接套到捉鸡（捉鸡无振听）。',
      },
    ],
    whyUnmeasurable: [
      '没有规则预设：`ruleset_id = None`、`status = Planned`，与川麻一样只有文案。',
      '牌墙与计数越界：牌墙恒为 108 张（`build_wall()` 只走三门 27 种），`TileCounts` 是 `[u8; 34]` → 国标 144 张 + 8 张花牌（`Tile(34..41)`）会越界 panic。',
      '没有吃牌动作：配置里有 `allow_chi` 字段，但引擎里没有吃牌动作实现。',
      '番种表写死：`fan.rs` 的 15 个主番是字符串 match 写死的捉鸡主番（「接入新玩法只新增预设与检测器」只对「改番值」成立）；国标 81 番种与「不计原则」要另接。',
    ],
    missingModules: [
      '显式报错：未知 ruleset id 不再静默回落默认规则。',
      '牌张与牌墙：144 张、字牌与 8 张花牌（`TileCounts` 扩到 42 种或改稀疏结构）、补花流程。',
      '动作：吃牌（`allow_chi` 真正生效）与副露降番。',
      '番种与门槛：81 番种、不重复原则、8 番起和；可复用 `shanten.rs` 的字牌桶向听与 `fan.rs::resolve_main_fans`（回溯求最大权独立集）。',
      '教学 / 出题 / 基线脚本：按国标口径重做，先定义指标口径再跑。',
    ],
    references: [
      {
        label: '8 番起和与 81 番种',
        detail: '和牌番数不足 8 番不能胡；同一牌型取最高组合（不重复原则）；花牌补花；计分制自摸三家付、点炮一家付。',
        source: 'public',
      },
      {
        label: '字牌 / 番种预留',
        detail: '字牌桶的向听已实现（`shanten.rs`），`fan.rs` 的回溯求最大权独立集可复用于不计原则——但都需要国标口径的规则预设与测试才能落地。',
        source: 'public',
      },
    ],
  },
]
