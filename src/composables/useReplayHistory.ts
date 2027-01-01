import { ref } from 'vue'
import type { ReplayRecordView } from '../api'

/** 本地保存的一局牌谱摘要 + 可复现记录 */
export interface SavedReplay {
  id: string
  savedAt: number
  record: ReplayRecordView
  outcomeText: string
  winner: number | null
  selfDraw: boolean
  /** 本家净分 */
  net: number
  fanTotal: number | null
}

const STORAGE_KEY = 'mahjong.replays.v1'
/** 本机最多保留的牌谱局数（段位对局判据的样本上限，需 ≥ 巅峰段位的 50 局门槛） */
export const MAX_REPLAYS = 60

/** 读取本地牌谱列表（按保存时间倒序），损坏数据静默丢弃。 */
export function loadReplays(): SavedReplay[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return []
    const data = JSON.parse(raw)
    if (!Array.isArray(data)) return []
    return (data as SavedReplay[]).filter(
      (x) =>
        x &&
        typeof x.id === 'string' &&
        typeof x.savedAt === 'number' &&
        x.record &&
        typeof x.record.seed === 'number' &&
        Array.isArray(x.record.actions),
    )
  } catch {
    return []
  }
}

function persist(list: SavedReplay[]) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(list))
  } catch {
    // 隐私模式等不可写场景：静默降级为仅会话内统计
  }
}

/** 新增一局牌谱（同 id 去重，最多保留最近 MAX_REPLAYS 局）。 */
export function saveReplay(entry: SavedReplay) {
  const list = loadReplays().filter((x) => x.id !== entry.id)
  list.unshift(entry)
  persist(list.slice(0, MAX_REPLAYS))
}

export function removeReplay(id: string) {
  persist(loadReplays().filter((x) => x.id !== id))
}

export function clearReplays() {
  persist([])
}

/** 复盘页状态：牌谱列表与增删查。 */
export function useReplayHistory() {
  const items = ref<SavedReplay[]>(loadReplays())

  function refresh() {
    items.value = loadReplays()
  }

  function add(entry: SavedReplay) {
    saveReplay(entry)
    refresh()
  }

  function remove(id: string) {
    removeReplay(id)
    refresh()
  }

  function clear() {
    clearReplays()
    refresh()
  }

  return { items, refresh, add, remove, clear }
}
