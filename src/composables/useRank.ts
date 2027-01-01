import { computed, ref, shallowRef, toValue, type MaybeRefOrGetter } from 'vue'
import { replayStats, type DrillKindKey, type ReplayStatsView } from '../api'
import { loadReplays } from './useReplayHistory'
import type { ModeStats } from './useDrillProgress'

/** 训练判据窗口：与 useDrillProgress 保留的最近题数（RECENT_KEEP）一致 */
export const RANK_WINDOW = 20
/** 掌握口径：与 useDrillProgress 一致，近 10 题 ≥90% */
const MASTERY_WINDOW = 10
const MASTERY_PCT = 90
/** 定级起点：任一题型累计做满这么多题即算起步 */
const NOVICE_MIN_TOTAL = 10
/** 天梯分：1000 分 = 长期场均净分 0；1 分净分 = 25 分天梯（实测 1 个水准档 ≈ 2.6 分/局 ≈ 65 分） */
const LADDER_BASE = 1000
const LADDER_PER_NET = 25
const LADDER_KEEP = 30
/** v2：加了星级 / 赛季 / 保级字段，旧档（v1）在 loadStorage 里迁移 */
const STORAGE_KEY = 'mahjong.rank.v2'
const LEGACY_KEY = 'mahjong.rank.v1'

/** 与 api/drill.ts 的 DrillKindKey 一一对应（8 类题型） */
export const RANK_DRILL_KINDS: DrillKindKey[] = [
  'shanten',
  'discard',
  'route',
  'ukeire',
  'waits',
  'fan',
  'read',
  'defense',
]

/** 题型短名：判据文字与「去练」按钮都用它 */
export const RANK_DRILL_NAMES: Record<DrillKindKey, string> = {
  shanten: '看向听数',
  discard: '选弃牌',
  route: '做牌路线',
  ukeire: '数进张',
  waits: '听口识别',
  fan: '算番门槛',
  read: '对手推测',
  defense: '防守收手',
}

export interface RankDrillReq {
  kind: DrillKindKey
  /** 近 `minQuestions` 题正确率下限（含） */
  pct: number
  minQuestions: number
  label: string
}

export interface RankGameReq {
  /** 参与判定的最少牌谱局数（不足时其余对局判据显示「样本不足」） */
  minGames?: number
  winRatePctAtLeast?: number
  avgNetAtLeast?: number
  /** 8 类题型全部达到掌握线 */
  allMastered?: boolean
}

export interface RankRequirement {
  /** 训练判据：某个题型的近 20 题正确率下限（含最少题量） */
  drills?: RankDrillReq[]
  /** 对局判据：键名与 ReplayStatsView 对齐，附方向（>= 或 <=） */
  games?: RankGameReq
}

export interface RankDef {
  id: string
  name: string
  /** 一句话：这一级要会什么 */
  need: string
  /** 为什么门槛卡在这里 */
  why: string
  /** 能力清单 */
  ability: string[]
  requires: RankRequirement
  /** 该练哪几类（页面按钮直接跳过去） */
  drillHint: DrillKindKey[]
  /** 这一档大约要挤掉多少人 + 参照来源（公开天梯分位，不是本机人群） */
  percentile: string
}

/**
 * 七级天梯。判据数值锚定引擎实测基线（`examples/calibration.rs`，专家四家自对弈 12000 局；
 * Bot 默认 `defense_scale = 0`，见 `crates/mahjong-core/src/bot.rs` 的 `ExpertBot` 文档）：
 * 和牌率 23.7～24.6%／家、放铳 1.15%／手、荒庄 3.26%、场均净分 ≈ 0、座位偏置 0.88pt、
 * 纯速度 Bot 对专家 Bot 净负约 2.6 分／局（t=33.02）→ 1 个水准档 ≈ 2.6 分／局。
 * 放铳率不作判据、只作参考：防守消融（`bot_arena` 30000 对配对局）里旧防守口径
 * 1.14%／手、完全关掉防守 1.15%／手，几乎不动，而关掉防守反而每局多赢约 0.5 分（t=6.24）
 * ——放铳率分辨不出实力，防守能力改由 defense／read 专项题正确率衡量。
 *
 * `percentile` 一栏只是「这一级大概要挤掉多少人」的结构参照，取自公开的日麻天梯
 * （雀魂 / 天凤的段位分布），因为本机没有人群数据；玩法不同，不能当成捉鸡玩家分布读。
 */
export const RANKS: RankDef[] = [
  {
    id: 'novice',
    name: '见习 · 未定级',
    need: '认得牌、知道捉鸡的豆与鸡是什么',
    why: '段位必须有判据才有意义：做题量太少时，系统分得清你是真会算还是连蒙带猜，所以起点不设门槛，只等你攒够样本。',
    ability: [
      '分清万、筒、条与字牌，看得懂牌河和副露',
      '知道捉鸡麻将的豆是通行证，鸡牌会改变结算',
      '走得完一局：摸牌、出牌、碰杠、下叫、和牌',
    ],
    requires: {},
    drillHint: ['shanten'],
    percentile: '未定级：不设门槛，攒够样本即起步（公开天梯的新号定级赛同理）',
  },
  {
    id: 'bronze',
    name: '青铜 · 看得懂牌',
    need: '数得清向听：8 − 2×面子 − 半成品 − 将',
    why: '向听是这手牌的里程表：向听数错一步，进张、选弃牌、做牌路线全跟着错，所以第一道门槛只卡这一件地基事。',
    ability: [
      '一眼圈出面子、半成品、将牌，报出正确向听数',
      '知道面子加半成品最多算四块，多余的先不看',
      '选弃牌时不再无谓退向听',
    ],
    requires: {
      drills: [
        { kind: 'shanten', pct: 90, minQuestions: 20, label: RANK_DRILL_NAMES.shanten },
        { kind: 'discard', pct: 80, minQuestions: 20, label: RANK_DRILL_NAMES.discard },
      ],
    },
    drillHint: ['shanten', 'discard'],
    percentile: '约前 70%：参照雀魂公开分布的「初心～雀士」区间，只要肯做题就该站住',
  },
  {
    id: 'silver',
    name: '白银 · 算得清进张',
    need: '数得清有效牌、认得全听口',
    why: '捉鸡是独胜制，先下叫的就是赢家：这一级靠的是有效进张数，算不清进张，快慢只能靠感觉，先下叫的权利也就交给了别人。',
    ability: [
      '打掉一张后能数出还有哪几种、总共几张有效牌',
      '听牌时列得全听口，不漏嵌张、边张与多面听',
      '用进张张数比较候选弃牌，而不是凭牌形好看',
    ],
    requires: {
      drills: [
        { kind: 'ukeire', pct: 85, minQuestions: 20, label: RANK_DRILL_NAMES.ukeire },
        { kind: 'waits', pct: 80, minQuestions: 20, label: RANK_DRILL_NAMES.waits },
      ],
    },
    drillHint: ['ukeire', 'waits'],
    percentile: '约前 50%：只做对向听与进张、认得全听口，就到得了中位线',
  },
  {
    id: 'gold',
    name: '黄金 · 拆得对搭子',
    need: '六搭能拆对：进张打平时比五块质量与富余块',
    why: '中盘是分水岭：同样两向听，搭子拆错的人看着张数一样，实际要多绕一整巡——慢一步就被别人先下叫、先点炮。',
    ability: [
      '手牌超过五块时先定留哪五块、拆哪一块',
      '进张数打平时比搭子质量（两面 > 嵌张／边张）与富余块',
      '判断该按最快向听打，还是值得改做七对／大对子／清一色',
    ],
    requires: {
      drills: [
        { kind: 'discard', pct: 90, minQuestions: 20, label: RANK_DRILL_NAMES.discard },
        { kind: 'route', pct: 75, minQuestions: 20, label: RANK_DRILL_NAMES.route },
      ],
    },
    drillHint: ['discard', 'route'],
    percentile: '约前 35%：天凤活跃用户里低段占多数，能拆对六搭就已在中位线以上',
  },
  {
    id: 'platinum',
    name: '铂金 · 算得清账',
    need: '算得清番与门槛：无豆点胡要 ≥5 番、豆＝通行证',
    why: '算番门槛是捉鸡区别于普通麻将的胜负手：番数不够，胡了也不成立，牌效堆得再高也是白跑一趟。',
    ability: [
      '报出一手牌的番数构成，并判断无豆点胡够不够门槛',
      '知道有豆即通行证：有豆时不再被番数门槛卡住',
      '会为凑门槛改打法：该多算一番时舍得慢一巡',
    ],
    requires: {
      drills: [{ kind: 'fan', pct: 85, minQuestions: 20, label: RANK_DRILL_NAMES.fan }],
      games: { minGames: 10, winRatePctAtLeast: 20 },
    },
    drillHint: ['fan'],
    percentile: '约前 25%：对齐雀魂公开分布「雀豪及以上 24.99%」',
  },
  {
    id: 'diamond',
    name: '钻石 · 防得住人',
    need: '按阶段防守：认现物、绕缺色雷区、该收手就收手',
    why: '防守水平看的是威胁定价，不是一个「放铳率」数字：实测放铳率分辨不出实力（旧防守口径 1.14%／手 vs 关掉防守 1.15%／手，后者反而多赢），所以防守放在专项题里考；对局侧只要求净分不明显为负。',
    ability: [
      '开局／中盘／末盘分别知道该盯谁、该怕什么',
      '认得现物（明显更安全但非绝对安全），也看得出缺色雷区要绕开',
      '对手报听或快成形时，才舍得退向听换安全牌',
    ],
    requires: {
      drills: [
        { kind: 'defense', pct: 80, minQuestions: 20, label: RANK_DRILL_NAMES.defense },
        { kind: 'read', pct: 75, minQuestions: 20, label: RANK_DRILL_NAMES.read },
      ],
      games: { minGames: 20, avgNetAtLeast: -1 },
    },
    drillHint: ['defense', 'read'],
    percentile: '约前 9%：对齐天凤公开分布「四段及以上 8.81%」',
  },
  {
    id: 'apex',
    name: '巅峰 · 雀圣',
    need: '长期正期望：进攻、算番、读牌三件事同时在线',
    why: '单局运气不算数：50 局以上的长期正 EV 才说明这套判断已经变成默认动作，而不是某一把手气好。',
    ability: [
      '和牌率与场均净分同时站得住（放铳率只作参考）',
      '八类题型全部到掌握线，实战里不用刻意想就会做',
      '不在没有明确威胁时收手：实测无条件保守是净亏，靠速度和门槛拿分',
    ],
    requires: {
      games: {
        minGames: 50,
        avgNetAtLeast: 3,
        winRatePctAtLeast: 30,
        allMastered: true,
      },
    },
    drillHint: ['read', 'defense', 'fan'],
    percentile: '约前 0.2～1.3%：对齐雀魂「魂天 0.23%」与天凤「七段及以上 1.31%」',
  },
]

/** 单项判据的计算结果（页面画进度条用） */
export interface RankCriterion {
  label: string
  /** 当前值；还没有数据时为 null */
  current: number | null
  target: number
  done: boolean
  /** atLeast = 越高越好（≥ 目标），atMost = 越低越好（≤ 目标） */
  direction: 'atLeast' | 'atMost'
  unit: string
  decimals: number
  /** 样本不足：页面应显示「样本不足」而不是判不通过 */
  insufficient: boolean
  /** 进度条填充百分比 0..100 */
  fill: number
  /** true = 这条进度是「样本积累」而非判据本身达标 */
  fillSample: boolean
  /** 一句话差距说明 */
  gap: string
  /** 「去练」跳转的题型；对局类判据为 null */
  kind: DrillKindKey | null
}

export interface LadderPoint {
  score: number
  at: number
}

/** 每段几颗星（对齐互联网天梯的「大段 × 小星」结构，如欢乐麻将 7 大段 × 5 星） */
export const RANK_STARS = 5
/** 保级宽限期：判据回落后要连续这么多天都站不住才降一级 */
const DEMOTE_GRACE_MS = 3 * 24 * 60 * 60 * 1000

interface SeasonArchive {
  season: string
  /** 该赛季结束时达到的段位 id */
  bestId: string
  /** 该赛季最后一条天梯分 */
  score: number | null
}

interface RankStorage {
  /** 当前段位：可升也可在宽限期后降一级 */
  bestId: string
  /** 历史最高段位：只升不降，页面用它显示「巅峰纪录」 */
  peakId: string
  achievedAt: Record<string, number>
  ladder: LadderPoint[]
  /** 当前赛季标识，如 "2027Q1" */
  season: string
  seasons: SeasonArchive[]
  /** 首次发现判据站不住的时间；重新站住即清空 */
  belowSince: number | null
}

/** 赛季按自然季度切分（天凤 / 雀魂的场、欢乐麻将的赛季都是这个量级） */
export function seasonKey(at = Date.now()): string {
  const d = new Date(at)
  return `${d.getFullYear()}Q${Math.floor(d.getMonth() / 3) + 1}`
}

function emptyStorage(): RankStorage {
  return {
    bestId: RANKS[0].id,
    peakId: RANKS[0].id,
    achievedAt: {},
    ladder: [],
    season: seasonKey(),
    seasons: [],
    belowSince: null,
  }
}

const ids = () => new Set(RANKS.map((r) => r.id))

function readRankRecord(raw: string | null): { bestId?: string; achievedAt?: unknown; ladder?: unknown } {
  if (!raw) return {}
  try {
    return JSON.parse(raw) as { bestId?: string; achievedAt?: unknown; ladder?: unknown }
  } catch {
    return {}
  }
}

function sanitizeAchieved(raw: unknown): Record<string, number> {
  const out: Record<string, number> = {}
  if (!raw || typeof raw !== 'object') return out
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (ids().has(k) && typeof v === 'number') out[k] = v
  }
  return out
}

function sanitizeLadder(raw: unknown): LadderPoint[] {
  if (!Array.isArray(raw)) return []
  return raw
    .filter((p) => p && typeof p.score === 'number' && typeof p.at === 'number')
    .slice(-LADDER_KEEP)
}

function loadStorage(): RankStorage {
  const fallback = emptyStorage()
  try {
    const known = ids()
    const v2 = readRankRecord(localStorage.getItem(STORAGE_KEY)) as Partial<RankStorage>
    if (!v2.bestId || !known.has(v2.bestId)) {
      // v1 只有「只升不降」的历史最高段位：迁移成 peak，当前段位从它起步
      const v1 = readRankRecord(localStorage.getItem(LEGACY_KEY))
      const legacy = v1.bestId && known.has(v1.bestId) ? v1.bestId : fallback.bestId
      return { ...fallback, bestId: legacy, peakId: legacy, achievedAt: sanitizeAchieved(v1.achievedAt), ladder: sanitizeLadder(v1.ladder) }
    }
    return {
      bestId: v2.bestId,
      peakId: v2.peakId && known.has(v2.peakId) ? v2.peakId : v2.bestId,
      achievedAt: sanitizeAchieved(v2.achievedAt),
      ladder: sanitizeLadder(v2.ladder),
      season: typeof v2.season === 'string' && v2.season ? v2.season : seasonKey(),
      seasons: Array.isArray(v2.seasons)
        ? (v2.seasons as SeasonArchive[]).filter((s) => s && typeof s.season === 'string' && known.has(s.bestId)).slice(-12)
        : [],
      belowSince: typeof v2.belowSince === 'number' ? v2.belowSince : null,
    }
  } catch {
    return fallback
  }
}

function saveStorage(state: RankStorage) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state))
  } catch {
    // 隐私模式等场景不可写：段位仅在本次会话内有效
  }
}

/** 所有 useRank 调用方共用同一份段位与对局缓存，避免每次挂载都发 IPC */
const rankState = ref<RankStorage>(loadStorage())
const gameStats = shallowRef<ReplayStatsView | null>(null)
const statsLoading = ref(false)
const statsError = ref<string | null>(null)
/** 已缓存牌谱的签名：牌谱集合没变就不再重算 */
let statsSignature: string | null = null
let pending: Promise<void> | null = null

function indexOfId(id: string): number {
  const i = RANKS.findIndex((r) => r.id === id)
  return i < 0 ? 0 : i
}

/** 段位名截成顶栏 chip 用的短名（≤6 字） */
export function rankShortName(name: string): string {
  const head = name.split('·')[0].trim()
  return (head || name).slice(0, 6)
}

/** 引擎出题强度档数（与 `mahjong-core::drill::Strength` 的 1..=7 对齐） */
export const DRILL_LEVELS = 7

/**
 * 段位 → 出题强度：七级段位一一对应 1..7 档。
 * 引擎按档位筛选题目形状（1～2 只出整齐形、5～6 优先进阶形、7 只出最硬的一种），
 * 所以「段位升了题目变难」是可验证的，而不是文案。
 * 注意：同 seed 同强度才是同一题，错题本必须把强度一起存下来才能复现原题。
 */
export function drillLevelOfRank(rankIndex: number): number {
  if (rankIndex < 0) return 1
  return Math.min(DRILL_LEVELS, Math.max(1, rankIndex + 1))
}

/** 已达成段位（只升不降）对应的出题强度；不依赖判据计算，任何页面都能直接读 */
const bestRankIndex = computed(() => indexOfId(rankState.value.bestId))
export const drillLevel = computed(() => drillLevelOfRank(bestRankIndex.value))

function signedFixed(v: number, decimals: number): string {
  return `${v > 0 ? '+' : ''}${v.toFixed(decimals)}`
}

function clampPct(v: number): number {
  return Math.max(0, Math.min(100, Math.round(v)))
}

/** 越高越好的判据进度 */
function atLeastFill(cur: number, target: number): number {
  if (cur >= target) return 100
  if (target <= 0) return 0
  return clampPct((cur / target) * 100)
}

/** 样本积累进度：题量／局数还不够时用这条 */
function sampleFill(cur: number, need: number): number {
  return need <= 0 ? 100 : clampPct((cur / need) * 100)
}

/** 净分类判据没有 0 起点意义，按「离目标还差 4 分」折算成百分比 */
function netFill(cur: number | null, target: number): number {
  if (cur === null) return 0
  if (cur >= target) return 100
  return clampPct(((cur - (Math.min(target, 0) - 4)) / (target - (Math.min(target, 0) - 4))) * 100)
}

export interface RankSource {
  /** useDrillProgress 的 stats；用 getter 传入，换实例后不必重建 store */
  stats: MaybeRefOrGetter<Record<DrillKindKey, ModeStats>>
  /** 掌握判定；缺省时按「近 10 题 ≥90%」自行从 stats 计算 */
  isMastered?: (kind: DrillKindKey) => boolean
}

/**
 * 段位天梯：训练判据来自本地做题记录（近 20 题窗口），对局判据来自已保存牌谱（上限 60 局）。
 * 判据是累计制——要拿到某一级，必须它下面所有级别的判据同时保持达标。
 * 升段一次只上一级；判据回落先进 3 天保级观察，连续站不住才降一级；历史最高（peakId）永久保留。
 */
export function useRank(source: RankSource) {
  const EMPTY: ModeStats = { total: 0, correct: 0, streak: 0, bestStreak: 0, recent: [] }

  function statsOf(kind: DrillKindKey): ModeStats {
    const all = toValue(source.stats) as Partial<Record<DrillKindKey, ModeStats>> | null | undefined
    return all?.[kind] ?? EMPTY
  }

  /** 近 20 题正确率（窗口为空返回 null） */
  function windowAcc(kind: DrillKindKey): number | null {
    const win = statsOf(kind).recent.slice(-RANK_WINDOW)
    if (!win.length) return null
    return Math.round((win.filter(Boolean).length / win.length) * 100)
  }

  /** 近 20 题窗口里已有的题量 */
  function windowSize(kind: DrillKindKey): number {
    return Math.min(statsOf(kind).recent.length, RANK_WINDOW)
  }

  function mastered(kind: DrillKindKey): boolean {
    if (source.isMastered) return source.isMastered(kind)
    const rec = statsOf(kind).recent
    if (rec.length < MASTERY_WINDOW) return false
    const win = rec.slice(-MASTERY_WINDOW)
    return (win.filter(Boolean).length / MASTERY_WINDOW) * 100 >= MASTERY_PCT
  }

  const started = computed(() =>
    RANK_DRILL_KINDS.some((k) => statsOf(k).total >= NOVICE_MIN_TOTAL),
  )

  /** 某一级自己的判据与当前进度（不含更低级别，累计性由 prefixIndex 保证） */
  function criteriaFor(index: number): RankCriterion[] {
    const def = RANKS[index]
    if (!def) return []
    const out: RankCriterion[] = []

    if (index === 0) {
      const top = Math.max(...RANK_DRILL_KINDS.map((k) => statsOf(k).total))
      const done = top >= NOVICE_MIN_TOTAL
      out.push({
        label: `任一题型累计做题数（≥${NOVICE_MIN_TOTAL} 题定级）`,
        current: top,
        target: NOVICE_MIN_TOTAL,
        done,
        direction: 'atLeast',
        unit: '题',
        decimals: 0,
        insufficient: false,
        gap: done ? '已定级' : `再做 ${NOVICE_MIN_TOTAL - top} 题即可定级`,
        fill: sampleFill(top, NOVICE_MIN_TOTAL),
        fillSample: false,
        kind: 'shanten',
      })
      return out
    }

    for (const d of def.requires.drills ?? []) {
      const size = windowSize(d.kind)
      const acc = windowAcc(d.kind)
      const enough = size >= d.minQuestions
      const done = enough && acc !== null && acc >= d.pct
      out.push({
        label: `${d.label} · 近 ${d.minQuestions} 题正确率`,
        current: acc,
        target: d.pct,
        done,
        direction: 'atLeast',
        unit: '%',
        decimals: 0,
        insufficient: !enough,
        gap: !enough
          ? `样本不足：窗口只有 ${size}/${d.minQuestions} 题`
          : done
            ? `近 ${size} 题 ${acc}%，已过线`
            : `近 ${size} 题 ${acc}%，还差 ${d.pct - (acc ?? 0)} 个百分点`,
        fill: enough ? atLeastFill(acc ?? 0, d.pct) : sampleFill(size, d.minQuestions),
        fillSample: !enough,
        kind: d.kind,
      })
    }

    const g = def.requires.games
    if (g) {
      const st = gameStats.value
      const games = st?.games ?? 0
      const min = g.minGames ?? 0
      const enoughGames = games >= min
      const shortOf = `样本不足：牌谱 ${games} 局，先攒够 ${min} 局再判`

      if (g.minGames !== undefined) {
        out.push({
          label: '已保存牌谱局数',
          current: games,
          target: g.minGames,
          done: enoughGames,
          direction: 'atLeast',
          unit: '局',
          decimals: 0,
          insufficient: false,
          gap: enoughGames ? '样本足够' : `还差 ${g.minGames - games} 局牌谱`,
          fill: sampleFill(games, g.minGames),
          fillSample: false,
          kind: null,
        })
      }
      if (g.winRatePctAtLeast !== undefined) {
        const v = st ? st.winRatePct : null
        const done = enoughGames && v !== null && v >= g.winRatePctAtLeast
        out.push({
          label: '和牌率（本人和牌／全部对局）',
          current: v,
          target: g.winRatePctAtLeast,
          done,
          direction: 'atLeast',
          unit: '%',
          decimals: 1,
          insufficient: !enoughGames,
          gap: !enoughGames
            ? shortOf
            : done
              ? `实测 ${v?.toFixed(1)}%，已过线`
              : `实测 ${v?.toFixed(1)}%，还差 ${(g.winRatePctAtLeast - (v ?? 0)).toFixed(1)} 个百分点`,
          fill: enoughGames ? atLeastFill(v ?? 0, g.winRatePctAtLeast) : sampleFill(games, min),
          fillSample: !enoughGames,
          kind: null,
        })
      }
      if (g.avgNetAtLeast !== undefined) {
        const v = st ? st.avgNet : null
        const done = enoughGames && v !== null && v >= g.avgNetAtLeast
        out.push({
          label: '场均净分',
          current: v,
          target: g.avgNetAtLeast,
          done,
          direction: 'atLeast',
          unit: '分',
          decimals: 2,
          insufficient: !enoughGames,
          gap: !enoughGames
            ? shortOf
            : done
              ? `${signedFixed(v ?? 0, 2)} 分／局，已过线`
              : `实测 ${signedFixed(v ?? 0, 2)} 分／局，还差 ${(g.avgNetAtLeast - (v ?? 0)).toFixed(2)} 分／局`,
          fill: enoughGames ? netFill(v, g.avgNetAtLeast) : sampleFill(games, min),
          fillSample: !enoughGames,
          kind: null,
        })
      }
      if (g.allMastered) {
        const lack = RANK_DRILL_KINDS.filter((k) => !mastered(k))
        const done = lack.length === 0
        out.push({
          label: `${RANK_DRILL_KINDS.length} 类题型全部掌握（近 ${MASTERY_WINDOW} 题 ≥${MASTERY_PCT}%）`,
          current: RANK_DRILL_KINDS.length - lack.length,
          target: RANK_DRILL_KINDS.length,
          done,
          direction: 'atLeast',
          unit: '类',
          decimals: 0,
          insufficient: false,
          gap: done
            ? '八类全部掌握'
            : `未掌握 ${lack.length} 类：${lack.map((k) => RANK_DRILL_NAMES[k]).join(' / ')}`,
          fill: atLeastFill(RANK_DRILL_KINDS.length - lack.length, RANK_DRILL_KINDS.length),
          fillSample: false,
          kind: lack[0] ?? null,
        })
      }
    }

    return out
  }

  function ratioOf(items: RankCriterion[]): number {
    if (!items.length) return 1
    return items.filter((c) => c.done).length / items.length
  }

  /** 按当前判据能站住的最高级（累计制：任一级不达标即停）；未起步为 -1 */
  const prefixIndex = computed(() => {
    if (!started.value) return -1
    let best = 0
    for (let i = 1; i < RANKS.length; i += 1) {
      if (criteriaFor(i).every((c) => c.done)) best = i
      else break
    }
    return best
  })

  /** 当前段位（可升，判据长期站不住会在宽限期后降一级） */
  const rankIndex = computed(() => indexOfId(rankState.value.bestId))
  const rank = computed(() => RANKS[rankIndex.value])
  const isTop = computed(() => rankIndex.value >= RANKS.length - 1)
  /** 历史最高段位：只升不降，对应互联网天梯的「巅峰纪录 / 最强段位」 */
  const peakIndex = computed(() => Math.max(indexOfId(rankState.value.peakId), rankIndex.value))
  const peakRank = computed(() => RANKS[peakIndex.value])
  const targetIndex = computed(() => Math.min(rankIndex.value + 1, RANKS.length - 1))
  const nextRank = computed(() => RANKS[targetIndex.value])
  const requirements = computed(() => criteriaFor(targetIndex.value))
  const metRatio = computed(() => ratioOf(requirements.value))
  /** 判据回落后仍保留段位，但要诚实告诉用户现在站不住 */
  const holding = computed(() => prefixIndex.value >= rankIndex.value)
  /** 保级倒计时（天）：站不住超过宽限期才会降一级 */
  const demoteInDays = computed(() => {
    const since = rankState.value.belowSince
    if (holding.value || since === null || rankIndex.value <= 0) return null
    const left = DEMOTE_GRACE_MS - (Date.now() - since)
    return Math.max(0, Math.ceil(left / (24 * 60 * 60 * 1000)))
  })
  const ladderScore = computed(() => {
    const st = gameStats.value
    if (!st || st.games <= 0) return null
    return Math.round(LADDER_BASE + st.avgNet * LADDER_PER_NET)
  })
  const ladderHistory = computed<LadderPoint[]>(() => rankState.value.ladder)
  const achievedAt = computed<Record<string, number>>(() => rankState.value.achievedAt)
  const season = computed(() => rankState.value.season)
  const seasonHistory = computed<SeasonArchive[]>(() => rankState.value.seasons)

  /**
   * 本级 → 上一级的进度（0..1）：取上一级所有判据填充度的均值。
   * 样本不足时填充度画的是「攒样本」进度，所以只要继续练、继续打，这个数就会动——
   * 这正是星级存在的意义：判据是布尔的，进度不是。
   */
  function progressOf(index: number): number {
    const items = index >= RANKS.length - 1 ? criteriaFor(index) : criteriaFor(index + 1)
    if (!items.length) return 1
    return items.reduce((a, c) => a + c.fill, 0) / items.length / 100
  }

  /** 星级：低于当前段满星，高于当前段 0 星，当前段按进度取整 */
  function starsOf(index: number): number {
    if (index < rankIndex.value) return RANK_STARS
    if (index > rankIndex.value) return 0
    if (index >= RANKS.length - 1 && holding.value) return RANK_STARS
    return Math.min(RANK_STARS, Math.floor(progressOf(index) * RANK_STARS))
  }

  function isAchieved(index: number): boolean {
    return rankState.value.achievedAt[RANKS[index].id] !== undefined
  }

  /** 换季：归档上一赛季的结束段位与天梯分，走势重新记录（段位代表能力，不随自然季度清零） */
  function rollSeason(state: RankStorage, now: number) {
    const key = seasonKey(now)
    if (state.season === key) return
    const last = state.ladder[state.ladder.length - 1]
    state.seasons.push({ season: state.season, bestId: state.bestId, score: last ? last.score : null })
    if (state.seasons.length > 12) state.seasons.splice(0, state.seasons.length - 12)
    state.season = key
    state.ladder = []
    state.belowSince = null
  }

  /** 把当前判据结果写回本机：升一段一档，判据回落先进保级观察，并追加一条天梯分走势 */
  function syncRank() {
    const now = Date.now()
    const state = rankState.value
    rollSeason(state, now)
    const attained = prefixIndex.value
    const current = indexOfId(state.bestId)
    if (attained > current) {
      // 一次只上一级：刚攒够样本就连跳，段位就读不出差别了
      const next = current + 1
      state.bestId = RANKS[next].id
      if (state.achievedAt[RANKS[next].id] === undefined) state.achievedAt[RANKS[next].id] = now
      state.belowSince = null
    } else if (attained >= 0 && attained < current) {
      // 判据回落：进入保级观察，连续超过宽限期还站不住才降一级（累计制会自动带走更低段）
      state.belowSince = state.belowSince ?? now
      if (now - state.belowSince >= DEMOTE_GRACE_MS) {
        state.bestId = RANKS[Math.max(0, current - 1)].id
        state.belowSince = null
      }
    } else {
      state.belowSince = null
      for (let i = 0; i <= attained; i += 1) {
        if (state.achievedAt[RANKS[i].id] === undefined) state.achievedAt[RANKS[i].id] = now
      }
    }
    const settled = indexOfId(state.bestId)
    if (indexOfId(state.peakId) < settled) state.peakId = RANKS[settled].id
    const score = ladderScore.value
    if (score !== null) {
      const last = state.ladder[state.ladder.length - 1]
      if (last && last.score === score) last.at = now
      else state.ladder.push({ score, at: now })
      if (state.ladder.length > LADDER_KEEP) {
        state.ladder.splice(0, state.ladder.length - LADDER_KEEP)
      }
    }
    saveStorage(state)
  }

  /**
   * 刷新：牌谱集合没变化时复用缓存（切页面不会再发 IPC）。
   * `force = true` 供页面上的「刷新」按钮强制重算。
   */
  async function refresh(force = false): Promise<void> {
    const list = loadReplays()
    const signature = `${list.length}:${list[0]?.savedAt ?? 0}:${list[list.length - 1]?.savedAt ?? 0}`
    if (signature === statsSignature && !force) {
      syncRank()
      return
    }
    if (!force && pending) {
      await pending
      return
    }
    statsLoading.value = true
    statsError.value = null
    pending = (async () => {
      try {
        gameStats.value = list.length ? await replayStats(list.map((x) => x.record)) : null
      } catch (e) {
        statsError.value = e instanceof Error ? e.message : String(e)
        gameStats.value = null
      } finally {
        statsSignature = signature
        statsLoading.value = false
        pending = null
      }
    })()
    await pending
    syncRank()
  }

  return {
    ranks: RANKS,
    started,
    rankIndex,
    rank,
    nextRank,
    targetIndex,
    isTop,
    peakIndex,
    peakRank,
    holding,
    demoteInDays,
    prefixIndex,
    requirements,
    metRatio,
    criteriaFor,
    ratioOf,
    progressOf,
    starsOf,
    isAchieved,
    achievedAt,
    season,
    seasonHistory,
    ladderScore,
    ladderHistory,
    gameStats,
    statsLoading,
    statsError,
    windowAcc,
    windowSize,
    mastered,
    refresh,
    syncRank,
  }
}
