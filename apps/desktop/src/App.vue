<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import TileBoard from './components/TileBoard.vue'
import { currentTable, newRound, type TableView } from './api'

const SEAT_NAMES = ['本家', '下家', '对家', '上家']

const table = ref<TableView | null>(null)
const showOthers = ref(true)
const loading = ref(false)
const error = ref<string | null>(null)

const seatName = (seat: number) => SEAT_NAMES[seat] ?? `座位 ${seat}`
const totalTiles = computed(() => (table.value ? table.value.players.reduce((n, p) => n + p.hand.length, 0) : 0))

async function onNewRound() {
  if (loading.value) return
  loading.value = true
  error.value = null
  try {
    table.value = await newRound()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

onMounted(async () => {
  try {
    const existing = await currentTable()
    if (existing) {
      table.value = existing
    } else {
      await onNewRound()
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
})
</script>

<template>
  <div class="app">
    <header class="topbar">
      <div class="brand">
        <span class="logo" aria-hidden="true">麻</span>
        <div>
          <h1>麻将成长实验室</h1>
          <p>贵州捉鸡 · 随机牌局分析</p>
        </div>
      </div>
      <div class="actions">
        <label class="toggle">
          <input v-model="showOthers" type="checkbox" />
          <span>显示其他三家</span>
        </label>
        <button class="btn" type="button" :disabled="loading" @click="onNewRound">
          {{ loading ? '发牌中…' : '随机发牌' }}
        </button>
      </div>
    </header>

    <section v-if="table" class="meta">
      <span class="chip">种子 <b>{{ table.seed }}</b></span>
      <span class="chip">庄家 <b>{{ seatName(table.dealer) }}</b></span>
      <span class="chip">手牌共 <b>{{ totalTiles }}</b> 张</span>
      <span class="chip chip--rule">{{ table.rulesetName }}</span>
    </section>

    <p v-if="error" class="error">出错了：{{ error }}</p>

    <main class="stage">
      <TileBoard v-if="table" :table="table" :show-others="showOthers" />
      <div v-else class="empty">正在准备牌局…</div>
    </main>

    <footer class="foot">
      <span>M0 · 发牌与牌桌渲染</span>
      <span class="dot">·</span>
      <span>引擎 mahjong-core（Rust）</span>
      <span class="dot">·</span>
      <span>数据全部本地计算，仅用于学习训练</span>
    </footer>
  </div>
</template>

<style scoped>
.app {
  max-width: 1280px;
  margin: 0 auto;
  padding: 18px 24px 22px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 100vh;
}

.topbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
}

.brand {
  display: flex;
  align-items: center;
  gap: 12px;
}

.logo {
  width: 44px;
  height: 44px;
  border-radius: 12px;
  display: grid;
  place-items: center;
  font-family: 'Songti SC', 'Noto Serif SC', 'STSong', serif;
  font-size: 24px;
  font-weight: 700;
  color: #2a1c05;
  background: linear-gradient(160deg, #f2d795, #c89d4c);
  box-shadow:
    inset 0 0 0 1px rgba(255, 255, 255, 0.4),
    0 4px 14px rgba(0, 0, 0, 0.35);
}

.brand h1 {
  margin: 0;
  font-size: 21px;
  letter-spacing: 0.02em;
}

.brand p {
  margin: 2px 0 0;
  font-size: 12.5px;
  color: var(--ink-dim);
  letter-spacing: 0.05em;
}

.actions {
  display: flex;
  align-items: center;
  gap: 14px;
}

.toggle {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  font-size: 13px;
  color: var(--ink-dim);
  cursor: pointer;
  user-select: none;
}

.toggle input {
  accent-color: #d9b46a;
  width: 15px;
  height: 15px;
}

.btn {
  padding: 10px 22px;
  border-radius: 12px;
  border: 1px solid rgba(255, 240, 200, 0.55);
  background: linear-gradient(180deg, #f0d28c, #c99b47);
  color: #2c1d04;
  font-size: 14.5px;
  font-weight: 700;
  letter-spacing: 0.05em;
  cursor: pointer;
  box-shadow: 0 5px 16px rgba(0, 0, 0, 0.35);
  transition:
    transform 0.12s ease,
    filter 0.12s ease;
}

.btn:hover:not(:disabled) {
  filter: brightness(1.06);
  transform: translateY(-1px);
}

.btn:active:not(:disabled) {
  transform: translateY(0);
}

.btn:disabled {
  opacity: 0.6;
  cursor: default;
}

.meta {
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
  letter-spacing: 0.03em;
}

.chip b {
  color: var(--ink);
  font-weight: 600;
  margin-left: 2px;
}

.chip--rule {
  border-color: rgba(226, 189, 114, 0.35);
  color: var(--gold);
}

.error {
  margin: 0;
  padding: 10px 14px;
  border-radius: 10px;
  background: rgba(190, 60, 45, 0.18);
  border: 1px solid rgba(190, 60, 45, 0.45);
  font-size: 13px;
}

.stage {
  flex: 1;
  display: flex;
  flex-direction: column;
}

.stage > * {
  flex: 1;
}

.empty {
  display: grid;
  place-items: center;
  min-height: 480px;
  color: var(--ink-dim);
  border: 1px dashed var(--card-border);
  border-radius: 20px;
}

.foot {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 8px;
  font-size: 11.5px;
  color: rgba(234, 242, 236, 0.4);
  letter-spacing: 0.04em;
}

.dot {
  opacity: 0.6;
}
</style>
