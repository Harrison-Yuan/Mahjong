<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import AnalyzeView from './AnalyzeView.vue'
import PlayTable3D from './PlayTable3D.vue'
import TileBack from './TileBack.vue'
import TileFace from './TileFace.vue'
import {
  getPlayCoach,
  getPlayRead,
  getPlayReplay,
  getPlayState,
  playAction,
  startPlay,
  type ActionOption,
  type ActionPayload,
  type CoachAdviceView,
  type CoachOpponentReadView,
  type PlayPlayerView,
  type PlayStateView,
  type TableReadView,
} from '../api'
import { loadReplays, saveReplay } from '../composables/useReplayHistory'
import { groupSettleLines } from '../settlement'

const SEAT_NAMES = ['本家', '下家', '对家', '上家']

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

function dangerClass(score: number): string {
  if (score >= 75) return 'danger--high'
  if (score >= 50) return 'danger--mid'
  if (score >= 30) return 'danger--low'
  return 'danger--safe'
}

function tenpaiClass(score: number): string {
  if (score >= 80) return 'danger--high'
  if (score >= 55) return 'danger--mid'
  return 'danger--safe'
}

function suitLabel(read: CoachOpponentReadView): string {
  const names = ['万', '筒', '条']
  let best = 0
  for (let i = 1; i < 3; i++) if (read.suitTension[i] > read.suitTension[best]) best = i
  return read.suitTension[best] >= 60 ? `${names[best]}子需求高` : '花色分散'
}

const MEMORY_KIND_NAMES: Record<string, string> = {
  genbutsu: '现物',
  avoid_suit: '缺色雷区',
  meld_watch: '听牌监听',
  pass: '有豆',
}

function memoryKindName(kind: string): string {
  return MEMORY_KIND_NAMES[kind] ?? '注意'
}

const memoryItems = computed(() => tableRead.value?.memory ?? coach.value?.memory ?? [])
const memorySummary = computed(
  () => tableRead.value?.memorySummary ?? coach.value?.memorySummary ?? '',
)

function tileDanger(index: number): { score: number; label: string; dealInPct: number } | null {
  const scores = tableRead.value?.dangerScores
  if (!scores || scores.length <= index) return null
  return {
    score: scores[index],
    label: tableRead.value?.dangerLabels?.[index] ?? '',
    dealInPct: tableRead.value?.dangerDealInPct?.[index] ?? 0,
  }
}

const PURE_TILE_LABELS = Array.from({ length: 27 }, (_, i) => {
  const suits = ['万', '筒', '条']
  return `${(i % 9) + 1}${suits[Math.floor(i / 9)]}`
})

/** 单个对手约束采样里最可能被和的牌（按条件概率降序取前 3） */
function topWaitTiles(pct: number[]): { index: number; label: string; pct: number }[] {
  const out: { index: number; label: string; pct: number }[] = []
  for (let i = 0; i < PURE_TILE_LABELS.length; i++) {
    const p = pct[i] ?? 0
    if (p > 0) out.push({ index: i, label: PURE_TILE_LABELS[i], pct: p })
  }
  out.sort((a, b) => b.pct - a.pct)
  return out.slice(0, 3)
}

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

function seatName(seat: number): string {
  return SEAT_NAMES[seat] ?? `座位${seat}`
}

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

function actionLabel(action: CoachAdviceView['action']): string {
  switch (action) {
    case 'win':
      return '直接和牌'
    case 'discard':
      return '打出推荐牌'
    case 'gang':
      return '杠'
    case 'peng':
      return '碰'
    default:
      return '过'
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
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

async function onNewGame() {
  if (loading.value) return
  loading.value = true
  error.value = null
  lastEval.value = null
  try {
    state.value = await startPlay()
    selectedTile.value = null
    await refreshCoach()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

onMounted(async () => {
  try {
    const existing = await getPlayState()
    if (existing) {
      state.value = existing
      await refreshCoach()
      await maybeSaveReplay()
    } else {
      await onNewGame()
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
})

const settlement = computed(() => state.value?.settlement ?? null)
const humanTurn = computed(() => !!state.value?.isHumanTurn && !settlement.value)
const settleGroups = computed(() => groupSettleLines(settlement.value?.lines ?? []))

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

/** 上下家手牌立体感：越靠下（离本家越近）的牌略大，形成近大远小 */
function sideBackStyle(n: number, total: number): Record<string, string> {
  const t = total > 1 ? (n - 1) / (total - 1) : 1
  const scale = 0.82 + 0.18 * t
  return { '--side-scale': scale.toFixed(3) }
}

function actionButtonClass(type: string): string {
  if (type === 'win') return 'act-btn act-btn--win'
  if (type === 'pass') return 'act-btn act-btn--ghost'
  return 'act-btn act-btn--primary'
}

/* ---------- 桌面端键盘流 ---------- */

// 可直接回车执行的动作优先级：先处理能立刻得分的 claim 动作
const CLAIM_PRIORITY = ['win', 'gang_ming', 'gang_an', 'gang_bu', 'peng', 'declare_ting', 'pass']

function selectableOrder(): number[] {
  const seen = new Set<number>()
  const out: number[] = []
  for (const t of self.value?.hand ?? []) {
    if (clickableTiles.value.has(t.index) && !seen.has(t.index)) {
      seen.add(t.index)
      out.push(t.index)
    }
  }
  return out
}

function moveSelection(delta: number) {
  const list = selectableOrder()
  if (!list.length) return
  const pos = list.indexOf(selectedTile.value ?? -1)
  const next =
    pos === -1 ? (delta > 0 ? 0 : list.length - 1) : (pos + delta + list.length) % list.length
  selectedTile.value = list[next]
}

function topSpecial(): ActionOption | null {
  for (const k of CLAIM_PRIORITY) {
    const found = specialActions.value.find((a) => a.type === k)
    if (found) return found
  }
  return specialActions.value[0] ?? null
}

function confirmSelected() {
  if (loading.value || !humanTurn.value) return
  if (selectedTile.value !== null && clickableTiles.value.has(selectedTile.value)) {
    playTile(selectedTile.value)
    return
  }
  const sel = selectedOptions.value
  if (sel.length) {
    void runAction(sel[0].action)
    return
  }
  if (discardOptions.value.length === 1) {
    void runAction(discardOptions.value[0].action)
    return
  }
  const sp = topSpecial()
  if (sp) void runAction(sp.action)
}

// H：直接把这一手交给教练，用于快速跑通牌局节奏
function adoptCoach() {
  if (loading.value || !humanTurn.value) return
  const advice = coach.value
  if (!advice) {
    confirmSelected()
    return
  }
  if (advice.action === 'discard') {
    for (const t of advice.recommendedTiles) {
      const opt = discardByTile.value.get(t.index) ?? tingByTile.value.get(t.index)
      if (opt) {
        void runAction(opt.action)
        return
      }
    }
  }
  const match = specialActions.value.find((a) =>
    advice.action === 'gang' ? a.type.startsWith('gang') : a.type === advice.action,
  )
  if (match) {
    void runAction(match.action)
    return
  }
  if (discardOptions.value.length === 1) void runAction(discardOptions.value[0].action)
}

function onKeydown(e: KeyboardEvent) {
  if (subView.value !== 'play') return
  if (e.metaKey || e.ctrlKey || e.altKey) return
  const t = e.target as HTMLElement | null
  if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return

  if (e.key === 'r' || e.key === 'R') {
    e.preventDefault()
    void onNewGame()
    return
  }
  if (e.key === 'c' || e.key === 'C') {
    toggleCoach()
    return
  }
  if (settlement.value) {
    if (e.key === 'Enter') {
      e.preventDefault()
      void onNewGame()
    }
    return
  }
  if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
    if (humanTurn.value) {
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
</script>

<template>
  <div class="play">
    <nav class="play-subnav" aria-label="对局演练功能">
      <button
        type="button"
        class="subnav-btn"
        :class="{ 'subnav-btn--active': subView === 'play' }"
        @click="subView = 'play'"
      >
        实战对局
      </button>
      <button
        type="button"
        class="subnav-btn"
        :class="{ 'subnav-btn--active': subView === 'analyze' }"
        @click="subView = 'analyze'"
      >
        单局分析 · 随机发牌
      </button>
    </nav>

    <template v-if="subView === 'play'">
    <header class="play-head">
      <div class="meta-row" v-if="state">
        <span class="chip chip--seed">种子 <b>{{ state.seed }}</b></span>
        <span class="chip">庄家 <b>{{ seatName(state.dealer) }}</b></span>
        <span class="chip">牌墙 <b>{{ state.wallRemaining }}</b> 张</span>
        <span class="chip">连庄 <b>{{ state.lianZhuang }}</b></span>
        <span class="chip chip--rule">{{ state.rulesetName }}</span>
      </div>
      <div class="head-actions">
        <span class="kbd-strip">
          <kbd class="kbd">←</kbd><kbd class="kbd">→</kbd> 选牌 · <kbd class="kbd">Enter</kbd> 出牌 ·
          <kbd class="kbd">H</kbd> 采纳教练 · <kbd class="kbd">C</kbd> 教练开关 · <kbd class="kbd">R</kbd> 重开
        </span>
        <button
          type="button"
          class="btn-ghost"
          :class="{ 'btn-ghost--on': coachEnabled }"
          title="快捷键 C"
          @click="toggleCoach"
        >
          教练提示：{{ coachEnabled ? '开' : '关' }}
        </button>
        <button class="btn" type="button" :disabled="loading" title="快捷键 R" @click="onNewGame">
          {{ loading ? '处理中…' : '重新开局' }}
        </button>
      </div>
    </header>

    <p v-if="error" class="error">出错了：{{ error }}</p>

    <div class="cockpit" :class="{ 'cockpit--solo': !coachEnabled }">
      <div v-if="coachEnabled && coachSheet" class="sheet-backdrop" @click="coachSheet = false"></div>
      <aside v-if="coachEnabled" class="cockpit-side" :class="{ 'cockpit-side--open': coachSheet }">
      <div class="sheet-head">
        <div class="sheet-tabs">
          <button
            type="button"
            class="sheet-tab"
            :class="{ 'sheet-tab--active': coachTab === 'coach' }"
            @click="coachTab = 'coach'"
          >
            教练建议
          </button>
          <button
            type="button"
            class="sheet-tab"
            :class="{ 'sheet-tab--active': coachTab === 'read' }"
            @click="coachTab = 'read'"
          >
            读牌
          </button>
          <button
            type="button"
            class="sheet-tab"
            :class="{ 'sheet-tab--active': coachTab === 'memory' }"
            @click="coachTab = 'memory'"
          >
            关键记忆
          </button>
        </div>
        <button type="button" class="sheet-close" @click="coachSheet = false">完成</button>
      </div>
    <section
      v-if="coachEnabled && coach"
      class="coach pane"
      :class="{ 'pane--active': coachTab === 'coach' }"
    >
      <header class="coach-head">
        <div>
          <p class="eyebrow">实时教练 · 为什么这么打</p>
          <h2 class="coach-headline">{{ coach.headline }}</h2>
        </div>
        <div class="coach-metrics">
          <span class="coach-metric">
            <span>打后</span>
            <b>{{ coach.shantenAfter <= 0 ? '听牌' : `${coach.shantenAfter} 向听` }}</b>
          </span>
          <span class="coach-metric">
            <span>有效牌</span>
            <b>{{ coach.ukeireTotal }} 张</b>
          </span>
          <span class="coach-metric coach-metric--gold">
            <span>和牌概率参考</span>
            <b>{{ coach.winChancePct }}% · {{ coach.winChanceLabel }}</b>
          </span>
        </div>
      </header>

      <div v-if="coach.tenpaiWaits.length" class="coach-waits">
        <span class="muted">听牌：</span>
        <span v-for="w in coach.tenpaiWaits" :key="w.tile.index" class="coach-wait">
          <TileFace :index="w.tile.index" :suit="w.tile.suit" :rank="w.tile.rank" size="xs" />
          {{ w.tile.label }} × {{ w.remaining }}
        </span>
      </div>

      <ul class="coach-reasons">
        <li v-for="(r, i) in coach.reasons" :key="i">{{ r }}</li>
      </ul>

      <div class="coach-hints">
        <p v-if="coach.routeHint"><b>路线</b>{{ coach.routeHint }}</p>
        <p v-if="coach.gateHint"><b>门槛</b>{{ coach.gateHint }}</p>
        <p v-if="coach.chickenHint"><b>鸡牌</b>{{ coach.chickenHint }}</p>
        <p v-if="coach.defenseHint" class="coach-defense">
          <b>防守</b>{{ coach.defenseHint }}
        </p>
      </div>

      <div v-if="coach.shapeNotes.length" class="coach-shapes">
        <span class="coach-shapes-title">手上的复合形（别拆中间张）</span>
        <p v-for="(n, ni) in coach.shapeNotes" :key="`shape-${ni}`">{{ n }}</p>
      </div>

      <div
        v-if="
          coach.moves.length ||
          coach.effectiveDraws.length ||
          coach.improvementDraws.length ||
          coach.routeChances.length
        "
        class="fold"
      >
        <input id="fold-coach" class="fold-toggle" type="checkbox" />
        <label class="fold-head" for="fold-coach">为什么这么打 · 逐张进张 / 危险对比</label>
        <div class="fold-body">
      <div v-if="coach.moves.length" class="coach-moves">
        <p class="coach-moves-hint">点任意一行即可直接打出这张牌</p>
        <table class="coach-table">
          <thead>
            <tr>
              <th>可打</th>
              <th>打后</th>
              <th>有效牌</th>
              <th>和牌概率参考</th>
              <th>危险度</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="m in coach.moves"
              :key="m.tile.index"
              :class="{
                'coach-row--best': m.isBest,
                'coach-row--chosen': selectedTile === m.tile.index,
                'coach-row--clickable': clickableTiles.has(m.tile.index),
              }"
              @click="playTile(m.tile.index)"
            >
              <td>
                <span class="coach-tile">
                  <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
                  {{ m.tile.label }}
                </span>
              </td>
              <td>{{ m.shantenAfter <= 0 ? '听牌' : `${m.shantenAfter} 向听` }}</td>
              <td>{{ m.ukeireTotal }} 张</td>
              <td>{{ m.winChancePct }}%</td>
              <td>
                <span class="danger-chip" :class="dangerClass(m.dangerScore)">
                  {{ m.dangerScore }} · {{ m.dangerLabel }}
                </span>
                <span
                  class="danger-deal-in muted"
                  :title="`约束采样：打这张牌约 ${m.dealInPct}% 被任意一家和牌`"
                >
                  约 {{ m.dealInPct }}% 被和
                </span>
              </td>
              <td><span v-if="m.isBest" class="coach-tag">推荐</span></td>
            </tr>
          </tbody>
        </table>
      </div>

      <div v-if="coach.effectiveDraws.length" class="draws">
        <h3 class="sub-title">应该等什么进张（按还能摸到的概率排序）</h3>
        <table class="coach-table">
          <thead>
            <tr>
              <th>进张</th>
              <th>牌墙剩</th>
              <th>下张摸到</th>
              <th>本局能等到</th>
              <th>等什么 / 为什么</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="d in coach.effectiveDraws" :key="d.tile.index">
              <td>
                <span class="coach-tile">
                  <TileFace :index="d.tile.index" :suit="d.tile.suit" :rank="d.tile.rank" size="xs" />
                  {{ d.tile.label }}
                  <span v-if="d.isWin" class="coach-tag">和牌张</span>
                </span>
              </td>
              <td>{{ d.remaining }} 张</td>
              <td>{{ d.hitPct }}%</td>
              <td>
                <span class="arrive-bar">
                  <span class="arrive-fill" :style="{ width: d.arrivePct + '%' }" />
                </span>
                {{ d.arrivePct }}%
              </td>
              <td class="muted">{{ d.why }}</td>
            </tr>
          </tbody>
        </table>
      </div>

      <div v-if="coach.improvementDraws.length" class="draws improvement-draws">
        <h3 class="sub-title">改良牌：摸到不降向听，但能把牌型改顺（一层前瞻）</h3>
        <table class="coach-table">
          <thead>
            <tr>
              <th>改良牌</th>
              <th>牌墙剩</th>
              <th>下张摸到</th>
              <th>本局能等到</th>
              <th>摸到后</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="d in coach.improvementDraws" :key="d.tile.index">
              <td>
                <span class="coach-tile">
                  <TileFace :index="d.tile.index" :suit="d.tile.suit" :rank="d.tile.rank" size="xs" />
                  {{ d.tile.label }}
                </span>
              </td>
              <td>{{ d.remaining }} 张</td>
              <td>{{ d.hitPct }}%</td>
              <td>
                <span class="arrive-bar">
                  <span class="arrive-fill" :style="{ width: d.arrivePct + '%' }" />
                </span>
                {{ d.arrivePct }}%
              </td>
              <td class="muted">{{ d.why }}</td>
            </tr>
          </tbody>
        </table>
      </div>

      <div v-if="coach.routeChances.length" class="routes">
        <h3 class="sub-title">做牌概率与推断逻辑</h3>
        <ul class="route-list">
          <li v-for="r in coach.routeChances" :key="r.routeId">
            <b>{{ r.label }}</b>
            <span class="read-conf">承诺 {{ r.arrivePct }}%</span>
            <span class="muted"
              >（{{ r.fan }} 番，还差 {{ r.distance }} 步；顺其自然 {{ r.naturalPct }}%，溢价
              {{ r.edge >= 0 ? '+' : '' }}{{ r.edge.toFixed(1) }} 分/局）</span
            >
            <p class="route-basis muted">{{ r.basis }}</p>
          </li>
        </ul>
      </div>

      <p class="coach-basis">{{ coach.winChanceBasis }}</p>
        </div>
      </div>
    </section>

    <section
      v-if="coachEnabled && (coach?.memory.length || tableRead?.memory.length)"
      class="memory fold pane"
      :class="{ 'pane--active': coachTab === 'memory' }"
    >
      <input id="fold-memory" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-memory">本局关键记忆：安全牌 · 雷区 · 报听（{{ memoryItems.length }} 条）</label>
      <header class="reads-head">
        <div>
          <p class="eyebrow">记这几条就够 · 负担最低、最影响胜率</p>
          <h2 class="reads-title">本局关键记忆清单</h2>
        </div>
        <span class="muted">{{ memorySummary }}</span>
      </header>
      <div class="fold-body">
      <div class="memory-grid">
        <article v-for="(m, mi) in memoryItems" :key="`${m.kind}-${mi}`" class="memory-card">
          <div class="memory-head">
            <span class="memory-badge" :class="`memory-badge--${m.kind}`">{{ memoryKindName(m.kind) }}</span>
            <b>{{ m.title }}</b>
          </div>
          <p class="memory-detail">{{ m.detail }}</p>
          <div v-if="m.tiles.length" class="memory-tiles">
            <span class="muted">安全牌：</span>
            <TileFace
              v-for="t in m.tiles"
              :key="t.index"
              :index="t.index"
              :suit="t.suit"
              :rank="t.rank"
              size="xs"
            />
          </div>
        </article>
      </div>
      <p class="read-legend muted">
        推断逻辑：记「谁已报听 / 接近听牌」→ 打它牌河出现过的牌（熟张）；记「哪一色它几乎没打过」→ 那色生张别送；
        记「全场现物」→ 三家都打过的牌绝对安全。其余牌河细节交给教练，不需要背。
      </p>
      </div>
    </section>

    <section
      v-if="coachEnabled && tableRead && tableRead.opponents.length"
      class="reads fold pane"
      :class="{ 'pane--active': coachTab === 'read' }"
    >
      <input id="fold-reads" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-reads">读牌：谁在听牌 · 该防哪色（巡目进度 {{ tableRead.stage }}%）</label>
      <header class="reads-head">
        <div>
          <p class="eyebrow">牌桌读牌 · 依据公开牌面推断</p>
          <h2 class="reads-title">对手可能在做什么</h2>
        </div>
        <span class="muted">巡目进度 {{ tableRead.stage }}%（越高风险越需要防）</span>
      </header>
      <div class="fold-body">
      <div class="reads-grid">
        <article
          v-for="r in tableRead.opponents"
          :key="r.seat"
          class="read-card"
          :class="{ 'read-card--alert': r.tenpaiScore >= 80 }"
        >
          <div class="read-head">
            <b>{{ r.name }}</b>
            <span class="danger-chip" :class="tenpaiClass(r.tenpaiScore)">
              {{ r.tenpaiLabel }} · {{ r.tenpaiScore }}
            </span>
            <span v-if="r.declaredTing" class="tag tag--gold">报听</span>
            <span v-if="r.hasPass" class="tag tag--green">有豆可点胡</span>
            <span v-if="r.meldCount" class="muted">副露 {{ r.meldCount }} 组</span>
            <span class="muted">{{ suitLabel(r) }}</span>
          </div>
          <ul class="read-routes">
            <li v-for="rt in r.routes" :key="rt.routeId">
              <b>{{ rt.label }}</b>
              <span class="read-conf">{{ rt.confidence }}%</span>
              <span class="muted">{{ rt.evidence }}</span>
            </li>
          </ul>
          <p v-if="r.samplesUsed > 0" class="read-waits">
            <span class="muted">约束采样 {{ r.samplesUsed }} 手听牌形 · 高危和牌张：</span>
            <span
              v-for="w in topWaitTiles(r.dealInPct)"
              :key="w.index"
              class="read-wait-chip"
              :title="`已听牌时条件概率 ${r.conditionalPct[w.index] ?? 0}%`"
            >
              {{ w.label }} {{ w.pct }}%
            </span>
            <span class="muted">（{{ r.declaredTing ? '已报听按 100% 计' : `按听牌概率 ${r.tenpaiScore}% 折算` }}）</span>
          </p>
          <p class="read-note muted">{{ r.notes[0] }}</p>
        </article>
      </div>
      <p class="read-legend muted">
        推断只看牌河与副露：某花色几乎不打 = 可能在收集；碰杠越多 = 听牌越近；打过过的牌（熟张）相对安全。
      </p>
      </div>
    </section>
      </aside>

      <div class="cockpit-main">
    <!-- Three.js 真实透视牌桌：立体牌块 / 立牌手背 / 牌河平铺 / 光影 -->
    <div v-if="state && use3D" class="play3d-wrap">
      <PlayTable3D
        :state="state"
        :selected-tile="selectedTile"
        :clickable-tiles="clickableList"
        :recommended-tiles="recommendedList"
        :coach-enabled="coachEnabled"
        :loading="loading"
        @pick="handleTilePick"
        @deselect="clearTileSelection"
        @fallback="use3D = false"
      />

      <!-- 座位 HUD（DOM 覆盖层，不参与 3D 拾取） -->
      <div class="seat-hud seat-hud--top">
        <div class="pseat-head">
          <span class="pseat-name">对家</span>
          <span v-if="top.isDealer" class="dealer-badge">庄</span>
          <span v-if="top.declaredTing" class="tag tag--gold">报听</span>
          <span v-if="top.hasPass" class="tag tag--green">有豆</span>
          <span v-if="top.passedWin" class="tag tag--pass">过水</span>
          <span class="muted">{{ top.handCount }} 张</span>
        </div>
      </div>
      <div class="seat-hud seat-hud--left">
        <div class="pseat-head pseat-head--wrap">
          <span class="pseat-name">上家</span>
          <span v-if="left.isDealer" class="dealer-badge">庄</span>
          <span v-if="left.declaredTing" class="tag tag--gold">报听</span>
          <span v-if="left.hasPass" class="tag tag--green">有豆</span>
          <span v-if="left.passedWin" class="tag tag--pass">过水</span>
          <span class="muted">{{ left.handCount }} 张</span>
        </div>
      </div>
      <div class="seat-hud seat-hud--right">
        <div class="pseat-head pseat-head--wrap">
          <span class="pseat-name">下家</span>
          <span v-if="right.isDealer" class="dealer-badge">庄</span>
          <span v-if="right.declaredTing" class="tag tag--gold">报听</span>
          <span v-if="right.hasPass" class="tag tag--green">有豆</span>
          <span v-if="right.passedWin" class="tag tag--pass">过水</span>
          <span class="muted">{{ right.handCount }} 张</span>
        </div>
      </div>
      <div class="seat-hud seat-hud--bottom">
        <div class="pseat-head">
          <span class="pseat-name">本家</span>
          <span v-if="self.isDealer" class="dealer-badge">庄</span>
          <span v-if="self.declaredTing" class="tag tag--gold">报听</span>
          <span v-if="self.hasPass" class="tag tag--green">有豆</span>
          <span v-if="self.passedWin" class="tag tag--pass">过水</span>
          <span class="muted">{{ self.handCount }} 张</span>
        </div>
      </div>

      <!-- 桌心 HUD：牌墙 / 翻牌鸡 / 轮次提示 -->
      <div class="center-hud">
        <p class="wall-label">牌墙剩余 <b>{{ state.wallRemaining }}</b></p>
        <span v-if="state.wallRemaining === 0 && !settlement" class="tag tag--gold">
          {{ state.phase === 'claim' ? '河底捞鱼（最后一张弃牌）' : '海底牌（最后一张）' }}
        </span>
        <div class="chicken-row">
          <template v-if="state.chickens.indicator">
            <span class="muted">翻牌鸡</span>
            <span class="center-chicken-tile">{{
              state.chickens.chickenTile?.label ?? ''
            }}</span>
            <span v-if="state.chickens.goldYaoji" class="tag tag--gold">金幺鸡</span>
            <span v-if="state.chickens.goldWuguji" class="tag tag--gold">金乌骨鸡</span>
          </template>
          <span v-else class="muted">幺鸡 1番 · 乌骨鸡 2番</span>
        </div>
        <p v-if="humanTurn" class="turn-hint">
          {{ state.phase === 'claim' ? '等待你决定是否碰 / 杠 / 胡' : '轮到你出牌' }}
        </p>
        <p v-else-if="!settlement" class="turn-hint muted">对手行动中…</p>
      </div>
    </div>

    <!-- 2D 回退牌桌（WebGL 不可用或上下文丢失时） -->
    <div v-if="state && !use3D" class="play-grid">
      <section
        class="pseat pseat--top"
        :class="{ 'pseat--current': top.isCurrent, 'pseat--dealer': top.isDealer }"
      >
        <div class="pseat-head">
          <span class="pseat-name">对家</span>
          <span v-if="top.isDealer" class="dealer-badge">庄</span>
          <span v-if="top.declaredTing" class="tag tag--gold">报听</span>
          <span v-if="top.hasPass" class="tag tag--green">有豆</span>
          <span
            v-if="top.passedWin"
            class="tag tag--pass"
            title="过水：本巡放弃过点胡，到再次摸牌/碰杠前不能再点胡"
          >过水</span>
          <span class="muted">手牌 {{ top.handCount }} 张</span>
        </div>
        <!-- 对家手牌只露背面，一排摆开 -->
        <div v-if="top.handCount" class="hand-backs hand-backs--top">
          <TileBack v-for="n in top.handCount" :key="`top-b-${n}`" size="s" />
        </div>
        <div v-if="top.melds.length" class="melds">
          <div v-for="(m, i) in top.melds" :key="i" class="meld">
            <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="s" />
            <span class="meld-label">{{ m.label }}</span>
          </div>
        </div>
      </section>

      <section
        v-for="side in [
          { key: 'left', name: '上家', player: left },
          { key: 'right', name: '下家', player: right },
        ]"
        :key="side.key"
        class="pseat pseat--side"
        :class="[`pseat--${side.key}`, { 'pseat--current': side.player.isCurrent, 'pseat--dealer': side.player.isDealer }]"
      >
        <div class="pseat-head pseat-head--wrap">
          <span class="pseat-name">{{ side.name }}</span>
          <span v-if="side.player.isDealer" class="dealer-badge">庄</span>
          <span v-if="side.player.declaredTing" class="tag tag--gold">报听</span>
          <span v-if="side.player.hasPass" class="tag tag--green">有豆</span>
          <span
            v-if="side.player.passedWin"
            class="tag tag--pass"
            title="过水：本巡放弃过点胡，到再次摸牌/碰杠前不能再点胡"
          >过水</span>
          <span class="muted">{{ side.player.handCount }} 张</span>
        </div>
        <!-- 上下家手牌：侧面视角，只看到立牌厚度 -->
        <div
          v-if="side.player.handCount"
          class="hand-backs hand-backs--side"
          :class="`hand-backs--${side.key}`"
        >
          <TileBack
            v-for="n in side.player.handCount"
            :key="`${side.key}-b-${n}`"
            size="s"
            :style="sideBackStyle(n, side.player.handCount)"
          />
        </div>
        <div v-if="side.player.melds.length" class="melds melds--narrow">
          <div v-for="(m, i) in side.player.melds" :key="i" class="meld">
            <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
          </div>
        </div>
      </section>

      <!-- 牌桌中央：四家牌河按真实方位摆在中间 -->
      <div class="center">
        <div class="table-center">
          <div class="river-zone river-zone--top" aria-label="对家牌河">
            <TileFace
              v-for="(d, i) in top.discards"
              :key="`top-r-${i}`"
              :index="d.tile.index"
              :suit="d.tile.suit"
              :rank="d.tile.rank"
              size="xs"
            />
          </div>
          <div class="river-zone river-zone--left" aria-label="上家牌河">
            <TileFace
              v-for="(d, i) in left.discards"
              :key="`left-r-${i}`"
              :index="d.tile.index"
              :suit="d.tile.suit"
              :rank="d.tile.rank"
              size="xs"
            />
          </div>
          <div class="center-card">
            <p class="wall-label">牌墙剩余 <b>{{ state.wallRemaining }}</b></p>
            <p v-if="state.wallRemaining === 0 && !settlement" class="wall-last-tag">
              <span class="tag tag--gold" title="牌墙已摸完：当前自摸和牌计海底捞月，打出的最后一张被胡计河底捞鱼">
                {{ state.phase === 'claim' ? '河底捞鱼（最后一张弃牌）' : '海底牌（最后一张）' }}
              </span>
            </p>
            <div class="chicken-row">
              <template v-if="state.chickens.indicator">
                <span class="muted">翻牌鸡</span>
                <TileFace
                  :index="state.chickens.chickenTile!.index"
                  :suit="state.chickens.chickenTile!.suit"
                  :rank="state.chickens.chickenTile!.rank"
                  size="xs"
                />
                <span v-if="state.chickens.goldYaoji" class="tag tag--gold">金幺鸡</span>
                <span v-if="state.chickens.goldWuguji" class="tag tag--gold">金乌骨鸡</span>
              </template>
              <span v-else class="muted">幺鸡 1番 · 乌骨鸡 2番</span>
            </div>
            <p v-if="humanTurn" class="turn-hint">
              {{ state.phase === 'claim' ? '等待你决定是否碰 / 杠 / 胡' : '轮到你出牌' }}
            </p>
            <p v-else-if="!settlement" class="turn-hint muted">对手行动中…</p>
          </div>
          <div class="river-zone river-zone--right" aria-label="下家牌河">
            <TileFace
              v-for="(d, i) in right.discards"
              :key="`right-r-${i}`"
              :index="d.tile.index"
              :suit="d.tile.suit"
              :rank="d.tile.rank"
              size="xs"
            />
          </div>
          <div class="river-zone river-zone--bottom" aria-label="本家牌河">
            <TileFace
              v-for="(d, i) in self.discards"
              :key="`self-r-${i}`"
              :index="d.tile.index"
              :suit="d.tile.suit"
              :rank="d.tile.rank"
              size="xs"
            />
          </div>
        </div>
      </div>

      <section
        class="pseat pseat--bottom"
        :class="{ 'pseat--current': self.isCurrent, 'pseat--dealer': self.isDealer }"
      >
        <div class="pseat-head">
          <span class="pseat-name">本家</span>
          <span v-if="self.isDealer" class="dealer-badge">庄</span>
          <span v-if="self.declaredTing" class="tag tag--gold">报听</span>
          <span v-if="self.hasPass" class="tag tag--green">有豆（通行证）</span>
          <span
            v-if="self.passedWin"
            class="tag tag--pass"
            title="过水：本巡放弃过点胡，到再次摸牌/碰杠前不能再点胡"
          >过水（本巡不能点胡）</span>
          <span class="muted">手牌 {{ self.handCount }} 张</span>
        </div>
        <div v-if="self.melds.length" class="melds">
          <div v-for="(m, i) in self.melds" :key="i" class="meld">
            <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="s" />
            <span class="meld-label">{{ m.label }}</span>
          </div>
        </div>

        <div class="hand hand--large">
          <button
            v-for="(t, i) in self.hand"
            :key="`${t.index}-${i}`"
            type="button"
            class="tile-btn"
            :class="{
              'tile-btn--selected': selectedTile === t.index,
              'tile-btn--coach':
                coachEnabled &&
                !!coach?.recommendedTiles.some((rt) => rt.index === t.index),
              'tile-btn--disabled': humanTurn && !clickableTiles.has(t.index),
            }"
            :disabled="loading || !humanTurn || !clickableTiles.has(t.index)"
            @click="handleTilePick(t.index)"
          >
            <TileFace :index="t.index" :suit="t.suit" :rank="t.rank" size="l" />
            <span
              v-if="coachEnabled && tileDanger(t.index)"
              class="tile-danger"
              :class="dangerClass(tileDanger(t.index)!.score)"
              :title="`放铳危险度 ${tileDanger(t.index)!.score}/100（${tileDanger(t.index)!.label}）· 约 ${tileDanger(t.index)!.dealInPct}% 被和`"
            >
              {{ tileDanger(t.index)!.score }}
            </span>
          </button>
        </div>
      </section>
    </div>

    <!-- 出牌区控制（3D / 2D 共用）：上一手评价、教练摘要、报听切换、动作按钮 -->
    <div v-if="state && !settlement" class="play-controls">
      <p v-if="lastEval" class="last-eval last-eval--inline" :class="lastEval.ok ? 'last-eval--ok' : 'last-eval--bad'">
        {{ lastEval.text }}
      </p>

      <section v-if="coachEnabled && coach && humanTurn" class="coach-mini">
        <div class="coach-mini-main">
          <div class="coach-mini-line">
            <b class="coach-mini-action">{{ coachMiniAction }}</b>
            <span v-if="coachMiniMetrics" class="coach-mini-metrics">{{ coachMiniMetrics }}</span>
          </div>
          <p v-if="coachMiniReason" class="coach-mini-reason">{{ coachMiniReason }}</p>
        </div>
        <button type="button" class="coach-mini-more" @click="openCoach('coach')">详细</button>
      </section>

      <div v-if="humanTurn && tingOptions.length" class="ting-bar">
        <span class="ting-bar-label">首巡可报听</span>
        <button
          type="button"
          class="ting-opt"
          :class="{ 'ting-opt--on': !tingMode }"
          @click="tingMode = false"
        >
          正常出牌
        </button>
        <button
          type="button"
          class="ting-opt"
          :class="{ 'ting-opt--on': tingMode }"
          @click="tingMode = true"
        >
          报听并打出
        </button>
      </div>

      <div v-if="humanTurn" class="actions">
        <template v-if="specialActions.length">
          <button
            v-for="a in specialActions"
            :key="a.type + (a.tile?.index ?? '')"
            type="button"
            class="act-btn"
            :class="actionButtonClass(a.type)"
            :disabled="loading"
            @click="runAction(a.action)"
          >
            {{ a.label }}
          </button>
        </template>

        <template v-if="discardOptions.length === 1">
          <button
            type="button"
            class="act-btn act-btn--primary"
            :disabled="loading"
            @click="runAction(discardOptions[0].action)"
          >
            {{ discardOptions[0].label }}
          </button>
        </template>

        <template v-if="selectedOptions.length">
          <button
            v-for="o in selectedOptions"
            :key="o.type"
            type="button"
            class="act-btn act-btn--primary"
            :disabled="loading"
            @click="runAction(o.action)"
          >
            {{ o.label }}<kbd v-if="o.type !== 'declare_ting'" class="kbd">Enter</kbd>
          </button>
        </template>

        <span
          v-if="discardOptions.length > 1 && !selectedOptions.length"
          class="hint muted"
        >
          点手牌抬起，再点一次打出（点其他牌切换）<span class="kbd-strip">（<kbd class="kbd">←</kbd> <kbd class="kbd">→</kbd> 移动 · <kbd class="kbd">Enter</kbd> 打出 · <kbd class="kbd">H</kbd> 交给教练）</span>
        </span>
      </div>
    </div>

    <section v-if="settlement" class="settle">
      <header class="settle-head">
        <div>
          <p class="eyebrow">本局结算</p>
          <h2 class="settle-title">
            {{ settlement.outcomeText }}
            <template v-if="settlement.winner !== null">
              · {{ seatName(settlement.winner) }}和牌
            </template>
          </h2>
          <p class="settle-sub">
            <template v-if="settlement.winTile">
              和牌张：{{ settlement.winTile.label }}
            </template>
            <template v-else>
              四人听牌状态：{{ settlement.ting.map((t, i) => `${seatName(i)}${t ? '听' : '未听'}`).join(' / ') }}
            </template>
          </p>
        </div>
        <button class="btn" type="button" :disabled="loading" @click="onNewGame">再来一局</button>
      </header>

      <div v-if="settlement.fanSheet" class="settle-block">
        <h3>牌型算番（共 {{ settlement.fanSheet.fanTotal }} 番）</h3>
        <div class="fan-lines">
          <div v-for="l in settlement.fanSheet.lines" :key="l.id" class="fan-line">
            <span class="fan-name">{{ l.label }}</span>
            <span class="fan-value">+{{ l.value }} 番</span>
            <span class="muted">{{ l.detail }}</span>
          </div>
        </div>
      </div>

      <div class="settle-block">
        <h3>四家净分（零和）</h3>
        <div class="net-grid">
          <div
            v-for="(n, i) in settlement.net"
            :key="i"
            class="net-cell"
            :class="{ 'net-cell--pos': n > 0, 'net-cell--neg': n < 0 }"
          >
            <span class="net-name">{{ seatName(i) }}</span>
            <span class="net-value">{{ n > 0 ? `+${n}` : n }}</span>
            <span class="muted">{{ settlement.ting[i] ? '听牌' : '未听' }}</span>
          </div>
        </div>
        <p class="settle-sub">
          豆分 {{ settlement.gangPoints }} · 鸡分 {{ settlement.chickenPoints }} · 下一局庄家
          {{ seatName(settlement.nextDealer) }}（连庄 {{ settlement.nextLianZhuang }}）
        </p>
      </div>

      <div v-if="settleGroups.length" class="settle-block">
        <h3>结算明细</h3>
        <div class="settle-lines">
          <div
            v-for="g in settleGroups"
            :key="g.key"
            class="settle-line"
            :class="{ 'settle-line--mine': g.involvesSelf }"
          >
            <span class="kind-tag" :class="`kind-tag--${g.kind}`">{{ g.kindLabel }}</span>
            <div class="settle-line-body">
              <div class="settle-line-title">
                <b>{{ g.label }}</b>
                <span v-if="!g.payers.length" class="muted">仅说明</span>
                <span v-else-if="g.payers.length === 1" class="settle-transfer">
                  {{ seatName(g.payers[0]) }} → {{ seatName(g.to) }} ·
                  <b>{{ g.totalAmount }} 分</b>
                </span>
                <span v-else class="settle-transfer">
                  {{ g.payers.map(seatName).join('、') }} → {{ seatName(g.to) }} · 各付
                  {{ g.perAmount }} 分（共 <b>{{ g.totalAmount }} 分</b>）
                </span>
              </div>
              <span v-if="g.detail" class="muted">{{ g.detail }}</span>
            </div>
          </div>
        </div>
      </div>
    </section>
      </div>
    </div>
    </template>

    <AnalyzeView v-else />
  </div>
</template>

<style scoped>
.play {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.play-subnav {
  display: inline-flex;
  align-self: flex-start;
  padding: 3px;
  border-radius: 12px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  gap: 3px;
  max-width: 100%;
  overflow-x: auto;
}

/* Three.js 3D 牌桌容器 + DOM HUD 覆盖层 */
.play3d-wrap {
  position: relative;
  height: clamp(430px, 60vh, 620px);
  border-radius: 18px;
  overflow: hidden;
  border: 2px solid var(--felt-border);
  background: #1c2b23;
  box-shadow: var(--shadow-soft);
}

.play-controls {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.seat-hud {
  position: absolute;
  z-index: 3;
  pointer-events: none;
  padding: 4px 8px;
  border-radius: 10px;
  background: rgba(16, 28, 22, 0.58);
  border: 1px solid rgba(255, 255, 255, 0.1);
  backdrop-filter: blur(4px);
  -webkit-backdrop-filter: blur(4px);
}

.seat-hud .pseat-head {
  color: rgba(243, 236, 217, 0.82);
  font-size: 11.5px;
  gap: 5px;
  flex-wrap: wrap;
}

.seat-hud .pseat-name {
  color: #fff;
}

.seat-hud .muted {
  color: rgba(243, 236, 217, 0.72);
  font-size: 11px;
}

.seat-hud--top {
  top: 10px;
  left: 50%;
  transform: translateX(-50%);
}

.seat-hud--left {
  left: 10px;
  top: 50%;
  transform: translateY(-50%);
  max-width: 32%;
}

.seat-hud--right {
  right: 10px;
  top: 50%;
  transform: translateY(-50%);
  max-width: 32%;
}

.seat-hud--right .pseat-head {
  justify-content: flex-end;
}

.seat-hud--bottom {
  bottom: 10px;
  left: 50%;
  transform: translateX(-50%);
}

.center-hud {
  position: absolute;
  z-index: 2;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 3px;
  max-width: 42%;
  padding: 7px 10px;
  border-radius: 12px;
  background: rgba(18, 30, 24, 0.58);
  border: 1px solid rgba(255, 255, 255, 0.12);
  backdrop-filter: blur(4px);
  -webkit-backdrop-filter: blur(4px);
  color: #f3ecd9;
  text-align: center;
  pointer-events: none;
}

.center-hud .wall-label {
  margin: 0;
  font-size: 11.5px;
  color: rgba(243, 236, 217, 0.82);
}

.center-hud .wall-label b {
  color: #f0d28c;
  font-size: 18px;
}

.center-hud .muted {
  color: rgba(243, 236, 217, 0.78);
  font-size: 10.5px;
}

.center-hud .chicken-row {
  flex-wrap: wrap;
  justify-content: center;
  gap: 4px;
}

.center-hud .turn-hint {
  margin: 0;
  color: #f5d590;
  font-size: 11.5px;
}

.center-chicken-tile {
  font-size: 11px;
  font-weight: 700;
  padding: 0 5px;
  border-radius: 5px;
  background: rgba(255, 255, 255, 0.14);
}

.subnav-btn {
  padding: 8px 14px;
  border-radius: 9px;
  border: 0;
  background: transparent;
  color: var(--ink-dim);
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  white-space: nowrap;
}

.subnav-btn--active {
  background: linear-gradient(180deg, #f0d28c, #c99b47);
  color: #2c1d04;
}

/* 桌面驾驶舱：左边牌桌常驻，右边教练 / 记忆 / 读牌独立滚动并吸顶 */
.cockpit {
  display: grid;
  grid-template-columns: minmax(0, 1.6fr) minmax(320px, 0.85fr);
  gap: 14px;
  align-items: start;
}

.cockpit--solo {
  grid-template-columns: minmax(0, 1fr);
}

.cockpit-main {
  grid-column: 1;
  grid-row: 1;
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
}

.cockpit-side {
  grid-column: 2;
  grid-row: 1;
  position: sticky;
  top: 14px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
  /* 与牌桌同屏：教练栏自己滚动，牌桌始终留在视野里 */
  max-height: calc(100vh - 190px);
  overflow-y: auto;
  overscroll-behavior: contain;
  padding-right: 2px;
  scrollbar-width: thin;
}

@media (max-width: 1120px) {
  .cockpit {
    display: flex;
    flex-direction: column;
  }
  .cockpit-main {
    order: 1;
  }
  .cockpit-side {
    order: 2;
    position: static;
    max-height: none;
    overflow: visible;
  }
}

/* 宽屏下 14 张手牌排成一行，出牌决策不用在两行之间来回找 */
@media (min-width: 1121px) {
  .hand--large {
    --tile-l: 46px;
    gap: 4px;
  }
}

.kbd,
.kbd-strip {
  display: none;
}

@media (min-width: 721px) {
  .kbd {
    display: inline-block;
    margin-left: 4px;
    font-family: inherit;
    font-size: 10.5px;
    font-weight: 700;
    line-height: 1;
    padding: 2px 5px;
    border-radius: 5px;
    border: 1px solid var(--card-border);
    border-bottom-width: 2px;
    background: var(--card-soft);
    color: var(--ink-dim);
  }

  .act-btn .kbd {
    background: rgba(255, 255, 255, 0.6);
    color: #4a3510;
  }

  .kbd-strip {
    display: inline;
    font-size: 11.5px;
    color: var(--ink-dim);
  }

  .head-actions .kbd-strip {
    margin-right: auto;
  }
}

.play-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

/* 手机端就近提示组件：桌面端由右侧教练栏 / 直接点牌承担 */
.sheet-head,
.sheet-backdrop,
.coach-mini {
  display: none;
}

.sheet-tabs {
  display: flex;
  gap: 4px;
  padding: 3px;
  border-radius: 10px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
}

.sheet-tab {
  padding: 7px 12px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink-dim);
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}

.sheet-tab--active {
  background: linear-gradient(180deg, #f0d28c, #c99b47);
  color: #2c1d04;
}

.sheet-close {
  padding: 7px 12px;
  border-radius: 10px;
  border: 1px solid var(--card-border);
  background: var(--card);
  color: var(--ink);
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}

.ting-bar {
  display: flex;
  align-items: center;
  justify-content: center;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 12px;
  color: var(--ink-dim);
}

.ting-bar-label {
  font-size: 11.5px;
  color: var(--ink-dim);
}

.ting-opt {
  padding: 6px 12px;
  border-radius: 999px;
  border: 1px solid var(--card-border);
  background: var(--card);
  color: var(--ink-dim);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}

.ting-opt--on {
  border-color: var(--gold);
  background: var(--gold-bg);
  color: var(--gold);
}

.last-eval--inline {
  width: 100%;
  max-width: 640px;
  text-align: left;
}

.coach-moves-hint {
  margin: 0;
  padding: 7px 10px;
  font-size: 11.5px;
  color: var(--ink-dim);
  border-bottom: 1px solid var(--line);
}

.meta-row {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.chip {
  font-size: 12px;
  color: var(--ink-dim);
  padding: 5px 11px;
  border-radius: 999px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.chip b {
  color: var(--ink);
  margin-left: 2px;
}

.chip--rule {
  border-color: var(--gold-border);
  color: var(--gold);
}

.btn {
  padding: 9px 20px;
  border-radius: 12px;
  border: 1px solid var(--gold-border);
  background: linear-gradient(180deg, #f1d494, #cb9c4a);
  color: #2c1d04;
  font-size: 14px;
  font-weight: 700;
  cursor: pointer;
}

.btn:disabled {
  opacity: 0.6;
  cursor: default;
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.btn-ghost {
  padding: 8px 14px;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card);
  color: var(--ink-dim);
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}

.btn-ghost--on {
  border-color: var(--ok-border);
  color: var(--ok);
  background: var(--ok-bg);
}

.last-eval {
  margin: 0;
  padding: 9px 13px;
  border-radius: 12px;
  font-size: 12.5px;
  line-height: 1.55;
}

.last-eval--ok {
  background: var(--ok-bg);
  border: 1px solid var(--ok-border);
  color: var(--ok);
}

.last-eval--bad {
  background: var(--warn-bg);
  border: 1px solid var(--warn-border);
  color: var(--warn);
}

.coach {
  border-radius: 16px;
  padding: 14px 16px;
  background: linear-gradient(155deg, #f8eed8, var(--card));
  border: 1px solid var(--gold-border);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.coach-head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.eyebrow {
  margin: 0;
  font-size: 11px;
  letter-spacing: 0.14em;
  color: var(--gold);
}

.coach-headline {
  margin: 4px 0 0;
  font-size: 20px;
}

.coach-metrics {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.coach-metric {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 6px 12px;
  border-radius: 10px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  font-size: 11.5px;
  color: var(--ink-dim);
}

.coach-metric b {
  font-size: 14px;
  color: var(--ink);
}

.coach-metric--gold {
  border-color: var(--gold-border);
}

.coach-metric--gold b {
  color: var(--gold);
}

.coach-waits {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 12px;
}

.coach-wait {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 8px 2px 3px;
  border-radius: 999px;
  background: var(--card-soft);
}

.coach-reasons {
  margin: 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--ink);
}

.coach-hints {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 12px;
  line-height: 1.55;
  color: var(--ink-dim);
}

.coach-hints p {
  margin: 0;
}

.coach-hints b {
  display: inline-block;
  margin-right: 6px;
  color: var(--gold);
  font-size: 11px;
  letter-spacing: 0.04em;
}

.coach-moves {
  overflow-x: auto;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card-soft);
}

.coach-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12.5px;
}

.coach-table th,
.coach-table td {
  padding: 7px 10px;
  text-align: left;
  border-bottom: 1px solid var(--line);
  white-space: nowrap;
}

.coach-table th {
  font-size: 11px;
  color: var(--ink-dim);
  font-weight: 600;
}

.coach-table tbody tr:last-child td {
  border-bottom: 0;
}

.coach-row--best {
  background: var(--ok-bg);
}

.coach-row--chosen {
  outline: 1px solid var(--gold);
  outline-offset: -1px;
}

.coach-row--clickable {
  cursor: pointer;
}

.coach-row--clickable:hover {
  background: #f6f0e2;
}

.coach-tile {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.coach-tag {
  font-size: 11px;
  font-weight: 700;
  padding: 2px 6px;
  border-radius: 6px;
  background: var(--gold-bg);
  color: var(--gold);
}

.coach-basis {
  margin: 0;
  font-size: 11px;
  line-height: 1.5;
  color: var(--ink-dim);
}

.coach-defense b {
  color: var(--danger);
}

.coach-shapes {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-top: 8px;
  padding: 9px 12px;
  border-radius: 10px;
  background: rgba(226, 189, 114, 0.08);
  border: 1px solid rgba(226, 189, 114, 0.28);
}

.coach-shapes-title {
  font-size: 11.5px;
  font-weight: 700;
  color: var(--gold);
}

.coach-shapes p {
  margin: 0;
  font-size: 12px;
  line-height: 1.6;
}

.danger-chip {
  display: inline-block;
  padding: 1px 7px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 700;
  border: 1px solid transparent;
}

.danger--safe {
  background: rgba(87, 214, 141, 0.12);
  border-color: rgba(87, 214, 141, 0.32);
  color: #1f7a45;
}

.danger--low {
  background: rgba(140, 180, 255, 0.14);
  border-color: rgba(140, 180, 255, 0.34);
  color: #2b5aa8;
}

.danger--mid {
  background: rgba(226, 189, 114, 0.16);
  border-color: rgba(226, 189, 114, 0.4);
  color: #8a6212;
}

.danger--high {
  background: rgba(226, 106, 106, 0.14);
  border-color: rgba(226, 106, 106, 0.36);
  color: #a32626;
}

.reads {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px 16px;
  border-radius: 16px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.reads-head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 12px;
}

.reads-title {
  margin: 2px 0 0;
  font-size: 17px;
}

.reads-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}

.read-card {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px 12px;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.04);
  border: 1px solid var(--card-border);
}

.read-card--alert {
  border-color: rgba(226, 106, 106, 0.42);
}

.read-head {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
}

.read-routes {
  margin: 0;
  padding-left: 16px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 12px;
}

.read-routes li {
  line-height: 1.55;
}

.read-conf {
  margin-left: 6px;
  font-weight: 700;
  color: var(--gold);
}

.read-note {
  margin: 0;
  font-size: 11.5px;
  line-height: 1.55;
}

.read-waits {
  margin: 0;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 6px;
  font-size: 11.5px;
  line-height: 1.55;
}

.read-wait-chip {
  display: inline-block;
  padding: 0 6px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 700;
  background: rgba(226, 106, 106, 0.12);
  border: 1px solid rgba(226, 106, 106, 0.32);
  color: #a32626;
  cursor: help;
}

.danger-deal-in {
  display: block;
  margin-top: 2px;
  font-size: 11px;
  cursor: help;
}

.sub-title {
  margin: 0 0 6px;
  font-size: 13px;
  color: var(--gold);
}

.draws {
  margin-top: 10px;
  overflow-x: auto;
  -webkit-overflow-scrolling: touch;
}

.arrive-bar {
  display: inline-block;
  width: 46px;
  height: 6px;
  margin-right: 6px;
  border-radius: 999px;
  background: rgba(0, 0, 0, 0.1);
  overflow: hidden;
  vertical-align: middle;
}

.arrive-fill {
  display: block;
  height: 100%;
  background: linear-gradient(90deg, #6cc48a, #e2bd72);
}

.routes {
  margin-top: 10px;
}

.route-list {
  margin: 0;
  padding-left: 16px;
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12.5px;
}

.route-basis {
  margin: 1px 0 0;
  font-size: 11.5px;
  line-height: 1.55;
}

.memory {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px 16px;
  border-radius: 16px;
  background: var(--card);
  border: 1px solid var(--gold-border);
}

.memory-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}

.memory-card {
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: 10px 12px;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.04);
  border: 1px solid var(--card-border);
}

.memory-head {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
}

.memory-badge {
  flex: none;
  padding: 1px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 700;
  border: 1px solid var(--card-border);
  color: var(--ink-dim);
}

.memory-badge--meld_watch,
.memory-badge--pass {
  background: rgba(226, 106, 106, 0.12);
  border-color: rgba(226, 106, 106, 0.34);
  color: #a32626;
}

.memory-badge--avoid_suit {
  background: rgba(226, 189, 114, 0.16);
  border-color: rgba(226, 189, 114, 0.4);
  color: #8a6212;
}

.memory-badge--genbutsu {
  background: rgba(87, 214, 141, 0.12);
  border-color: rgba(87, 214, 141, 0.32);
  color: #1f7a45;
}

.memory-detail {
  margin: 0;
  font-size: 12px;
  line-height: 1.6;
}

.memory-tiles {
  display: flex;
  align-items: center;
  gap: 3px;
  font-size: 11.5px;
}

.read-legend {
  margin: 0;
  font-size: 11.5px;
}

@media (max-width: 1080px) {
  .reads-grid,
  .memory-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}

.tile-btn--coach {
  outline: 2px solid var(--gold);
  outline-offset: 2px;
  border-radius: 8px;
}

.error {
  margin: 0;
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger);
  font-size: 13px;
}

.play-grid {
  display: grid;
  grid-template-areas:
    'top top top'
    'left center right'
    'bottom bottom bottom';
  grid-template-columns: minmax(0, 1fr) minmax(0, 1.5fr) minmax(0, 1fr);
  grid-template-rows: auto 1fr auto;
  gap: 10px 14px;
  padding: 18px 20px 22px;
  border-radius: 20px;
  border: 2px solid var(--felt-border);
  background: radial-gradient(ellipse at 50% 42%, var(--felt-0) 0%, var(--felt-1) 52%, var(--felt-2) 100%);
  box-shadow:
    inset 0 0 40px rgba(70, 96, 78, 0.18),
    var(--shadow-soft);
}

.pseat {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 8px;
  border-radius: 14px;
  min-width: 0;
}

.pseat--top {
  grid-area: top;
  align-items: center;
}

.pseat--left {
  grid-area: left;
}

.pseat--right {
  grid-area: right;
}

.pseat--bottom {
  grid-area: bottom;
  align-items: center;
  gap: 10px;
}

.pseat--current {
  background: rgba(138, 90, 24, 0.1);
  box-shadow: inset 0 0 0 1px rgba(138, 90, 24, 0.45);
}

.pseat--dealer {
  border: 1px dashed rgba(138, 90, 24, 0.4);
}

.pseat-head {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 13px;
  color: var(--ink-dim);
}

.pseat-head--wrap {
  flex-wrap: wrap;
  row-gap: 4px;
}

.pseat-name {
  color: var(--ink);
  font-weight: 700;
}

.dealer-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: linear-gradient(180deg, #f0d08a, #c79a45);
  color: #3b2a08;
  font-size: 12px;
  font-weight: 700;
}

.tag {
  font-size: 11.5px;
  padding: 1px 6px;
  border-radius: 6px;
  font-weight: 700;
}

.tag--gold {
  background: var(--gold-bg);
  color: var(--gold);
}

.tag--green {
  background: var(--ok-bg);
  color: var(--ok);
}

.tag--pass {
  background: rgba(226, 106, 106, 0.14);
  color: #a32626;
}

.muted {
  color: var(--ink-dim);
  font-size: 12px;
}

.melds {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  justify-content: center;
  /* 碰杠明牌平放在桌边，跟随桌面透视 */
  transform: perspective(640px) rotateX(32deg);
  transform-origin: 50% 50%;
}

.melds--narrow {
  gap: 3px;
}

.meld {
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 2px 4px;
  border-radius: 8px;
  background: rgba(255, 252, 244, 0.5);
}

.meld-label {
  font-size: 11px;
  color: var(--ink-dim);
}

/* 对手手牌：3D 立牌。对家一排背面向着自己，上下家侧向立成一列 */
.hand-backs {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  justify-content: center;
  gap: 2px;
  max-width: 100%;
}

/* 对家：一整排立牌立在牌架上，后仰并露出顶部厚度 */
.hand-backs--top {
  position: relative;
  gap: 1px;
  padding: 4px 8px 10px;
  border-radius: 8px;
  perspective: 620px;
  perspective-origin: 50% 160%;
  background: linear-gradient(180deg, rgba(255, 255, 255, 0.18), rgba(42, 72, 58, 0.22));
  box-shadow:
    inset 0 -2px 0 rgba(28, 52, 42, 0.24),
    0 8px 14px rgba(35, 58, 46, 0.22);
}

/* 牌架横梁：让手牌明确“立在架上” */
.hand-backs--top::before {
  content: '';
  position: absolute;
  left: 8px;
  right: 8px;
  bottom: 2px;
  height: 6px;
  border-radius: 4px;
  background: linear-gradient(180deg, #86643c, #4f3820);
  box-shadow: 0 4px 7px rgba(20, 35, 28, 0.38);
}

.hand-backs--top :deep(.tile-back) {
  transform: rotateX(36deg);
  transform-origin: 50% 100%;
}

/* 上下家：牌沿桌边竖直站立，从本家视角看到倾斜的牌背与厚度 */
.hand-backs--side {
  position: relative;
  --tile-s: clamp(18px, 4.8vw, 24px);
  flex-direction: column;
  gap: 0;
  padding: 4px 2px;
  border-radius: 8px;
  perspective: 520px;
  perspective-origin: 50% 50%;
  background: linear-gradient(180deg, rgba(42, 72, 58, 0.04), rgba(42, 72, 58, 0.24));
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.1);
}

/* 竖立的牌架边梁 */
.hand-backs--side::before {
  content: '';
  position: absolute;
  top: 6px;
  bottom: 6px;
  width: 6px;
  border-radius: 4px;
  background: linear-gradient(90deg, #86643c, #4f3820);
  box-shadow: 2px 4px 7px rgba(20, 35, 28, 0.34);
}

.hand-backs--left::before {
  left: 2px;
}

.hand-backs--right::before {
  right: 2px;
}

.hand-backs--side :deep(.tile-back) {
  transform-origin: 50% 100%;
}

/* 上家（左）：牌面朝左，本家看到斜向牌背 + 右侧厚边 */
.hand-backs--left :deep(.tile-back) {
  transform: scale(var(--side-scale, 1)) rotateX(26deg) rotateY(54deg);
}

/* 下家（右）：镜像朝向 */
.hand-backs--right :deep(.tile-back) {
  transform: scale(var(--side-scale, 1)) rotateX(26deg) rotateY(-54deg);
}

.hand-backs--side :deep(.tile-back + .tile-back) {
  margin-top: calc(var(--tile-s, 26px) * -0.84);
}

.center {
  grid-area: center;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
}

/* 牌桌中央：四家牌河平铺在桌面上，围绕中心信息 */
.table-center {
  display: grid;
  grid-template-areas:
    '. river-top .'
    'river-left info river-right'
    '. river-bottom .';
  grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
  align-items: center;
  justify-items: center;
  gap: 6px 8px;
  width: 100%;
  max-width: 540px;
  perspective: 720px;
  perspective-origin: 50% 45%;
}

.river-zone {
  display: flex;
  flex-wrap: wrap;
  align-content: flex-start;
  justify-content: center;
  gap: 2px;
  min-width: 0;
  /* 弃牌平躺在牌桌上：近大远小、带透视缩短 */
  transform: rotateX(42deg);
  transform-origin: 50% 50%;
}

.river-zone--top {
  grid-area: river-top;
  max-width: calc(var(--tile-xs, 18px) * 6 + 10px);
}

.river-zone--bottom {
  grid-area: river-bottom;
  max-width: calc(var(--tile-xs, 18px) * 6 + 10px);
}

.river-zone--left {
  grid-area: river-left;
  max-width: calc(var(--tile-xs, 18px) * 2 + 2px);
  justify-content: flex-start;
}

.river-zone--right {
  grid-area: river-right;
  max-width: calc(var(--tile-xs, 18px) * 2 + 2px);
  justify-content: flex-start;
}

.center-card {
  grid-area: info;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 16px 22px;
  border-radius: 16px;
  background: rgba(255, 252, 244, 0.62);
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.65);
  text-align: center;
}

.wall-label {
  margin: 0;
  font-size: 14px;
  color: var(--ink-dim);
}

.wall-last-tag {
  margin: 2px 0 0;
}

.wall-label b {
  color: var(--gold);
  font-size: 20px;
  margin: 0 2px;
}

.chicken-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.turn-hint {
  margin: 0;
  font-size: 12.5px;
  color: #7a4d12;
}

.hand {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 5px;
  max-width: 100%;
}

.tile-btn {
  position: relative;
  padding: 0;
  border: 0;
  background: none;
  border-radius: 8px;
  cursor: pointer;
  transition: transform 0.1s ease;
}

.tile-danger {
  position: absolute;
  top: -4px;
  right: -4px;
  min-width: 17px;
  padding: 0 3px;
  border-radius: 999px;
  font-size: 9.5px;
  font-weight: 800;
  line-height: 15px;
  text-align: center;
  pointer-events: none;
}

.tile-btn:hover:not(:disabled) {
  transform: translateY(-3px);
}

.tile-btn--selected {
  transform: translateY(-7px);
  outline: 2px solid var(--gold);
  outline-offset: 2px;
}

.tile-btn--disabled {
  opacity: 0.55;
  cursor: default;
}

.actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 9px;
  min-height: 40px;
}

.act-btn {
  padding: 10px 22px;
  border-radius: 12px;
  border: 1px solid transparent;
  font-size: 14.5px;
  font-weight: 700;
  cursor: pointer;
  letter-spacing: 0.04em;
}

.act-btn:disabled {
  opacity: 0.6;
  cursor: default;
}

.act-btn--primary {
  background: linear-gradient(180deg, #f1d494, #cb9c4a);
  color: #2c1d04;
  border-color: var(--gold-border);
}

.act-btn--win {
  background: linear-gradient(180deg, #cbe8d4, #92cba9);
  color: #123a24;
  border-color: var(--ok-border);
}

.act-btn--ghost {
  background: var(--card);
  color: var(--ink);
  border-color: var(--card-border);
}

.hint {
  font-size: 12.5px;
}

.settle {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 18px 20px;
  border-radius: 18px;
  background: var(--card);
  border: 1px solid var(--gold-border);
}

.settle-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 14px;
  flex-wrap: wrap;
}

.eyebrow {
  margin: 0;
  font-size: 11.5px;
  letter-spacing: 0.12em;
  color: var(--ink-dim);
}

.settle-title {
  margin: 4px 0;
  font-size: 22px;
}

.settle-sub {
  margin: 0;
  font-size: 12.5px;
  color: var(--ink-dim);
}

.settle-block h3 {
  margin: 0 0 8px;
  font-size: 13px;
  color: var(--gold);
  letter-spacing: 0.05em;
}

.fan-lines,
.settle-lines {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.fan-line {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 10px;
  padding: 7px 10px;
  border-radius: 10px;
  background: var(--card-soft);
}

.fan-name {
  font-weight: 700;
  font-size: 13px;
}

.fan-value {
  color: var(--gold);
  font-weight: 700;
  font-size: 12.5px;
}

.net-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
  margin-bottom: 8px;
}

.net-cell {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  padding: 10px 6px;
  border-radius: 12px;
  background: var(--card-soft);
}

.net-cell--pos {
  background: var(--ok-bg);
}

.net-cell--neg {
  background: var(--danger-bg);
}

.net-name {
  font-size: 12px;
  color: var(--ink-dim);
}

.net-value {
  font-size: 18px;
  font-weight: 800;
}

.settle-line {
  display: flex;
  gap: 10px;
  padding: 7px 10px;
  border-radius: 10px;
  background: var(--card-soft);
  border: 1px solid transparent;
}

/* 涉及本家的结算行轻微高亮，方便一眼看出自己的收支 */
.settle-line--mine {
  border-color: var(--gold-border);
  background: var(--gold-bg);
}

.settle-transfer {
  font-size: 12px;
  color: var(--ink-dim);
}

.settle-transfer b {
  color: var(--ink);
}

.settle-line-body {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.settle-line-title {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 8px;
  font-size: 12.5px;
}

.kind-tag {
  flex: none;
  align-self: flex-start;
  font-size: 11px;
  padding: 2px 6px;
  border-radius: 6px;
  text-transform: uppercase;
  background: var(--line);
  color: var(--ink-dim);
}

.kind-tag--gang {
  background: var(--info-bg);
  color: var(--info);
}

.kind-tag--chicken {
  background: var(--gold-bg);
  color: var(--gold);
}

.kind-tag--chajiao {
  background: var(--warn-bg);
  color: var(--warn);
}

.kind-tag--penalty {
  background: var(--danger-bg);
  color: var(--danger);
}

@media (max-width: 980px) {
  .play-grid {
    grid-template-areas:
      'top'
      'center'
      'left'
      'right'
      'bottom';
    grid-template-columns: minmax(0, 1fr);
  }
  .net-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

/* 手机：压缩留白与字号，表格可横向滑动，按钮保证 44px 触控高度 */
@media (max-width: 720px) {
  .play {
    gap: 10px;
    padding-bottom: 88px;
  }

  .play3d-wrap {
    height: clamp(340px, 52vh, 470px);
    border-radius: 14px;
  }

  .seat-hud {
    padding: 3px 6px;
  }

  .seat-hud .pseat-head {
    font-size: 10.5px;
    gap: 4px;
  }

  .seat-hud .muted {
    font-size: 10px;
  }

  .seat-hud--left,
  .seat-hud--right {
    max-width: 26%;
  }

  .center-hud {
    padding: 5px 7px;
    gap: 2px;
    max-width: 46%;
  }

  .center-hud .wall-label {
    font-size: 10.5px;
  }

  .center-hud .wall-label b {
    font-size: 15px;
  }

  .center-hud .muted,
  .center-hud .turn-hint {
    font-size: 10px;
  }

  /* 高频优先：牌桌与结算在前，教练深度内容在后 */
  .cockpit,
  .cockpit-main,
  .cockpit-side {
    display: contents;
  }

  .play-grid,
  .play3d-wrap,
  .play-controls {
    order: 1;
  }
  .settle {
    order: 2;
  }
  .coach {
    order: 3;
  }
  .memory {
    order: 4;
  }
  .reads {
    order: 5;
  }

  .chip--seed {
    display: none;
  }
  /* 折叠头已带标题，桌面端的区块头在手机上收起 */
  .memory .reads-head,
  .reads .reads-head {
    display: none;
  }

  /* 出牌 / 碰杠胡 / 过 —— 固定在拇指区，每手必点不用再找 */
  .actions {
    position: fixed;
    left: 0;
    right: 0;
    bottom: calc(52px + var(--safe-bottom));
    z-index: 36;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    padding: 10px 12px;
    background: rgba(253, 250, 242, 0.97);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border-top: 1px solid var(--card-border);
  }

  .play-head {
    gap: 8px;
  }

  .meta-row {
    gap: 6px;
  }

  .chip {
    font-size: 11.5px;
    padding: 4px 9px;
  }

  .head-actions {
    width: 100%;
    justify-content: space-between;
  }

  .head-actions .btn {
    flex: 1;
    padding: 9px 12px;
    font-size: 13.5px;
  }

  .btn-ghost {
    padding: 8px 12px;
  }

  .coach {
    padding: 12px;
    border-radius: 14px;
    gap: 8px;
  }

  .coach-headline {
    font-size: 17px;
  }

  .coach-metrics {
    width: 100%;
    gap: 6px;
  }

  .coach-metric {
    flex: 1 1 30%;
    padding: 5px 8px;
    font-size: 11px;
  }

  .coach-metric b {
    font-size: 13px;
  }

  .coach-reasons {
    font-size: 12px;
  }

  .coach-table {
    font-size: 12px;
  }

  .coach-table th,
  .coach-table td {
    padding: 6px 8px;
  }

  .draws {
    margin-top: 8px;
  }

  .draws .coach-table td:last-child {
    white-space: normal;
    min-width: 150px;
  }

  .reads,
  .memory {
    padding: 12px;
    border-radius: 14px;
  }

  .reads-head {
    flex-wrap: wrap;
    gap: 6px;
  }

  .reads-title {
    font-size: 16px;
  }

  .read-head {
    flex-wrap: wrap;
    row-gap: 4px;
  }

  .read-card,
  .memory-card {
    padding: 9px 10px;
  }

  .memory-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }

  .play-grid {
    padding: 10px 6px 12px;
    gap: 6px;
    border-radius: 16px;
    /* 真实牌桌视角：本家在下方，对家在上方，上家在左、下家在右，牌墙居中 */
    grid-template-areas:
      'top top top'
      'left center right'
      'bottom bottom bottom';
    grid-template-columns: minmax(0, 0.82fr) minmax(0, 1.86fr) minmax(0, 0.82fr);
  }

  .pseat {
    padding: 6px 4px;
  }

  /* 对家 13 张牌背一排放下 */
  .hand-backs--top {
    --tile-s: clamp(15px, 4.3vw, 22px);
    gap: 1px;
  }

  .hand-backs--top {
    padding: 3px 4px 8px;
  }

  .hand-backs--side :deep(.tile-back + .tile-back) {
    margin-top: calc(var(--tile-s, 24px) * -0.88);
  }

  .table-center {
    gap: 4px 5px;
  }

  .river-zone {
    gap: 1px;
    transform: rotateX(32deg);
  }

  .melds {
    transform: perspective(560px) rotateX(26deg);
  }

  .river-zone--top,
  .river-zone--bottom {
    max-width: calc(var(--tile-xs, 18px) * 6 + 5px);
  }

  .center-card {
    padding: 6px 4px;
    gap: 4px;
    border-radius: 12px;
  }

  .center-card .muted,
  .turn-hint {
    font-size: 11px;
    line-height: 1.35;
  }

  .wall-label {
    font-size: 11px;
  }

  .wall-label b {
    font-size: 15px;
  }

  .chicken-row {
    flex-wrap: wrap;
    justify-content: center;
    gap: 3px;
  }

  .hand {
    gap: 4px;
  }

  .act-btn {
    min-height: 44px;
    padding: 10px 18px;
  }

  .actions {
    gap: 8px;
  }

  .settle {
    padding: 14px 12px;
    border-radius: 14px;
  }

  .settle-title {
    font-size: 19px;
  }

  .net-grid {
    gap: 6px;
  }

  .net-value {
    font-size: 16px;
  }

  .fan-line {
    padding: 7px 8px;
    gap: 6px;
  }

  .settle-line {
    padding: 7px 8px;
  }

  .sub-title {
    font-size: 12.5px;
  }
}

/* 手机端教练就近化：手牌上方摘要条 + 底部面板分页，不再上下翻找 */
@media (max-width: 720px) {
  .play-subnav {
    display: flex;
    align-self: stretch;
  }

  .subnav-btn {
    flex: 1;
    min-height: 40px;
    padding: 8px 10px;
    font-size: 12.5px;
  }

  .coach-mini {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border-radius: 12px;
    border: 1px solid var(--gold-border);
    background: var(--gold-bg);
    text-align: left;
  }

  .coach-mini-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .coach-mini-line {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
  }

  .coach-mini-action {
    font-size: 14px;
    color: var(--gold);
  }

  .coach-mini-metrics {
    font-size: 11.5px;
    color: var(--ink-dim);
  }

  .coach-mini-reason {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--ink);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .coach-mini-more {
    flex: none;
    min-height: 40px;
    padding: 8px 12px;
    border-radius: 10px;
    border: 1px solid var(--gold-border);
    background: var(--card);
    color: var(--gold);
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
  }

  .sheet-backdrop {
    display: block;
    position: fixed;
    inset: 0;
    z-index: 48;
    background: rgba(38, 32, 20, 0.42);
    backdrop-filter: blur(3px);
    -webkit-backdrop-filter: blur(3px);
  }

  .cockpit-side {
    display: flex;
    flex-direction: column;
    gap: 10px;
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 50;
    max-height: 82vh;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 10px 12px calc(64px + var(--safe-bottom));
    border-radius: 18px 18px 0 0;
    background: var(--bg-1);
    border-top: 1px solid var(--gold-border);
    box-shadow: 0 -12px 34px rgba(60, 45, 15, 0.28);
    transform: translateY(105%);
    visibility: hidden;
    pointer-events: none;
    transition:
      transform 0.22s ease,
      visibility 0.22s;
  }

  .cockpit-side--open {
    transform: translateY(0);
    visibility: visible;
    pointer-events: auto;
  }

  .sheet-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    position: sticky;
    top: -10px;
    z-index: 2;
    margin: -10px 0 0;
    padding: 10px 0 8px;
    background: var(--bg-1);
  }

  .cockpit-side .pane {
    display: none;
  }

  .cockpit-side .pane.pane--active {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  /* 面板里的说明直接展开，不再多一次折叠点击 */
  .cockpit-side .fold-head,
  .cockpit-side .fold-toggle {
    display: none;
  }

  .cockpit-side .fold-body {
    display: block;
  }
}
</style>
