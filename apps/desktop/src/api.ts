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

/** 开一局新的随机发牌（不传 seed 则由引擎侧生成） */
export function newRound(seed?: number | null): Promise<TableView> {
  return invoke<TableView>('new_round', { seed: seed ?? null })
}

/** 获取当前牌局（无牌局时为 null） */
export function currentTable(): Promise<TableView | null> {
  return invoke<TableView | null>('current_table')
}

/** 分析当前牌局本家手牌（向听 / 进张 / 听牌 / 番型潜力 / 打牌建议 / 鸡牌） */
export function analyzeHand(): Promise<HandAnalysis | null> {
  return invoke<HandAnalysis | null>('analyze_hand')
}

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

/** 开一局对局演练（本家 vs 3 个专家级 Bot：全牌池进张 + 防守 + 报听） */
export function startPlay(seed?: number | null): Promise<PlayStateView> {
  return invoke<PlayStateView>('start_play', { seed: seed ?? null })
}

/** 读取当前对局状态 */
export function getPlayState(): Promise<PlayStateView | null> {
  return invoke<PlayStateView | null>('get_play_state')
}

/** 本家执行动作（其后 Bot 自动推进） */
export function playAction(action: ActionPayload): Promise<PlayStateView> {
  return invoke<PlayStateView>('play_action', { action })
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

/** 牌型图鉴数据 */
export function getFanCatalog(): Promise<FanCatalogView> {
  return invoke<FanCatalogView>('get_fan_catalog')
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
