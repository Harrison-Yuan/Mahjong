import { invoke } from '@tauri-apps/api/core'
import type { ScoreSheet, TileView } from './table'
import type { DiscardView, MeldView } from './play'

// ── 专项练习 ──────────────────────────────────────────────────────

export type DrillKindKey = 'shanten' | 'discard' | 'route' | 'ukeire' | 'waits' | 'fan' | 'read'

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
  /** 题型分类标签（如“两面听”“好形一向听”“清龙背”“副露领先”） */
  pattern: string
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
  leftovers: TileView[]
  shapeNotes: string[]
  message: string
}

export interface DrillDiscardCandidate {
  tile: TileView
  shantenAfter: number
  ukeireTotal: number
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
}

/** 生成下一道练习题 */
export function nextDrill(kind: DrillKindKey, seed?: number | null): Promise<DrillQuestionView> {
  return invoke<DrillQuestionView>('next_drill', { kind, seed: seed ?? null })
}

/** 提交练习答案：向听题为 0..4 桶，弃牌题为牌种索引 */
export function answerDrill(answer: number): Promise<DrillFeedbackView> {
  return invoke<DrillFeedbackView>('answer_drill', { answer })
}
