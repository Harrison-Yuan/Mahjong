import { onBeforeUnmount, onMounted } from 'vue'
import type {
  ActionOption,
  ActionPayload,
  CoachAdviceView,
  TileView,
} from '../api'

// 可直接回车执行的动作优先级：先处理能立刻得分的 claim 动作
const CLAIM_PRIORITY = ['win', 'gang_ming', 'gang_an', 'gang_bu', 'peng', 'declare_ting', 'pass']

export interface PlayKeyboardDeps {
  isPlayView: () => boolean
  hasSettlement: () => boolean
  humanTurn: () => boolean
  loading: () => boolean
  selectedTile: () => number | null
  clickableTiles: () => Set<number>
  selectedOptions: () => ActionOption[]
  discardOptions: () => ActionOption[]
  discardByTile: () => Map<number, ActionOption>
  tingByTile: () => Map<number, ActionOption>
  specialActions: () => ActionOption[]
  coach: () => CoachAdviceView | null
  hand: () => TileView[]
  setSelectedTile: (index: number) => void
  playTile: (index: number) => void
  runAction: (action: ActionPayload) => void
  onNewGame: () => void
  toggleCoach: () => void
}

/** 桌面端键盘流：选牌 / 出牌 / 采纳教练 / 开关教练 / 重开 */
export function usePlayKeyboard(deps: PlayKeyboardDeps) {
  function selectableOrder(): number[] {
    const seen = new Set<number>()
    const out: number[] = []
    for (const t of deps.hand()) {
      if (deps.clickableTiles().has(t.index) && !seen.has(t.index)) {
        seen.add(t.index)
        out.push(t.index)
      }
    }
    return out
  }

  function moveSelection(delta: number) {
    const list = selectableOrder()
    if (!list.length) return
    const pos = list.indexOf(deps.selectedTile() ?? -1)
    const next =
      pos === -1 ? (delta > 0 ? 0 : list.length - 1) : (pos + delta + list.length) % list.length
    deps.setSelectedTile(list[next])
  }

  function topSpecial(): ActionOption | null {
    const special = deps.specialActions()
    for (const k of CLAIM_PRIORITY) {
      const found = special.find((a) => a.type === k)
      if (found) return found
    }
    return special[0] ?? null
  }

  function confirmSelected() {
    if (deps.loading() || !deps.humanTurn()) return
    const selected = deps.selectedTile()
    if (selected !== null && deps.clickableTiles().has(selected)) {
      deps.playTile(selected)
      return
    }
    const sel = deps.selectedOptions()
    if (sel.length) {
      deps.runAction(sel[0].action)
      return
    }
    const discards = deps.discardOptions()
    if (discards.length === 1) {
      deps.runAction(discards[0].action)
      return
    }
    const sp = topSpecial()
    if (sp) deps.runAction(sp.action)
  }

  // H：直接把这一手交给教练，用于快速跑通牌局节奏
  function adoptCoach() {
    if (deps.loading() || !deps.humanTurn()) return
    const advice = deps.coach()
    if (!advice) {
      confirmSelected()
      return
    }
    if (advice.action === 'discard') {
      for (const t of advice.recommendedTiles) {
        const opt = deps.discardByTile().get(t.index) ?? deps.tingByTile().get(t.index)
        if (opt) {
          deps.runAction(opt.action)
          return
        }
      }
    }
    const match = deps.specialActions().find((a) =>
      advice.action === 'gang' ? a.type.startsWith('gang') : a.type === advice.action,
    )
    if (match) {
      deps.runAction(match.action)
      return
    }
    const discards = deps.discardOptions()
    if (discards.length === 1) deps.runAction(discards[0].action)
  }

  function onKeydown(e: KeyboardEvent) {
    if (!deps.isPlayView()) return
    if (e.metaKey || e.ctrlKey || e.altKey) return
    const t = e.target as HTMLElement | null
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return

    if (e.key === 'r' || e.key === 'R') {
      e.preventDefault()
      deps.onNewGame()
      return
    }
    if (e.key === 'c' || e.key === 'C') {
      deps.toggleCoach()
      return
    }
    if (deps.hasSettlement()) {
      if (e.key === 'Enter') {
        e.preventDefault()
        deps.onNewGame()
      }
      return
    }
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      if (deps.humanTurn()) {
        e.preventDefault()
        moveSelection(e.key === 'ArrowLeft' ? -1 : 1)
      }
      return
    }
    if (e.key === 'h' || e.key === 'H') {
      e.preventDefault()
      adoptCoach()
      return
    }
    if (e.key === 'Enter') {
      e.preventDefault()
      confirmSelected()
    }
  }

  onMounted(() => window.addEventListener('keydown', onKeydown))
  onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))
}
