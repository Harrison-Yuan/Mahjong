import { computed, reactive, ref } from 'vue'
import type { DrillKindKey } from '../api'

export interface ModeStats {
  total: number
  correct: number
  streak: number
  bestStreak: number
  /** 最近若干题对错（true = 对），用于掌握度评估 */
  recent: boolean[]
}

export interface WrongItem {
  kind: DrillKindKey
  seed: number
  /**
   * 出题时的强度档（1..7）。同 seed 同强度才是同一题，所以错题本沿用登记时的档位——
   * 复习的是当初答错的那道原题，而不是同一个 seed 换难度后的另一副牌。
   * 缺省按 4 处理：那是段位联动之前所有题目共用的默认档。
   */
  level?: number
  /**
   * 出题时的规则预设 id。同 seed 换规则可能生成不同的算番 / 路线题，
   * 所以复习必须沿用登记时的预设；缺省按默认预设处理。
   */
  ruleset?: string
  /** 已连续答对次数：0→1 天后、1→3 天后、2→7 天后复习，3 次答对毕业 */
  stage: number
  /** 下次复习时间（毫秒时间戳） */
  dueAt: number
  wrongCount: number
}

/** 错题复习间隔（天）：答错后 1 天 → 3 天 → 7 天 → 毕业 */
export const REVIEW_DELAY_DAYS = [1, 3, 7]
/** 掌握度口径：近 N 题正确率 ≥ PCT% 即掌握 */
export const MASTERY_WINDOW = 10
export const MASTERY_PCT = 90

const STORAGE_KEY = 'mahjong.drill.progress.v1'
const RECENT_KEEP = 20
const DAY_MS = 24 * 60 * 60 * 1000
const REVIEW_GRADUATE = REVIEW_DELAY_DAYS.length

function emptyStats(kinds: readonly DrillKindKey[]): Record<DrillKindKey, ModeStats> {
  const out = {} as Record<DrillKindKey, ModeStats>
  for (const key of kinds) {
    out[key] = { total: 0, correct: 0, streak: 0, bestStreak: 0, recent: [] }
  }
  return out
}

/**
 * 专项练习进度：统计、掌握度、错题本与间隔重复排期。
 * 与界面解耦，持久化到 localStorage；存储不可用时静默降级为仅会话内有效。
 */
export function useDrillProgress(kinds: readonly DrillKindKey[]) {
  const validKinds = new Set(kinds)

  function load(): { stats: Record<DrillKindKey, ModeStats>; wrongBook: WrongItem[] } {
    const fallback = { stats: emptyStats(kinds), wrongBook: [] as WrongItem[] }
    try {
      const raw = localStorage.getItem(STORAGE_KEY)
      if (!raw) return fallback
      const data = JSON.parse(raw) as {
        stats?: Partial<Record<DrillKindKey, Partial<ModeStats>>>
        wrongBook?: unknown
      }
      const stats = emptyStats(kinds)
      for (const key of kinds) {
        const s = data.stats?.[key]
        if (!s) continue
        stats[key] = {
          total: Number(s.total) || 0,
          correct: Number(s.correct) || 0,
          streak: Number(s.streak) || 0,
          bestStreak: Number(s.bestStreak) || 0,
          recent: Array.isArray(s.recent) ? s.recent.slice(-RECENT_KEEP).map(Boolean) : [],
        }
      }
      const wrongBook = Array.isArray(data.wrongBook)
        ? (data.wrongBook as WrongItem[]).filter(
            (w) =>
              w && typeof w.seed === 'number' && validKinds.has(w.kind) && typeof w.dueAt === 'number',
          )
        : []
      return { stats, wrongBook }
    } catch {
      return fallback
    }
  }

  const initial = load()
  const stats = reactive<Record<DrillKindKey, ModeStats>>(initial.stats)
  const wrongBook = ref<WrongItem[]>(initial.wrongBook)
  const clock = ref(Date.now())

  function save() {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({ stats, wrongBook: wrongBook.value }))
    } catch {
      // 隐私模式等场景不可写：保持会话内统计即可
    }
  }

  function refreshClock() {
    clock.value = Date.now()
  }

  /** 近 N 题正确率（练习不足 N 题返回 null） */
  function recentAcc(kind: DrillKindKey): number | null {
    const rec = stats[kind].recent
    if (rec.length < MASTERY_WINDOW) return null
    const win = rec.slice(-MASTERY_WINDOW)
    return Math.round((win.filter(Boolean).length / MASTERY_WINDOW) * 100)
  }

  function isMastered(kind: DrillKindKey): boolean {
    const acc = recentAcc(kind)
    return acc !== null && acc >= MASTERY_PCT
  }

  function dueReviews(): WrongItem[] {
    const now = clock.value
    return wrongBook.value.filter((w) => w.dueAt <= now).sort((a, b) => a.dueAt - b.dueAt)
  }

  const dueCount = computed(() => dueReviews().length)
  const wrongTotal = computed(() => wrongBook.value.length)

  /**
   * 记录一次作答。
   * - 复习模式：`reviewItem` 为当前错题，答对按 1/3/7 天晋级，3 次毕业；答错重置回 1 天
   * - 普通模式：答错按 `kind + seed + ruleset` 入错题本，1 天后复习
   *   （连同强度档 `level` 与规则预设，保证能复现原题）
   */
  function recordAnswer(
    kind: DrillKindKey,
    correct: boolean,
    seed: number | null,
    reviewItem: WrongItem | null,
    level = 4,
    ruleset?: string | null,
  ) {
    const keyRuleset = ruleset ?? undefined
    const now = Date.now()
    const s = stats[kind]
    s.total += 1
    if (correct) {
      s.correct += 1
      s.streak += 1
      s.bestStreak = Math.max(s.bestStreak, s.streak)
    } else {
      s.streak = 0
    }
    s.recent.push(correct)
    if (s.recent.length > RECENT_KEEP) s.recent.splice(0, s.recent.length - RECENT_KEEP)

    if (reviewItem) {
      const idx = wrongBook.value.findIndex(
        (w) =>
          w.kind === reviewItem.kind &&
          w.seed === reviewItem.seed &&
          (w.ruleset ?? undefined) === (reviewItem.ruleset ?? undefined),
      )
      if (idx >= 0) {
        const w = wrongBook.value[idx]
        if (correct) {
          w.stage += 1
          if (w.stage >= REVIEW_GRADUATE) {
            wrongBook.value.splice(idx, 1)
          } else {
            w.dueAt = now + REVIEW_DELAY_DAYS[w.stage] * DAY_MS
          }
        } else {
          w.stage = 0
          w.dueAt = now + REVIEW_DELAY_DAYS[0] * DAY_MS
          w.wrongCount += 1
        }
      }
    } else if (!correct && seed !== null) {
      const existing = wrongBook.value.find(
        (w) =>
          w.kind === kind &&
          w.seed === seed &&
          (w.ruleset ?? undefined) === keyRuleset,
      )
      if (existing) {
        existing.stage = 0
        existing.dueAt = now + REVIEW_DELAY_DAYS[0] * DAY_MS
        existing.wrongCount += 1
      } else {
        wrongBook.value.push({
          kind,
          seed,
          level,
          ruleset: keyRuleset,
          stage: 0,
          dueAt: now + REVIEW_DELAY_DAYS[0] * DAY_MS,
          wrongCount: 1,
        })
      }
    }

    clock.value = now
    save()
  }

  return {
    stats,
    wrongBook,
    dueReviews,
    dueCount,
    wrongTotal,
    recentAcc,
    isMastered,
    refreshClock,
    recordAnswer,
  }
}
