<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import AnalyzeView from './AnalyzeView.vue'
import Play3DStage from '../components/play/Play3DStage.vue'
import PlayCoachSide from '../components/play/PlayCoachSide.vue'
import PlayControls from '../components/play/PlayControls.vue'
import PlayFallbackBoard from '../components/play/PlayFallbackBoard.vue'
import PlayHeader from '../components/play/PlayHeader.vue'
import PlayRiverLine from '../components/play/PlayRiverLine.vue'
import PlaySettleModal from '../components/play/PlaySettleModal.vue'
import PlaySettlement from '../components/play/PlaySettlement.vue'
import {
  getPlayCoach,
  getPlayRead,
  getPlayReplay,
  getPlayState,
  playAction,
  startPlay,
  stepPlay,
  type ActionOption,
  type ActionPayload,
  type CoachAdviceView,
  type PlayPlayerView,
  type PlayStateView,
  type TableReadView,
} from '../api'
import { loadReplays, saveReplay } from '../composables/useReplayHistory'
import { usePlayKeyboard } from '../composables/usePlayKeyboard'
import { ensureRulesets, selectedRulesetId } from '../composables/useRuleset'
import { groupSettleLines } from '../settlement'
import { actionLabel, handWithDrawnLast } from '../components/play/playHelpers'
import '../styles/play/base.css'
import '../styles/play/coach.css'
import '../styles/play/read.css'
import '../styles/play/board.css'
import '../styles/play/controls.css'
import '../styles/play/mobile.css'
import '../styles/play/responsive.css'

const state = ref<PlayStateView | null>(null)
const loading = ref(false)
const error = ref<string | null>(null)
const selectedTile = ref<number | null>(null)
const coach = ref<CoachAdviceView | null>(null)
const tableRead = ref<TableReadView | null>(null)
const coachEnabled = ref(true)
const lastEval = ref<{ ok: boolean; text: string } | null>(null)
const coachSheet = ref(false)
const coachTab = ref<'coach' | 'read' | 'memory'>('coach')
const tingMode = ref(false)
/** 对局页子页签：实战对局 / 单局分析（原随机牌局分析） */
const subView = ref<'play' | 'analyze'>('play')
/** WebGL 3D 牌桌；不可用时回退到 2D 牌桌 */
const use3D = ref(true)

const memoryItems = computed(() => tableRead.value?.memory ?? coach.value?.memory ?? [])
const memorySummary = computed(
  () => tableRead.value?.memorySummary ?? coach.value?.memorySummary ?? '',
)

const bySeat = computed<Record<number, PlayPlayerView>>(() => {
  const map: Record<number, PlayPlayerView> = {}
  for (const p of state.value?.players ?? []) map[p.seat] = p
  return map
})
const self = computed(() => bySeat.value[0])
const right = computed(() => bySeat.value[1])
const top = computed(() => bySeat.value[2])
const left = computed(() => bySeat.value[3])

const discardOptions = computed<ActionOption[]>(() =>
  (state.value?.humanActions ?? []).filter((a) => a.type === 'discard'),
)
const tingOptions = computed<ActionOption[]>(() =>
  (state.value?.humanActions ?? []).filter((a) => a.type === 'declare_ting'),
)
const specialActions = computed<ActionOption[]>(() =>
  (state.value?.humanActions ?? []).filter((a) => a.type !== 'discard' && a.type !== 'declare_ting'),
)

const discardByTile = computed(() => {
  const map = new Map<number, ActionOption>()
  for (const a of discardOptions.value) {
    if (a.tile) map.set(a.tile.index, a)
  }
  return map
})
const tingByTile = computed(() => {
  const map = new Map<number, ActionOption>()
  for (const a of tingOptions.value) {
    if (a.tile) map.set(a.tile.index, a)
  }
  return map
})

const selectedOptions = computed<ActionOption[]>(() => {
  if (selectedTile.value === null) return []
  const out: ActionOption[] = []
  const d = discardByTile.value.get(selectedTile.value)
  if (d) out.push(d)
  const t = tingByTile.value.get(selectedTile.value)
  if (t) out.push(t)
  return out
})

const selectableTiles = computed(() => {
  const set = new Set<number>()
  for (const k of discardByTile.value.keys()) set.add(k)
  for (const k of tingByTile.value.keys()) set.add(k)
  return set
})

/** 当前点击手牌可执行的动作集合：首巡开启“报听”时只允许报听牌 */
const clickableTiles = computed(() => {
  if (tingMode.value && tingOptions.value.length) return new Set(tingByTile.value.keys())
  return selectableTiles.value
})
const clickableList = computed(() => [...clickableTiles.value])
const recommendedList = computed(() => coach.value?.recommendedTiles.map((t) => t.index) ?? [])

/** 第一次点牌抬起选中，再点同一张牌打出；点其他牌则切换选中 */
function handleTilePick(index: number) {
  if (loading.value || !humanTurn.value) return
  if (!clickableTiles.value.has(index)) return
  if (selectedTile.value === index) {
    playTile(index)
    return
  }
  selectedTile.value = index
}

function clearTileSelection() {
  if (!loading.value) selectedTile.value = null
}

/** 执行出牌 / 报听（由二次点击、键盘确认或动作按钮触发） */
function playTile(index: number) {
  if (loading.value || !humanTurn.value) return
  if (tingMode.value && tingOptions.value.length) {
    const t = tingByTile.value.get(index)
    if (t) {
      selectedTile.value = index
      void runAction(t.action)
    }
    return
  }
  const d = discardByTile.value.get(index)
  if (d) {
    selectedTile.value = index
    void runAction(d.action)
    return
  }
  const t = tingByTile.value.get(index)
  if (t) {
    selectedTile.value = index
    void runAction(t.action)
  }
}

function toggleCoach() {
  coachEnabled.value = !coachEnabled.value
  if (!coachEnabled.value) coachSheet.value = false
}

function openCoach(tab: 'coach' | 'read' | 'memory' = 'coach') {
  coachTab.value = tab
  coachSheet.value = true
}

async function refreshCoach() {
  try {
    coach.value = await getPlayCoach()
  } catch {
    coach.value = null
  }
  try {
    tableRead.value = await getPlayRead()
  } catch {
    tableRead.value = null
  }
}

/** 对局结束自动把可复现牌谱存到本地（同 seed + 动作数的牌谱只存一次） */
async function maybeSaveReplay() {
  const s = state.value
  if (!s?.settlement) return
  try {
    const record = await getPlayReplay()
    if (!record) return
    const id = `${record.seed}-${record.actions.length}`
    if (loadReplays().some((x) => x.id === id)) return
    saveReplay({
      id,
      savedAt: Date.now(),
      record,
      outcomeText: s.settlement.outcomeText,
      winner: s.settlement.winner,
      selfDraw: s.settlement.selfDraw,
      net: s.settlement.net[0] ?? 0,
      fanTotal: s.settlement.fanSheet?.fanTotal ?? null,
    })
  } catch {
    // 牌谱保存失败不影响对局
  }
}

/** 机器人两次出牌之间的停顿：留时间看清浮标落在哪张弃牌上 */
const BOT_DELAY_MS = 2000
/** 行牌流程代号：新开局 / 卸载时自增，用来作废还在等待中的旧流程 */
let botFlow = 0
let botDriving = false
/** 上一次停顿对应的累计弃牌数：只有真的有人打出一张牌才停顿 */
let lastSeenDiscards = -1

function waitBot(ms: number, flow: number): Promise<boolean> {
  return new Promise((resolve) => {
    window.setTimeout(() => resolve(flow === botFlow), ms)
  })
}

/** 逐拍驱动机器人行牌：每有人打出一张牌就停 2s，再让下家自动出牌，方便看清浮标流动 */
async function driveBots() {
  if (botDriving) return
  botDriving = true
  const flow = botFlow
  try {
    for (;;) {
      const cur = state.value
      if (flow !== botFlow) return
      if (!cur || cur.isHumanTurn || cur.phase === 'settled') break
      if (cur.discardsTotal !== lastSeenDiscards) {
        lastSeenDiscards = cur.discardsTotal
        const ok = await waitBot(BOT_DELAY_MS, flow)
        if (!ok || state.value !== cur) return
      }
      let next: PlayStateView
      try {
        next = await stepPlay()
      } catch (e) {
        error.value = e instanceof Error ? e.message : String(e)
        return
      }
      if (flow !== botFlow) return
      state.value = next
    }
    if (flow !== botFlow) return
    if (state.value?.isHumanTurn) await refreshCoach()
    await maybeSaveReplay()
  } finally {
    if (flow === botFlow) botDriving = false
  }
}

function evaluateMove(advice: CoachAdviceView, action: ActionPayload) {
  if (action.type === 'discard' || action.type === 'declare_ting') {
    const tileIdx = action.type === 'discard' ? action.tile : action.discard
    if (advice.action === 'win') {
      lastEval.value = { ok: false, text: '上一手：错过了和牌机会——能胡应当直接胡' }
      return
    }
    const rec = advice.recommendedTiles[0]
    if (advice.recommendedTiles.some((t) => t.index === tileIdx)) {
      lastEval.value = {
        ok: true,
        text: `上一手：打出 ${rec?.label ?? ''} 是最佳选择（${advice.reasons[0] ?? '保持最优结构'}）`,
      }
      return
    }
    const picked = advice.moves.find((m) => m.tile.index === tileIdx)
    const bestMove = advice.moves.find((m) => m.isBest)
    const bestLabel = rec?.label ?? bestMove?.tile.label ?? ''
    if (picked && picked.shantenAfter > advice.shantenAfter) {
      lastEval.value = {
        ok: false,
        text: `上一手：打 ${picked.tile.label} 会退到 ${picked.shantenAfter} 向听；教练推荐打 ${bestLabel}（保持 ${advice.shantenAfter} 向听）`,
      }
    } else if (picked) {
      lastEval.value = {
        ok: false,
        text: `上一手：打 ${picked.tile.label} 向听不慢，但有效牌只有 ${picked.ukeireTotal} 张；推荐打 ${bestLabel}（${bestMove?.ukeireTotal ?? advice.ukeireTotal} 张）`,
      }
    } else {
      lastEval.value = {
        ok: false,
        text: `上一手：教练推荐打 ${bestLabel}（${advice.shantenAfter <= 0 ? '直接听牌' : `${advice.shantenAfter} 向听`}）`,
      }
    }
    return
  }
  const mapped =
    action.type === 'win'
      ? 'win'
      : action.type === 'peng'
        ? 'peng'
        : action.type === 'gang_ming' || action.type === 'gang_an' || action.type === 'gang_bu'
          ? 'gang'
          : 'pass'
  if (mapped === advice.action) {
    lastEval.value = { ok: true, text: `上一手：${actionLabel(advice.action)}符合教练建议` }
  } else {
    lastEval.value = {
      ok: false,
      text: `上一手：教练建议「${actionLabel(advice.action)}」，${advice.reasons[0] ?? ''}`,
    }
  }
}

async function runAction(action: ActionPayload) {
  if (!state.value || loading.value) return
  const adviceBefore = coach.value
  loading.value = true
  error.value = null
  try {
    state.value = await playAction(action)
    if (adviceBefore) evaluateMove(adviceBefore, action)
    selectedTile.value = null
    tingMode.value = false
    coachSheet.value = false
    await refreshCoach()
    await maybeSaveReplay()
    void driveBots()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

async function onNewGame() {
  if (loading.value) return
  botFlow += 1
  botDriving = false
  lastSeenDiscards = -1
  loading.value = true
  error.value = null
  lastEval.value = null
  try {
    await ensureRulesets().catch(() => {})
    state.value = await startPlay(null, selectedRulesetId.value || null)
    selectedTile.value = null
    await refreshCoach()
    void driveBots()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

onMounted(async () => {
  try {
    await ensureRulesets().catch(() => {})
    const existing = await getPlayState()
    if (existing) {
      state.value = existing
      lastSeenDiscards = -1
      await refreshCoach()
      await maybeSaveReplay()
      void driveBots()
    } else {
      await onNewGame()
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
})

onBeforeUnmount(() => {
  botFlow += 1
  botDriving = false
})

const settlement = computed(() => state.value?.settlement ?? null)
const humanTurn = computed(() => !!state.value?.isHumanTurn && !settlement.value)
const settleGroups = computed(() => groupSettleLines(settlement.value?.lines ?? []))
/** 结算明细窗口：一局结束时自动弹出，关掉后可从结算区的「四家明细」再打开 */
const settleModalOpen = ref(false)
watch(settlement, (s, old) => {
  if (s && !old) settleModalOpen.value = true
  if (!s) settleModalOpen.value = false
})
const boardReady = computed(
  () => !!state.value && !!self.value && !!right.value && !!top.value && !!left.value,
)

const coachMiniAction = computed(() => {
  const c = coach.value
  if (!c) return ''
  if (c.action === 'discard') {
    const labels = c.recommendedTiles.map((t) => t.label).join(' / ')
    return `建议打 ${labels || '推荐牌'}`
  }
  return `建议${actionLabel(c.action)}`
})

const coachMiniMetrics = computed(() => {
  const c = coach.value
  if (!c || c.action !== 'discard') return ''
  const sh = c.shantenAfter <= 0 ? '听牌' : `${c.shantenAfter} 向听`
  return `打后 ${sh} · 有效牌 ${c.ukeireTotal} 张 · 和牌概率 ${c.winChancePct}%`
})

const coachMiniReason = computed(() => coach.value?.reasons[0] ?? '')

usePlayKeyboard({
  isPlayView: () => subView.value === 'play',
  hasSettlement: () => !!settlement.value,
  humanTurn: () => humanTurn.value,
  loading: () => loading.value,
  selectedTile: () => selectedTile.value,
  clickableTiles: () => clickableTiles.value,
  selectedOptions: () => selectedOptions.value,
  discardOptions: () => discardOptions.value,
  discardByTile: () => discardByTile.value,
  tingByTile: () => tingByTile.value,
  specialActions: () => specialActions.value,
  coach: () => coach.value,
  hand: () => handWithDrawnLast(self.value?.hand ?? [], state.value?.drawnTile ?? null),
  setSelectedTile: (index) => {
    selectedTile.value = index
  },
  playTile,
  runAction: (action) => {
    void runAction(action)
  },
  onNewGame: () => {
    void onNewGame()
  },
  toggleCoach,
})
</script>

<template>
  <div class="play">
    <PlayHeader
      :state="state"
      :coach-enabled="coachEnabled"
      :loading="loading"
      :sub-view="subView"
      @update:sub-view="subView = $event"
      @toggle-coach="toggleCoach"
      @new-game="onNewGame"
    />

    <template v-if="subView === 'play'">
      <p v-if="error" class="error">出错了：{{ error }}</p>

      <div class="cockpit" :class="{ 'cockpit--solo': !coachEnabled }">
        <PlayCoachSide
          v-if="coachEnabled"
          :coach="coach"
          :table-read="tableRead"
          :coach-tab="coachTab"
          :coach-sheet="coachSheet"
          :memory-items="memoryItems"
          :memory-summary="memorySummary"
          :selected-tile="selectedTile"
          :clickable-tiles="clickableTiles"
          @update:coach-tab="coachTab = $event"
          @close-sheet="coachSheet = false"
          @play-tile="playTile"
        />

        <div class="cockpit-main">
          <Play3DStage
            v-if="boardReady && use3D"
            :state="state!"
            :table-read="tableRead"
            :selected-tile="selectedTile"
            :clickable-list="clickableList"
            :recommended-list="recommendedList"
            :coach-enabled="coachEnabled"
            :loading="loading"
            :self="self!"
            :human-turn="humanTurn"
            :ting-options="tingOptions"
            :ting-mode="tingMode"
            :special-actions="specialActions"
            :discard-options="discardOptions"
            :selected-options="selectedOptions"
            @pick="handleTilePick"
            @deselect="clearTileSelection"
            @fallback="use3D = false"
            @run-action="runAction"
            @update:ting-mode="tingMode = $event"
          >
            <template #overlay>
              <PlaySettleModal
                v-if="settlement && settleModalOpen"
                :settlement="settlement"
                :loading="loading"
                @close="settleModalOpen = false"
                @new-game="onNewGame"
              />
            </template>
          </Play3DStage>

          <PlayFallbackBoard
            v-if="boardReady && !use3D"
            :state="state!"
            :self="self!"
            :right="right!"
            :top="top!"
            :left="left!"
            :selected-tile="selectedTile"
            :clickable-tiles="clickableTiles"
            :coach="coach"
            :coach-enabled="coachEnabled"
            :human-turn="humanTurn"
            :loading="loading"
            :settlement="!!settlement"
            :table-read="tableRead"
            :ting-options="tingOptions"
            :ting-mode="tingMode"
            :special-actions="specialActions"
            :discard-options="discardOptions"
            :selected-options="selectedOptions"
            @pick="handleTilePick"
            @run-action="runAction"
            @update:ting-mode="tingMode = $event"
          >
            <template #overlay>
              <PlaySettleModal
                v-if="settlement && settleModalOpen"
                :settlement="settlement"
                :loading="loading"
                @close="settleModalOpen = false"
                @new-game="onNewGame"
              />
            </template>
          </PlayFallbackBoard>

          <PlayRiverLine v-if="state && !settlement" :discards="state.recentDiscards" />

          <PlayControls
            v-if="state && !settlement"
            :last-eval="lastEval"
            :coach-enabled="coachEnabled"
            :coach="coach"
            :human-turn="humanTurn"
            :coach-mini-action="coachMiniAction"
            :coach-mini-metrics="coachMiniMetrics"
            :coach-mini-reason="coachMiniReason"
            @open-coach="openCoach"
          />

          <PlaySettlement
            v-if="settlement"
            :settlement="settlement"
            :settle-groups="settleGroups"
            :loading="loading"
            @new-game="onNewGame"
            @open-detail="settleModalOpen = true"
          />
        </div>
      </div>
    </template>

    <AnalyzeView v-else />
  </div>
</template>
