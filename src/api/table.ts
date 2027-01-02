import { invoke } from '@tauri-apps/api/core'


export type TileSuit = 'wan' | 'tong' | 'tiao' | 'honor'

export interface TileView {
  index: number
  suit: TileSuit
  rank: number
  label: string
}

export interface PlayerView {
  seat: number
  isDealer: boolean
  hand: TileView[]
}

export interface TableView {
  seed: number
  dealer: number
  wallRemaining: number
  ruleset: string
  rulesetName: string
  players: PlayerView[]
}

export interface ScoreLine {
  id: string
  label: string
  value: number
  kind: 'main_fan' | 'additive'
  detail: string
}

export interface ScoreSheet {
  lines: ScoreLine[]
  fanTotal: number
  mainFanTotal: number
  form: string
  canWinByDiscard: boolean
  canWinBySelfDraw: boolean
  gateReason: string | null
}

export interface UkeireTile {
  tile: TileView
  remaining: number
}

export interface Ukeire {
  total: number
  tiles: UkeireTile[]
}

export interface Wait {
  tile: TileView
  remaining: number
  byDiscard: ScoreSheet
  bySelfDraw: ScoreSheet
  winnable: boolean
}

export interface ShantenInfo {
  standard: number
  sevenPairs: number | null
  best: number
}

export interface FanPotential {
  fanId: string
  name: string
  value: number
  progress: number
  distance: number
  note: string
}

export interface Reason {
  code: string
  text: string
}

export interface DiscardCandidate {
  tile: TileView
  shantenAfter: number
  ukeire: Ukeire
  ev: number
  reasons: Reason[]
  tenpai: Wait[]
}

export interface Route {
  name: string
  fanId: string | null
  shanten: number
  ukeireTotal: number
  expectedFanMin: number
  expectedFanMax: number
  note: string
}

export interface ChickenAdvice {
  yaojiCount: number
  wugujiCount: number
  potentialFan: number
  notes: string[]
}

export interface HandAnalysis {
  seed: number
  ruleset: string
  rulesetName: string
  structuralTiles: number
  winning: boolean
  shanten: ShantenInfo
  ukeire: Ukeire
  tenpai: Wait[]
  fanPotential: FanPotential[]
  discardAdvice: DiscardCandidate[]
  routes: Route[]
  chicken: ChickenAdvice
}

/** 开一局新的随机发牌（不传 seed 则由引擎侧生成；ruleset 选择规则预设） */
export function newRound(
  seed?: number | null,
  ruleset?: string | null,
): Promise<TableView> {
  return invoke<TableView>('new_round', { seed: seed ?? null, ruleset: ruleset ?? null })
}

/** 获取当前牌局（无牌局时为 null） */
export function currentTable(): Promise<TableView | null> {
  return invoke<TableView | null>('current_table')
}

/** 分析当前牌局本家手牌（向听 / 进张 / 听牌 / 番型潜力 / 打牌建议 / 鸡牌） */
export function analyzeHand(): Promise<HandAnalysis | null> {
  return invoke<HandAnalysis | null>('analyze_hand')
}
