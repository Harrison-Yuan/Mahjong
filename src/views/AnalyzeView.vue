<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import AnalysisPanel from '../components/analyze/AnalysisPanel.vue'
import TileBoard from '../components/analyze/TileBoard.vue'
import {
  analyzeHand,
  currentTable,
  newRound,
  type HandAnalysis,
  type TableView,
} from '../api'
import { ensureRulesets, selectedRulesetId } from '../composables/useRuleset'

const SEAT_NAMES = ['本家', '下家', '对家', '上家']

const table = ref<TableView | null>(null)
const analysis = ref<HandAnalysis | null>(null)
const showOthers = ref(true)
const loading = ref(false)
const error = ref<string | null>(null)

const seatName = (seat: number) => SEAT_NAMES[seat] ?? `座位 ${seat}`
const totalTiles = computed(() =>
  table.value ? table.value.players.reduce((n, p) => n + p.hand.length, 0) : 0,
)

async function loadAnalysis() {
  try {
    analysis.value = await analyzeHand()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
    analysis.value = null
  }
}

async function onNewRound() {
  if (loading.value) return
  loading.value = true
  error.value = null
  try {
    await ensureRulesets().catch(() => {})
    table.value = await newRound(null, selectedRulesetId.value || null)
    await loadAnalysis()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

function onKeydown(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey || e.altKey) return
  const t = e.target as HTMLElement | null
  if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return
  if (e.key === 'n' || e.key === 'N') {
    e.preventDefault()
    void onNewRound()
  } else if (e.key === 'o' || e.key === 'O') {
    showOthers.value = !showOthers.value
  }
}

onMounted(async () => {
  window.addEventListener('keydown', onKeydown)
  try {
    const existing = await currentTable()
    if (existing) {
      table.value = existing
      await loadAnalysis()
    } else {
      await onNewRound()
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
})

onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))

/** 顶栏切换规则预设：单局分析立刻按新预设重新发牌并分析 */
watch(selectedRulesetId, (next, prev) => {
  if (next && next !== prev) void onNewRound()
})
</script>

<template>
  <div class="analyze">
    <header class="analyze-head">
      <div class="meta">
        <template v-if="table">
          <span class="chip chip--seed">种子 <b>{{ table.seed }}</b></span>
          <span class="chip">庄家 <b>{{ seatName(table.dealer) }}</b></span>
          <span class="chip">手牌共 <b>{{ totalTiles }}</b> 张</span>
          <span class="chip chip--rule">{{ table.rulesetName }}</span>
        </template>
      </div>
      <div class="analyze-actions">
        <label class="toggle" title="快捷键 O：显示 / 隐藏其他三家手牌">
          <input v-model="showOthers" type="checkbox" />
          <span>显示其他三家</span>
        </label>
        <button class="btn" type="button" :disabled="loading" title="快捷键 N" @click="onNewRound">
          {{ loading ? '发牌中…' : '随机发牌' }} <kbd class="btn-kbd">N</kbd>
        </button>
      </div>
    </header>

    <p class="analyze-note">
      单局分析：只发一副牌、不推进对局，用来快速看懂这手牌的结构、进张、番型潜力与打牌建议。
    </p>

    <p v-if="error" class="error">出错了：{{ error }}</p>

    <div v-if="table" class="workspace">
      <TileBoard :table="table" :show-others="showOthers" />
      <AnalysisPanel v-if="analysis" class="analysis-col" :analysis="analysis" />
    </div>
    <div v-else class="empty">正在准备牌局…</div>
  </div>
</template>

<style scoped>
.analyze {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.analyze-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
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
  border-color: var(--gold-border);
  color: var(--gold);
}

.analyze-actions {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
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
  accent-color: var(--gold);
  width: 15px;
  height: 15px;
}

.btn {
  padding: 10px 22px;
  border-radius: 12px;
  border: 1px solid var(--gold-border);
  background: linear-gradient(180deg, #f1d494, #cb9c4a);
  color: #2c1d04;
  font-size: 14.5px;
  font-weight: 700;
  letter-spacing: 0.05em;
  cursor: pointer;
  box-shadow: 0 3px 10px rgba(120, 90, 40, 0.2);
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

.btn-kbd {
  display: inline-block;
  margin-left: 4px;
  font-family: inherit;
  font-size: 10.5px;
  font-weight: 700;
  line-height: 1;
  padding: 2px 5px;
  border-radius: 5px;
  border: 1px solid rgba(120, 90, 40, 0.22);
  border-bottom-width: 2px;
  background: rgba(255, 255, 255, 0.55);
  color: #4a3510;
  white-space: nowrap;
}

.analyze-note {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.6;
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

.workspace {
  display: grid;
  grid-template-columns: minmax(0, 1.65fr) minmax(320px, 1fr);
  gap: 14px;
  align-items: start;
}

.empty {
  display: grid;
  place-items: center;
  min-height: 480px;
  color: var(--ink-dim);
  border: 1px dashed var(--card-border);
  border-radius: 20px;
}

/* 分析栏吸顶：换牌时结论始终在眼前 */
.analysis-col {
  position: sticky;
  top: 14px;
  max-height: calc(100vh - 190px);
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
}

@media (max-width: 1120px) {
  .workspace {
    grid-template-columns: minmax(0, 1fr);
  }
  .analysis-col {
    position: static;
    max-height: none;
    overflow: visible;
  }
}

@media (max-width: 720px) {
  .analyze {
    padding-bottom: 88px;
  }
  .analyze-head {
    gap: 8px;
  }
  .analyze-actions {
    width: 100%;
    justify-content: space-between;
    gap: 8px;
  }
  .chip--seed {
    display: none;
  }
  .chip {
    font-size: 11.5px;
    padding: 4px 9px;
  }
  .toggle {
    font-size: 12.5px;
  }
  .toggle input {
    width: 18px;
    height: 18px;
  }
  .btn {
    padding: 9px 16px;
    font-size: 13.5px;
  }
  .btn-kbd {
    display: none;
  }
}
</style>
