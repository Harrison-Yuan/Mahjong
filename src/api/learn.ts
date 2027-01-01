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
  conclusions: string[]
  methodNote: string
}

export interface PriorityRuleView {
  rank: number
  name: string
  action: string
  reason: string
  example: TileView[]
  exampleNote: string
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
  terms: TermView[]
  patterns: PatternLessonView[]
  waitShapes: WaitShapeView[]
  /** 打牌地基（五搭子 / 先定将 / 好形愚形） */
  basics: StrategyView[]
  strategies: StrategyView[]
  stats: LearnStatsView
  tenpaiStrategy: TenpaiStrategyView
  priorityRules: PriorityRuleView[]
  shapes: ShapeGuideView[]
  shapeCase: ShapeCaseView
  planningLessons: StrategyView[]
  variant: VariantInfoView
}

/** 获取系统教学内容（术语 / 牌型概率 / 听牌形态 / 策略） */
export function getCurriculum(): Promise<CurriculumView> {
  return invoke<CurriculumView>('get_curriculum')
}
