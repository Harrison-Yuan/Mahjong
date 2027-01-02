import { invoke } from '@tauri-apps/api/core'
import type { ScoreSheet, TileView } from './table'

// ── 对局演练（M2） ────────────────────────────────────────────────

export type MeldKindKey = 'peng' | 'gang_ming' | 'gang_an' | 'gang_bu'

export interface MeldView {
  kind: MeldKindKey
  label: string
  tile: TileView
  isGang: boolean
}

export interface DiscardView {
  tile: TileView
  tsumogiri: boolean
}

/** 最近几手弃牌时间线的一项（按时间先后，最后一项是刚打的那张） */
export interface RecentDiscardView {
  seat: number
  tile: TileView
  tsumogiri: boolean
}

export interface PlayPlayerView {
  seat: number
  isDealer: boolean
  isCurrent: boolean
  isHuman: boolean
  hand: TileView[]
  handCount: number
  melds: MeldView[]
  discards: DiscardView[]
  declaredTing: boolean
  hasPass: boolean
  /** 过水：本巡放弃过点胡，到再次摸牌/碰杠前不能再点胡 */
  passedWin: boolean
  turns: number
}

export interface ChickenStateView {
  indicator: TileView | null
  chickenTile: TileView | null
  goldYaoji: boolean
  goldWuguji: boolean
  firstYaojiDiscard: number | null
  firstWugujiDiscard: number | null
}

export type ActionPayload =
  | { type: 'discard'; tile: number }
  | { type: 'peng'; tile: number }
  | { type: 'gang_ming'; tile: number }
  | { type: 'gang_an'; tile: number }
  | { type: 'gang_bu'; tile: number }
  | { type: 'win' }
  | { type: 'pass' }
  | { type: 'declare_ting'; discard: number }

export interface ActionOption {
  type: string
  label: string
  tile: TileView | null
  action: ActionPayload
}

export interface SettleLineView {
  id: string
  label: string
  detail: string
  kind: string
  fan: number
  from: number | null
  to: number
  amount: number
}

export interface SettlementView {
  outcome: 'win' | 'draw'
  outcomeText: string
  winner: number | null
  winTile: TileView | null
  selfDraw: boolean
  robKong: boolean
  from: number | null
  fanSheet: ScoreSheet | null
  lines: SettleLineView[]
  net: number[]
  gangPoints: number
  chickenPoints: number
  ting: boolean[]
  nextDealer: number
  nextLianZhuang: number
  indicator: TileView | null
  chickenTile: TileView | null
  goldYaoji: boolean
  goldWuguji: boolean
  chajiao: boolean
}

export interface PlayStateView {
  seed: number
  ruleset: string
  rulesetName: string
  dealer: number
  current: number
  lianZhuang: number
  wallRemaining: number
  phase: 'discard' | 'claim' | 'settled'
  discardsTotal: number
  players: PlayPlayerView[]
  /** 本家刚摸进的那张牌（轮到本家出牌且确实是摸牌时为 TileView，否则 null） */
  drawnTile: TileView | null
  /** 最近 6 手弃牌（含被碰杠取走的），按时间先后排列 */
  recentDiscards: RecentDiscardView[]
  chickens: ChickenStateView
  humanActions: ActionOption[]
  isHumanTurn: boolean
  settlement: SettlementView | null
}

export interface FanCatalogView {
  ruleset: string
  name: string
  fans: Array<{ id: string; name: string; value: number; excludes: string[]; detail: string }>
  additives: Array<{ id: string; name: string; value: number; excludes: string[]; detail: string }>
  chicken: Record<string, number | boolean>
  gang: Record<string, number | boolean>
}

/** 开一局对局演练（本家 vs 3 个专家级 Bot：全牌池进张 + 防守 + 报听），按所选规则预设 */
export function startPlay(
  seed?: number | null,
  ruleset?: string | null,
): Promise<PlayStateView> {
  return invoke<PlayStateView>('start_play', { seed: seed ?? null, ruleset: ruleset ?? null })
}

/** 读取当前对局状态 */
export function getPlayState(): Promise<PlayStateView | null> {
  return invoke<PlayStateView | null>('get_play_state')
}

/** 本家执行动作（其余座位由前端调 stepPlay 逐拍推进） */
export function playAction(action: ActionPayload): Promise<PlayStateView> {
  return invoke<PlayStateView>('play_action', { action })
}

/** 让下一个 Bot 走一步（轮到本家 / 已结束时原样返回） */
export function stepPlay(): Promise<PlayStateView> {
  return invoke<PlayStateView>('step_play')
}

export interface ActionRecordView {
  seat: number
  action: ActionPayload
}

/** 一局可复现牌谱（seed + 发牌座位 + 动作序列） */
export interface ReplayRecordView {
  seed: number
  ruleset: string
  dealer: number
  lianZhuang: number
  actions: ActionRecordView[]
}

export interface ReplayStatsView {
  games: number
  wins: number
  selfDraws: number
  discardWins: number
  dealIns: number
  draws: number
  totalNet: number
  avgNet: number
  winRatePct: number
  avgWinFan: number
  bestNet: number
  worstNet: number
  /** 本人出牌总手数（放铳率的分母） */
  myDiscards: number
  /** 放铳率 = 放铳次数 / 本人出牌手数 × 100 */
  dealInRatePct: number
  /** 本人报听过的局数 */
  tingGames: number
  tingRatePct: number
  /** 本人杠的总次数（暗杠 / 明杠 / 补杠） */
  gangs: number
  gangPerGame: number
  /** 本人碰的总次数 */
  pengs: number
}

/** 取当前已结束对局的牌谱（未结算时为 null） */
export function getPlayReplay(): Promise<ReplayRecordView | null> {
  return invoke<ReplayRecordView | null>('get_play_replay')
}

/** 重放牌谱到第 step 步（复盘用） */
export function replayAt(
  record: ReplayRecordView,
  step: number,
  revealAll: boolean,
): Promise<PlayStateView> {
  return invoke<PlayStateView>('replay_at', { record, step, revealAll })
}

/** 汇总个人（本家）对局统计 */
export function replayStats(records: ReplayRecordView[]): Promise<ReplayStatsView> {
  return invoke<ReplayStatsView>('replay_stats', { records })
}

/** 牌型图鉴数据（按所选规则预设返回） */
export function getFanCatalog(ruleset?: string | null): Promise<FanCatalogView> {
  return invoke<FanCatalogView>('get_fan_catalog', { ruleset: ruleset ?? null })
}

export interface CoachWaitView {
  tile: TileView
  remaining: number
}

export interface CoachMoveView {
  tile: TileView
  shantenAfter: number
  ukeireTotal: number
  isBest: boolean
  winChancePct: number
  reasons: string[]
  tenpaiWaits: CoachWaitView[]
  dangerScore: number
  dangerLabel: string
  /** 约束采样放铳概率 0..=100 */
  dealInPct: number
}

export interface CoachRouteReadView {
  routeId: string
  label: string
  confidence: number
  evidence: string
  suit: number | null
}

export interface CoachOpponentReadView {
  seat: number
  name: string
  tenpaiScore: number
  tenpaiLabel: string
  suitTension: number[]
  routes: CoachRouteReadView[]
  notes: string[]
  hasPass: boolean
  declaredTing: boolean
  meldCount: number
  /** 座位防守权重：下家 1.15 / 对家 1.0 / 上家 0.9（点炮给下家代价最高） */
  pressure: number
  /** 约束采样：该对手已听牌时打各牌种被其和的条件概率 0..=100（按牌种索引） */
  conditionalPct: number[]
  /** 约束采样：综合放铳概率 0..=100（按牌种索引） */
  dealInPct: number[]
  /** 实际参与统计的听牌手牌样本数 */
  samplesUsed: number
}

export interface CoachDrawView {
  tile: TileView
  remaining: number
  hitPct: number
  arrivePct: number
  why: string
  isWin: boolean
}

export interface CoachRouteChanceView {
  routeId: string
  label: string
  fan: number
  distance: number
  ukeireTotal: number
  arrivePct: number
  naturalPct: number
  edge: number
  basis: string
}

export interface MemoryItemView {
  kind: string
  title: string
  detail: string
  tiles: TileView[]
  seats: number[]
  weight: number
}

export interface TableReadView {
  stage: number
  /** 牌局阶段：开局 / 中盘 / 末盘 */
  stageLabel: string
  /** 该阶段的一句话重点（教练解释用） */
  stageFocus: string
  opponents: CoachOpponentReadView[]
  memory: MemoryItemView[]
  memorySummary: string
  dangerScores: number[]
  dangerLabels: string[]
  /** 按牌种索引（0..34）的约束采样综合放铳概率 0..=100（三家并集） */
  dangerDealInPct: number[]
}

export interface CoachAdviceView {
  action: 'win' | 'discard' | 'gang' | 'peng' | 'pass'
  headline: string
  reasons: string[]
  recommendedTiles: TileView[]
  shantenAfter: number
  ukeireTotal: number
  tenpaiWaits: CoachWaitView[]
  winChancePct: number
  winChanceLabel: string
  winChanceBasis: string
  moves: CoachMoveView[]
  gateHint: string | null
  chickenHint: string | null
  routeHint: string | null
  defenseHint: string | null
  shapeNotes: string[]
  effectiveDraws: CoachDrawView[]
  /** 改良牌：摸到后不降向听，但能把形状/进张变好 */
  improvementDraws: CoachDrawView[]
  routeChances: CoachRouteChanceView[]
  memory: MemoryItemView[]
  memorySummary: string
}

/** 实时教练：本家可行动时返回建议与和牌率参考 */
export function getPlayCoach(): Promise<CoachAdviceView | null> {
  return invoke<CoachAdviceView | null>('get_play_coach')
}

/** 牌桌读牌：对手牌型推断与每张牌危险度（依据公开牌面动态计算） */
export function getPlayRead(): Promise<TableReadView | null> {
  return invoke<TableReadView | null>('get_play_read')
}
