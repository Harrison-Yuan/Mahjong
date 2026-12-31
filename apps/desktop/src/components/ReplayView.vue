<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import ReplayBoard from './replay/ReplayBoard.vue'
import {
  replayAt,
  replayStats,
  type PlayStateView,
  type ReplayStatsView,
} from '../api'
import { useReplayHistory } from '../composables/useReplayHistory'
import { groupSettleLines } from '../settlement'

const SEAT_NAMES = ['本家', '下家', '对家', '上家']

const { items, remove, clear, refresh } = useReplayHistory()
const selectedId = ref<string | null>(items.value[0]?.id ?? null)
const step = ref(0)
const frame = ref<PlayStateView | null>(null)
const stats = ref<ReplayStatsView | null>(null)
const revealAll = ref(true)
const playing = ref(false)
const loading = ref(false)
const error = ref<string | null>(null)
let timer: number | null = null

const settleGroups = computed(() => groupSettleLines(frame.value?.settlement?.lines ?? []))
const selected = computed(() => items.value.find((x) => x.id === selectedId.value) ?? null)
const totalSteps = computed(() => selected.value?.record.actions.length ?? 0)
const stepLabel = computed(() => `${step.value} / ${totalSteps.value}`)

function stopPlay() {
  playing.value = false
  if (timer !== null) {
    window.clearInterval(timer)
    timer = null
  }
}

function togglePlay() {
  if (!selected.value) return
  if (playing.value) {
    stopPlay()
    return
  }
  if (step.value >= totalSteps.value) step.value = 0
  playing.value = true
  timer = window.setInterval(() => {
    if (step.value >= totalSteps.value) {
      stopPlay()
      return
    }
    step.value += 1
  }, 650)
}

function go(delta: number) {
  if (!selected.value) return
  stopPlay()
  step.value = Math.max(0, Math.min(totalSteps.value, step.value + delta))
}

function select(id: string) {
  if (selectedId.value === id) return
  stopPlay()
  selectedId.value = id
  step.value = 0
}

async function loadStats() {
  if (!items.value.length) {
    stats.value = null
    return
  }
  try {
    stats.value = await replayStats(items.value.map((x) => x.record))
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

async function loadFrame() {
  const cur = selected.value
  if (!cur) {
    frame.value = null
    return
  }
  loading.value = true
  error.value = null
  try {
    frame.value = await replayAt(cur.record, step.value, revealAll.value)
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
    frame.value = null
  } finally {
    loading.value = false
  }
}

function removeCurrent(id: string) {
  const wasSelected = selectedId.value === id
  stopPlay()
  remove(id)
  if (wasSelected) {
    selectedId.value = items.value[0]?.id ?? null
    step.value = 0
  }
  void loadStats()
  void loadFrame()
}

function clearAll() {
  stopPlay()
  clear()
  selectedId.value = null
  step.value = 0
  stats.value = null
  frame.value = null
}

function onKeydown(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey || e.altKey) return
  const t = e.target as HTMLElement | null
  if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return
  if (!selected.value) return
  if (e.key === 'ArrowLeft') {
    e.preventDefault()
    go(-1)
  } else if (e.key === 'ArrowRight') {
    e.preventDefault()
    go(1)
  } else if (e.key === ' ') {
    e.preventDefault()
    togglePlay()
  }
}

watch([selectedId, step, revealAll], loadFrame)
watch(
  () => items.value.length,
  () => {
    if (!selected.value) selectedId.value = items.value[0]?.id ?? null
    void loadStats()
  },
)

function fmtTime(ts: number): string {
  const d = new Date(ts)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getMonth() + 1}/${d.getDate()} ${pad(d.getHours())}:${pad(d.getMinutes())}`
}

function seatName(seat: number | null): string {
  return seat === null ? '—' : (SEAT_NAMES[seat] ?? `座位${seat}`)
}

function signed(n: number): string {
  return n > 0 ? `+${n}` : String(n)
}

onMounted(async () => {
  window.addEventListener('keydown', onKeydown)
  refresh()
  if (!selectedId.value && items.value.length) selectedId.value = items.value[0].id
  await Promise.all([loadStats(), loadFrame()])
})

onBeforeUnmount(() => {
  stopPlay()
  window.removeEventListener('keydown', onKeydown)
})
</script>

<template>
  <div class="replay">
    <header class="replay-head">
      <div>
        <p class="eyebrow">牌谱 · 复盘 · 成长统计</p>
        <h2>复盘与统计面板</h2>
      </div>
      <p class="muted">
        每局对局演练结束自动保存牌谱（本机最多 30 局）；可逐步回看、显示四家手牌并查看长期统计。
      </p>
    </header>

    <section v-if="stats && stats.games > 0" class="stat-grid">
      <div class="stat-card">
        <span class="stat-label">已复盘对局</span>
        <b class="stat-value">{{ stats.games }}</b>
      </div>
      <div class="stat-card">
        <span class="stat-label">和牌率</span>
        <b class="stat-value">{{ stats.winRatePct.toFixed(1) }}%</b>
        <span class="stat-sub">自摸 {{ stats.selfDraws }} · 点胡 {{ stats.discardWins }}</span>
      </div>
      <div class="stat-card">
        <span class="stat-label">放炮</span>
        <b class="stat-value">{{ stats.dealIns }} 次</b>
        <span class="stat-sub">流局 {{ stats.draws }} 局</span>
      </div>
      <div class="stat-card">
        <span class="stat-label">场均净分</span>
        <b class="stat-value" :class="stats.avgNet >= 0 ? 'pos' : 'neg'">
          {{ stats.avgNet >= 0 ? '+' : '' }}{{ stats.avgNet.toFixed(2) }}
        </b>
        <span class="stat-sub">最好 {{ signed(stats.bestNet) }} · 最差 {{ signed(stats.worstNet) }}</span>
      </div>
      <div class="stat-card">
        <span class="stat-label">和牌平均番数</span>
        <b class="stat-value">{{ stats.wins > 0 ? stats.avgWinFan.toFixed(1) : '—' }}</b>
        <span class="stat-sub">累计净分 {{ signed(stats.totalNet) }}</span>
      </div>
    </section>

    <p v-if="error" class="error">{{ error }}</p>

    <div v-if="!items.length" class="empty">
      还没有保存的牌谱：去「对局演练」打完一局，结束后会自动出现在这里。
    </div>

    <div v-else class="replay-grid">
      <aside class="replay-list">
        <div class="list-head">
          <b>历史牌谱</b>
          <button type="button" class="link-btn" @click="clearAll">清空</button>
        </div>
        <button
          v-for="item in items"
          :key="item.id"
          type="button"
          class="list-item"
          :class="{ 'list-item--active': item.id === selectedId }"
          @click="select(item.id)"
        >
          <div class="list-item-top">
            <b>{{ item.outcomeText }}</b>
            <span class="net" :class="item.net >= 0 ? 'pos' : 'neg'">{{ signed(item.net) }}</span>
          </div>
          <div class="list-item-sub">
            <span>种子 {{ item.record.seed }}</span>
            <span v-if="item.fanTotal !== null">{{ item.fanTotal }} 番</span>
            <span>{{ item.record.actions.length }} 步</span>
            <span>{{ fmtTime(item.savedAt) }}</span>
          </div>
          <span class="list-remove" role="button" title="删除这局牌谱" @click.stop="removeCurrent(item.id)">×</span>
        </button>
      </aside>

      <main v-if="selected" class="replay-main">
        <div class="controls">
          <button type="button" class="ctl" :disabled="step <= 0" title="上一步（←）" @click="go(-1)">◀</button>
          <button type="button" class="ctl ctl--primary" title="播放 / 暂停（空格）" @click="togglePlay">
            {{ playing ? '暂停' : '播放' }}
          </button>
          <button
            type="button"
            class="ctl"
            :disabled="step >= totalSteps"
            title="下一步（→）"
            @click="go(1)"
          >▶</button>
          <input
            v-model.number="step"
            class="slider"
            type="range"
            min="0"
            :max="totalSteps"
            step="1"
            aria-label="回放步数"
          />
          <span class="step-label">第 {{ stepLabel }} 步</span>
          <label class="toggle-inline">
            <input v-model="revealAll" type="checkbox" />
            <span>显示四家手牌</span>
          </label>
        </div>

        <p class="frame-hint muted">
          种子 {{ selected.record.seed }} · 共 {{ totalSteps }} 步
          <template v-if="loading"> · 载入中…</template>
        </p>

        <ReplayBoard v-if="frame" :frame="frame" />

        <section v-if="frame?.settlement" class="settle-card">
          <header class="settle-head">
            <div>
              <p class="eyebrow">本局结算</p>
              <h3>
                {{ frame.settlement.outcomeText }}
                <template v-if="frame.settlement.winner !== null">
                  · {{ seatName(frame.settlement.winner) }}和牌
                </template>
              </h3>
              <p v-if="frame.settlement.winTile" class="muted">
                和牌张：{{ frame.settlement.winTile.label }}
              </p>
            </div>
            <div class="net-grid">
              <div
                v-for="(n, i) in frame.settlement.net"
                :key="i"
                class="net-cell"
                :class="{ pos: n > 0, neg: n < 0 }"
              >
                <span class="net-name">{{ SEAT_NAMES[i] }}</span>
                <b>{{ signed(n) }}</b>
              </div>
            </div>
          </header>
          <div v-if="frame.settlement.fanSheet" class="fan-lines">
            <div v-for="l in frame.settlement.fanSheet.lines" :key="l.id" class="fan-line">
              <span>{{ l.label }}</span>
              <b>+{{ l.value }} 番</b>
            </div>
          </div>
          <div v-if="settleGroups.length" class="settle-lines">
            <div
              v-for="g in settleGroups"
              :key="g.key"
              class="settle-line"
              :class="{ 'settle-line--mine': g.involvesSelf }"
            >
              <span class="settle-kind">{{ g.kindLabel }}</span>
              <span class="settle-label">{{ g.label }}</span>
              <span v-if="g.payers.length" class="settle-transfer">
                <template v-if="g.payers.length === 1">
                  {{ seatName(g.payers[0]) }} → {{ seatName(g.to) }} · {{ g.totalAmount }} 分
                </template>
                <template v-else>
                  {{ g.payers.map(seatName).join('、') }} → {{ seatName(g.to) }} · 各付
                  {{ g.perAmount }} 分（共 {{ g.totalAmount }} 分）
                </template>
              </span>
              <span v-if="g.detail" class="muted">{{ g.detail }}</span>
            </div>
          </div>
        </section>
        <p v-else-if="step === totalSteps && frame" class="muted">
          已经是最后一步：本局没有结算信息（牌谱可能未打完）。
        </p>
      </main>
    </div>
  </div>
</template>

<style scoped>
.replay {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.replay-head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.replay-head h2 {
  margin: 2px 0 0;
  font-size: 22px;
}

.eyebrow {
  margin: 0;
  font-size: 11.5px;
  letter-spacing: 0.08em;
  color: var(--gold);
  font-weight: 700;
}

.stat-grid {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 10px;
}

.stat-card {
  padding: 12px 14px;
  border-radius: 14px;
  background: var(--card);
  border: 1px solid var(--card-border);
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.stat-label {
  font-size: 11.5px;
  color: var(--ink-dim);
}

.stat-value {
  font-size: 20px;
  line-height: 1.15;
}

.stat-sub {
  font-size: 11px;
  color: var(--ink-faint);
}

.pos {
  color: #1f7a45;
}

.neg {
  color: #a32626;
}

.replay-grid {
  display: grid;
  grid-template-columns: 280px minmax(0, 1fr);
  gap: 14px;
  align-items: start;
}

.replay-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px;
  border-radius: 16px;
  background: var(--card);
  border: 1px solid var(--card-border);
  max-height: calc(100vh - 240px);
  overflow-y: auto;
}

.list-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 13px;
}

.link-btn {
  border: 0;
  background: transparent;
  color: var(--ink-dim);
  font-size: 12px;
  cursor: pointer;
  text-decoration: underline;
}

.list-item {
  position: relative;
  text-align: left;
  padding: 9px 10px;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card-soft);
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.list-item--active {
  border-color: var(--gold-border);
  background: var(--gold-bg);
}

.list-item-top {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 13px;
  gap: 8px;
}

.list-item-sub {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 11px;
  color: var(--ink-dim);
}

.list-remove {
  position: absolute;
  right: 4px;
  bottom: 4px;
  width: 20px;
  height: 20px;
  display: grid;
  place-items: center;
  border-radius: 6px;
  font-size: 15px;
  color: var(--ink-faint);
  cursor: pointer;
}

.list-remove:hover {
  background: var(--danger-bg);
  color: var(--danger);
}

.replay-main {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
}

.controls {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 10px 12px;
  border-radius: 14px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.ctl {
  padding: 6px 12px;
  border-radius: 9px;
  border: 1px solid var(--card-border);
  background: var(--card-soft);
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  color: var(--ink);
}

.ctl:disabled {
  opacity: 0.45;
  cursor: default;
}

.ctl--primary {
  border-color: var(--gold-border);
  background: linear-gradient(180deg, #f0d28c, #c99b47);
  color: #2c1d04;
}

.slider {
  flex: 1;
  min-width: 140px;
  accent-color: var(--gold);
}

.step-label {
  font-size: 12px;
  font-weight: 700;
  color: var(--ink-dim);
  white-space: nowrap;
}

.toggle-inline {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--ink-dim);
  cursor: pointer;
}

.toggle-inline input {
  accent-color: var(--gold);
}

.frame-hint {
  margin: 0;
}

.settle-card {
  padding: 14px 16px;
  border-radius: 16px;
  background: var(--card);
  border: 1px solid var(--gold-border);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.settle-head {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  align-items: flex-start;
}

.settle-head h3 {
  margin: 2px 0;
  font-size: 17px;
}

.net-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(54px, 1fr));
  gap: 6px;
}

.net-cell {
  padding: 6px 8px;
  border-radius: 10px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  display: flex;
  flex-direction: column;
  align-items: center;
  font-size: 11.5px;
}

.net-name {
  color: var(--ink-dim);
  font-size: 10.5px;
}

.fan-lines,
.settle-lines {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.fan-line {
  display: flex;
  justify-content: space-between;
  font-size: 12.5px;
}

.settle-line {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 10px;
  align-items: baseline;
  font-size: 12px;
  padding: 5px 8px;
  border-radius: 8px;
  border: 1px solid transparent;
}

.settle-line--mine {
  border-color: var(--gold-border);
  background: var(--gold-bg);
}

.settle-transfer {
  color: var(--ink-dim);
}

.settle-kind {
  font-size: 10.5px;
  font-weight: 700;
  padding: 1px 6px;
  border-radius: 6px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  color: var(--ink-dim);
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

.empty {
  display: grid;
  place-items: center;
  min-height: 300px;
  color: var(--ink-dim);
  border: 1px dashed var(--card-border);
  border-radius: 18px;
  padding: 20px;
  text-align: center;
}

@media (max-width: 1120px) {
  .stat-grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .replay-grid {
    grid-template-columns: 1fr;
  }
  .replay-list {
    max-height: 220px;
  }
}

@media (max-width: 720px) {
  .stat-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  /* 手机上先看回放棋盘，历史牌谱列表放到后面 */
  .replay-grid {
    display: flex;
    flex-direction: column;
  }
  .replay-main {
    order: 1;
  }
  .replay-list {
    order: 2;
    max-height: 200px;
  }
}
</style>
