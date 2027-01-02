import { invoke } from '@tauri-apps/api/core'

// ── 规则预设（唯一数据源：data/rules/*.toml） ─────────────────────

export interface RulesetMetaView {
  id: string
  name: string
  summary: string
  isDefault: boolean
  /** 牌张构成说明（预设自带；缺省由人数 / 吃碰规则推导） */
  tileSet: string
}

export interface WinGateView {
  minFanByDiscard: number
  minFanBySelfDraw: number
  passRequiredForLowFan: boolean
}

export interface ChickenRuleView {
  yaojiFan: number
  wugujiFan: number
  goldYaojiFan: number
  goldWugujiFan: number
  nextTileFan: number
  chongfengYaoji: number
  chongfengWuguji: number
  zerenYaoji: number
  zerenWuguji: number
  baoji: boolean
  requiresTing: boolean
}

export interface FanRuleView {
  id: string
  name: string
  value: number
  excludes: string[]
  detail: string
}

/** 规则预设详情：前端所有提示文案里的番值 / 门槛 / 鸡豆参数都从这里取 */
export interface RuleDetailView {
  id: string
  name: string
  summary: string
  tileSet: string
  winGate: WinGateView
  requiresPassForRon: boolean
  furitenPassWinBlock: boolean
  gangGrantsPass: boolean
  gangDianDou: number
  gangMenDou: number
  gangZhuanwanDou: number
  hasChicken: boolean
  chicken: ChickenRuleView
  fans: FanRuleView[]
  additives: FanRuleView[]
}

/** 列出全部内置规则预设（新增预设只需往 data/rules 放 toml 文件） */
export function listRulesets(): Promise<RulesetMetaView[]> {
  return invoke<RulesetMetaView[]>('list_rulesets')
}

/** 取某个规则预设的完整详情（缺省 / 未知 id 回落默认预设） */
export function getRulesetDetail(ruleset?: string | null): Promise<RuleDetailView> {
  return invoke<RuleDetailView>('get_ruleset_detail', { ruleset: ruleset ?? null })
}
