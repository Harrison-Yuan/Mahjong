import { invoke } from '@tauri-apps/api/core'
import type { TileView } from './table'

// ── 系统教学 ──────────────────────────────────────────────────────

export interface TermView {
  id: string
  category: string
  name: string
  definition: string
  example: TileView[]
  exampleNote: string
}

export interface PatternLessonView {
  fanId: string
  name: string
  value: number
  occurrencePct: number
  difficulty: number
  example: TileView[]
  exampleWinTile: TileView
  summary: string
  tips: string
}

export interface WaitTileView {
  tile: TileView
  remaining: number
}

export interface WaitShapeView {
  id: string
  name: string
  example: TileView[]
  description: string
  tip: string
  waits: WaitTileView[]
  totalRemaining: number
}

export interface StrategyView {
  id: string
  level: number
  levelName: string
  title: string
  summary: string
  points: string[]
}

export interface LearnStatsView {
  sampleHands: number
  winRatePct: number
  selfDrawSharePct: number
  discardWinSharePct: number
  avgTotalFan: number
  avgMainFan: number
  startShantenPct: number[]
  methodNote: string
}

export interface TenpaiBucketView {
  label: string
  n: number
  winRatePct: number
  tenpaiRatePct: number | null
  avgNet: number
}

export interface PassStatView {
  label: string
  n: number
  winRatePct: number
  pointWinRatePct: number
  avgNet: number
}

export interface CategoryNetView {
  label: string
  n: number
  avgNet: number
  fanNet: number
  gangNet: number
  chickenNet: number
  chajiaoNet: number
  penaltyNet: number
}

export interface FanNetView {
  name: string
  count: number
  avgNet: number
}

export interface WaitTruthBucketView {
  label: string
  n: number
  /** 天真口径 %：把账面枚数全当在墙里 */
  naivePct: number
  /** 墙内真值口径 %：本局牌墙里实际存在的枚数 */
  truthPct: number
  /** 实测自摸 % */
  measuredPct: number
}

/** 下叫后「账面等张 → 墙内真值」三口径实测（calibration theory） */
export interface WaitTruthView {
  sampleHands: number
  /** 平均账面等张（4 − 自己手里已有） */
  avgFace: number
  /** 其中真在牌墙里的平均枚数 */
  avgWall: number
  /** 墙内 / 账面 系数 */
  wallFactor: number
  measuredPct: number
  naivePct: number
  expectedPct: number
  truthPct: number
  buckets: WaitTruthBucketView[]
}

export interface TenpaiStrategyView {
  sampleHands: number
  sampleSeats: number
  startShanten: TenpaiBucketView[]
  waitRemaining: TenpaiBucketView[]
  waitKinds: TenpaiBucketView[]
  tenpaiTurn: TenpaiBucketView[]
  passStats: PassStatView[]
  categoryNet: CategoryNetView[]
  winMethod: TenpaiBucketView[]
  fanNet: FanNetView[]
  waitTruth: WaitTruthView
  conclusions: string[]
  methodNote: string
}

export interface PriorityRuleView {
  rank: number
  name: string
  action: string
  reason: string
  /** 实战含义：这型牌在牌桌上到底值什么、什么局面下例外 */
  playMeaning: string
  example: TileView[]
  exampleNote: string
}

/** 复合形四个角色（定海 / 主力 / 潜力 / 替补）的实战讲解 */
export interface RoleGuideView {
  /** Anchor / Core / Flex / Reserve */
  role: string
  /** 定海形 / 主力形 / 潜力形 / 替补形 */
  name: string
  /** 留牌优先级 1..4（1 最该留） */
  priority: number
  /** 引擎判据 */
  measure: string
  /** 实战含义 */
  meaning: string
  /** 什么时候动它、从哪儿拆起 */
  whenToBreak: string
  /** 学员最常犯的错 */
  pitfall: string
  /** 做题口令 */
  cue: string
  /** 代表牌型（万子） */
  anchors: TileView[][]
}

export interface ShapeCaseCandidateView {
  tile: TileView
  shantenAfter: number
  ukeireTotal: number
  isBest: boolean
}

export interface ShapeCaseView {
  title: string
  scenario: string
  hand: TileView[]
  bestShanten: number
  bestDiscards: TileView[]
  candidates: ShapeCaseCandidateView[]
  takeaway: string
}

export interface ShapeGuideView {
  family: string
  familyName: string
  ranks: TileView[]
  note: string
  /** 随机起手 13 张出现该形状的概率（%），引擎实测；无实测数据为 null */
  occurrencePct: number | null
  /** 有效进张牌种数（1..9 逐张枚举，只数真能让这组变强的牌） */
  ukeKinds: number
  /** 有效进张账面枚数 */
  ukeTiles: number
  /** 其中「一步就多出一副成品面子」的枚数 */
  ukeMeldTiles: number
  /** 这组牌自己贡献的向听单位（面子算 2、搭子/对子算 1） */
  units: number
  /** 策略角色：定海形 / 主力形 / 潜力形 / 替补形 */
  role: string
  /** 留牌优先级 1..4（1 最该留） */
  priority: number
  /** 角色对应的一句话提示 */
  roleHint: string
  /** 同家族同进张档的点位数量（含本条） */
  variantCount: number
  /** 被折叠掉的同档点位（万子数字串，如「4567、2344」） */
  also: string
}

/** 图鉴按家族分组后的展示结构（由 LearnView 从 curriculum.shapes 聚合出来） */
export interface ShapeGroupView {
  family: string
  name: string
  items: ShapeGuideView[]
  /** 该家族各点位的平均有效进张枚数 */
  ukeAvg: number
  /** 该家族最好的留牌优先级（1 最该留）与对应角色 */
  priority: number
  role: string
  /** 折叠进来的点位总数（该家族在图鉴里占几条代表项 × 各条同档点位数） */
  variants: number
  /** 一组占几张牌 */
  size: number
  /** 同张数的家族里按平均进张的名次（1 最强） */
  rankInSize: number
  /** 同张数一共有几个家族 */
  sizeCount: number
}

export interface VariantRoadmapView {
  kind: string
  name: string
  shortName: string
  status: string
  stance: string
  focus: string[]
}

export interface VariantInfoView {
  kind: string
  key: string
  name: string
  shortName: string
  status: string
  tileSet: string
  keyRules: string[]
  stance: string
  teachingFocus: string[]
  variantNotes: string[]
  defenseNotes: string[]
  routePriorities: string[]
  roadmap: VariantRoadmapView[]
}

export interface CurriculumView {
  /** 本次教学内容对应的规则预设（引擎按所选预设生成） */
  rulesetId: string
  rulesetName: string
  terms: TermView[]
  patterns: PatternLessonView[]
  waitShapes: WaitShapeView[]
  /** 打牌地基（五搭子 / 先定将 / 好形愚形） */
  basics: StrategyView[]
  strategies: StrategyView[]
  stats: LearnStatsView
  tenpaiStrategy: TenpaiStrategyView
  priorityRules: PriorityRuleView[]
  /** 复合形角色实战讲解（与图鉴徽标同源） */
  roleGuides: RoleGuideView[]
  shapes: ShapeGuideView[]
  shapeCase: ShapeCaseView
  planningLessons: StrategyView[]
  variant: VariantInfoView
}

/** 获取系统教学内容（术语 / 牌型概率 / 听牌形态 / 策略），按所选规则预设生成 */
export function getCurriculum(ruleset?: string | null): Promise<CurriculumView> {
  return invoke<CurriculumView>('get_curriculum', { ruleset: ruleset ?? null })
}
