import { invoke } from '@tauri-apps/api/core'
import type { ScoreSheet, TileView } from './table'
import type { DiscardView, MeldView } from './play'

// ── 专项练习 ──────────────────────────────────────────────────────

export type DrillKindKey = 'shanten' | 'discard' | 'route' | 'ukeire' | 'waits' | 'fan' | 'read' | 'defense'

export interface UkeireTileView {
  tile: TileView
  remaining: number
}

export interface ReadOpponentView {
  seat: number
  name: string
  melds: MeldView[]
  discards: TileView[]
  declaredTing: boolean
  hasPass: boolean
  handCount: number
}

/** 防守题：一家对手的公开牌面 + 威胁评估 */
export interface DefenseOpponentView {
  seat: number
  /** 下家 / 对家 / 上家 */
  name: string
  melds: MeldView[]
  discards: TileView[]
  declaredTing: boolean
  hasPass: boolean
  handCount: number
  tenpaiScore: number
  tenpaiLabel: string
  /** 座位防守权重：下家 1.15 / 对家 1.0 / 上家 0.9 */
  pressure: number
}

export interface DefenseSetupView {
  opponents: DefenseOpponentView[]
  /** 开局 / 中盘 / 末盘 */
  stageLabel: string
  /** 该阶段的注意力重点 */
  stageFocus: string
  wallRemaining: number
}

export interface DefenseCandidateView {
  tile: TileView
  shantenAfter: number
  ukeireTotal: number
  danger: number
  /** 安全 / 中等 / 偏危险 / 危险 */
  dangerLabel: string
  dealInPct: number
  /** 分家放铳率：[下家, 对家, 上家] */
  perSeat: [number, number, number]
  /** 是否是该家的现物：[下家, 对家, 上家] */
  genbutsu: [boolean, boolean, boolean]
  isBest: boolean
}

export interface DefenseRevealView {
  name: string
  hand: TileView[]
  shanten: number
}

export interface DefenseFeedbackView {
  correct: boolean
  message: string
  /** "选最安全的一张" | "该不该收手" | "最容易点炮的一张" */
  pattern: string
  stageLabel: string
  candidates: DefenseCandidateView[]
  answerTile: TileView
  answerReasons: string[]
  reveals: DefenseRevealView[]
}

export interface DrillQuestionView {
  kind: DrillKindKey
  tiles: TileView[]
  /** 进张题：指定要打出的牌 */
  discard: TileView | null
  /** 进张 / 算番题的数字选项 */
  options: number[]
  /** 算番题：和牌张与口径 */
  winTile: TileView | null
  selfDraw: boolean
  hasPass: boolean
  /** 读牌题：三家对手公开信息 */
  opponents: ReadOpponentView[]
  wallRemaining: number
  discardsTotal: number
  /** 题型分类标签（如“两面听”“好形一向听”“清龙背”“副露领先”；防守题是子题型） */
  pattern: string
  /** 防守题：牌局阶段 + 三家公开牌面 */
  defense: DefenseSetupView | null
}

export interface ShantenGroupView {
  tiles: TileView[]
  kind: string
}

export interface ShantenFeedbackView {
  correct: boolean
  answerBucket: number
  answerExact: number
  melds: number
  taatsu: number
  pair: number
  meldGroups: ShantenGroupView[]
  taatsuGroups: ShantenGroupView[]
  pairGroup: TileView[] | null
  /** 富余块：形状合格但没进公式的搭子（面子+搭子已满 4 块，或将牌只算一对） */
  surplusGroups: ShantenGroupView[]
  leftovers: TileView[]
  shapeNotes: string[]
  message: string
}

export interface DrillDiscardCandidate {
  tile: TileView
  shantenAfter: number
  ukeireTotal: number
  /** 打后保留五块的搭子质量分（面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1） */
  quality: number
  /** 打后富余块里最好一块的分（0 = 没有富余块） */
  reserve: number
  /** 打后保留块之间的重叠等张种数 */
  overlap: number
  isBest: boolean
}

export interface DiscardFeedbackView {
  quality: 'best' | 'same_shanten' | 'regress'
  correct: boolean
  message: string
  chosen: DrillDiscardCandidate
  bestDiscards: TileView[]
  bestShanten: number
  candidates: DrillDiscardCandidate[]
  shapeNotes: string[]
  /** "常规效率" | "多搭取舍" */
  pattern: string
  /** 多搭题：题面 14 张的分块清单（保留五块 / 富余块 / 浮牌 / 结论） */
  blockPlan: string[]
}

export interface RouteOptionView {
  route: string
  label: string
  value: number
  distance: number
  progress: number
  available: boolean
  /** 承诺按该路线做的成功概率 */
  arrivePct: number
  /** 不改打法、顺其自然的出现概率 */
  naturalPct: number
  /** 相对按最快向听打的期望净分差（分/局） */
  edge: number
}

export interface RouteFeedbackView {
  correct: boolean
  chosen: string
  /** 应瞄准的牌型 */
  target: string
  targetLabel: string
  /** 实测值得改做的牌型（ping-hu = 按最快向听打） */
  action: string
  actionLabel: string
  bestShanten: number
  message: string
  options: RouteOptionView[]
}

export interface UkeireFeedbackView {
  correct: boolean
  chosen: number
  answerTotal: number
  effective: UkeireTileView[]
  bestDiscards: TileView[]
  message: string
}

export interface WaitsFeedbackView {
  correct: boolean
  chosen: TileView[]
  waits: UkeireTileView[]
  missed: TileView[]
  extra: TileView[]
  message: string
}

export interface FanFeedbackView {
  correct: boolean
  chosen: number
  answerFan: number
  sheet: ScoreSheet
  canWinByDiscard: boolean
  canWinBySelfDraw: boolean
  message: string
}

export interface ReadRevealView {
  name: string
  seat: number
  hand: TileView[]
  melds: MeldView[]
  shanten: number
  declaredTing: boolean
  tenpaiScore: number
  tenpaiLabel: string
  notes: string[]
}

export interface ReadFeedbackView {
  correct: boolean
  chosenIndex: number
  answerIndex: number
  reveals: ReadRevealView[]
  message: string
}

export interface DrillFeedbackView {
  kind: DrillKindKey
  shanten: ShantenFeedbackView | null
  discard: DiscardFeedbackView | null
  route: RouteFeedbackView | null
  ukeire: UkeireFeedbackView | null
  waits: WaitsFeedbackView | null
  fan: FanFeedbackView | null
  read: ReadFeedbackView | null
  defense: DefenseFeedbackView | null
}

/** 某档出题强度的「题目侧重」：文案由引擎给出，与筛选条件同源，不在前端各写一份 */
export interface StrengthProfileView {
  level: number
  label: string
  focus: string
  skip: string
}

/**
 * 生成下一道练习题。
 * `level`：出题强度 1..7，跟段位走（缺省 4 = 不筛题型）
 * `ruleset`：规则预设 id，算番 / 听口 / 路线 / 读牌 / 防守按所选规则出题
 */
export function nextDrill(
  kind: DrillKindKey,
  seed?: number | null,
  level?: number | null,
  ruleset?: string | null,
): Promise<DrillQuestionView> {
  return invoke<DrillQuestionView>('next_drill', {
    kind,
    seed: seed ?? null,
    level: level ?? null,
    ruleset: ruleset ?? null,
  })
}

/** 查某档强度实际多出 / 回避哪类题 */
export function drillProfile(level: number): Promise<StrengthProfileView> {
  return invoke<StrengthProfileView>('drill_profile', { level })
}

/** 提交练习答案：向听题为 0..4 桶，弃牌题为牌种索引 */
export function answerDrill(answer: number): Promise<DrillFeedbackView> {
  return invoke<DrillFeedbackView>('answer_drill', { answer })
}
