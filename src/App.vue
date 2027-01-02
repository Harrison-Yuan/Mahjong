<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import AppKeysModal from './components/common/AppKeysModal.vue'
import DrillView from './views/DrillView.vue'
import LearnView from './views/LearnView.vue'
import PlayView from './views/PlayView.vue'
import RankView from './views/RankView.vue'
import ReplayView from './views/ReplayView.vue'
import type { DrillKindKey } from './api'
import { useDrillProgress } from './composables/useDrillProgress'
import { RANK_DRILL_KINDS, rankShortName, useRank } from './composables/useRank'
import {
  availableRulesets,
  ensureRulesets,
  selectedRuleset,
  selectedRulesetId,
  setRuleset,
} from './composables/useRuleset'

type Mode = 'learn' | 'drill' | 'play' | 'replay' | 'rank'

const MODES: Mode[] = ['learn', 'drill', 'play', 'replay', 'rank']
const MODE_NAMES: Record<Mode, string> = {
  learn: '系统教学',
  drill: '专项练习',
  play: '对局演练',
  replay: '复盘与统计',
  rank: '成长天梯',
}
const MODE_SHORT: Record<Mode, string> = {
  learn: '教学',
  drill: '练习',
  play: '对局',
  replay: '复盘',
  rank: '天梯',
}
const MODE_KEYS = ['1', '2', '3', '4', '5']

const mode = ref<Mode>('learn')
const showKeys = ref(false)
const drillKind = ref<DrillKindKey>('shanten')

/** 顶栏段位 chip：做题记录由练习页自己那份实例写入，换页时重建一份读最新 */
const progress = shallowRef(useDrillProgress(RANK_DRILL_KINDS))
const rank = useRank({
  stats: () => progress.value.stats,
  isMastered: (k) => progress.value.isMastered(k),
})
const brandSub = computed(() =>
  selectedRuleset.value
    ? `${selectedRuleset.value.name} · 系统学习与实战训练`
    : '系统学习与实战训练',
)

function onRulesChange(e: Event) {
  setRuleset((e.target as HTMLSelectElement).value)
}

const chipName = computed(() => rankShortName(rank.rank.value.name))
const chipPct = computed(() => Math.round(rank.metRatio.value * 100))
const chipTitle = computed(
  () => `当前段位：${rank.rank.value.name}\n距下一级达成 ${chipPct.value}%｜点击看完整天梯`,
)

function openDrill(kind: DrillKindKey = 'shanten') {
  drillKind.value = kind
  mode.value = 'drill'
}

watch(mode, () => {
  progress.value = useDrillProgress(RANK_DRILL_KINDS)
  // 牌谱集合没变化时只会重算判据，不会再发一次 IPC
  void rank.refresh()
})

onMounted(() => {
  window.addEventListener('keydown', onGlobalKey)
  void rank.refresh()
  void ensureRulesets().catch(() => {})
})

onBeforeUnmount(() => window.removeEventListener('keydown', onGlobalKey))

// 桌面端全局键位：Alt+1..5 切模式、? 看快捷键、当前模式内的动作键由各自的视图组件处理
function onGlobalKey(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey) return
  const t = e.target as HTMLElement | null
  if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return

  if (e.altKey) {
    const idx = MODE_KEYS.indexOf(e.key)
    if (idx >= 0) {
      e.preventDefault()
      mode.value = MODES[idx]
    }
    return
  }
  if (e.key === 'Escape') {
    showKeys.value = false
    return
  }
  if (e.key === '?' || (e.shiftKey && e.key === '/')) {
    e.preventDefault()
    showKeys.value = !showKeys.value
  }
}
</script>

<template>
  <div class="app">
    <header class="topbar">
      <div class="brand">
        <span class="logo" aria-hidden="true">麻</span>
        <div>
          <h1>巅峰麻将</h1>
          <p>{{ brandSub }}</p>
        </div>
      </div>
      <div class="actions">
        <label
          v-if="availableRulesets.length"
          class="rules-pick"
          :title="selectedRuleset?.summary ?? '切换规则预设'"
        >
          <span class="rules-pick-label">规则</span>
          <select :value="selectedRulesetId" aria-label="规则预设" @change="onRulesChange">
            <option v-for="r in availableRulesets" :key="r.id" :value="r.id">
              {{ r.name }}
            </option>
          </select>
        </label>
        <button
          type="button"
          class="rank-chip"
          :title="chipTitle"
          @click="mode = 'rank'"
        >
          <span class="rank-chip-name">{{ chipName }}</span>
          <span class="rank-chip-pct">{{ chipPct }}%</span>
        </button>
        <nav class="mode-tabs" aria-label="模式切换">
          <button
            v-for="(m, i) in MODES"
            :key="m"
            type="button"
            class="mode-tab"
            :class="{ 'mode-tab--active': mode === m }"
            :title="`Alt+${i + 1} 切换到${MODE_NAMES[m]}`"
            @click="mode = m"
          >
            <span class="tab-full">{{ MODE_NAMES[m] }}</span><span class="tab-short">{{ MODE_SHORT[m] }}</span>
            <kbd class="tab-kbd">Alt {{ i + 1 }}</kbd>
          </button>
        </nav>
        <button
          type="button"
          class="keys-entry"
          title="查看全部快捷键"
          @click="showKeys = !showKeys"
        >
          ⌨ 快捷键
        </button>
      </div>
    </header>

    <AppKeysModal :open="showKeys" @close="showKeys = false" />

    <main class="stage">
      <template v-if="mode === 'learn'">
        <LearnView @practice="openDrill" />
      </template>
      <template v-else-if="mode === 'drill'">
        <DrillView :initial-kind="drillKind" @goto="mode = $event" />
      </template>
      <template v-else-if="mode === 'play'">
        <PlayView />
      </template>
      <template v-else-if="mode === 'replay'">
        <ReplayView />
      </template>
      <template v-else>
        <RankView @goto="openDrill" />
      </template>
    </main>

    <footer class="foot">
      <span>M2 · 系统教学 / 专项练习 / 对局演练（含单局分析） / 复盘统计 / 成长天梯（段位判据全在本机）</span>
      <span class="dot">·</span>
      <span>引擎 mahjong-core（Rust）</span>
      <span class="dot">·</span>
      <span>数据全部本地计算，仅用于学习训练</span>
    </footer>
  </div>
</template>

<style scoped>
.app {
  width: 100%;
  max-width: 1440px;
  margin: 0 auto;
  padding: calc(18px + var(--safe-top)) calc(24px + var(--safe-right)) calc(22px + var(--safe-bottom))
    calc(24px + var(--safe-left));
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 100vh;
  min-height: 100dvh;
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
    inset 0 0 0 1px rgba(255, 255, 255, 0.45),
    0 3px 10px rgba(120, 90, 40, 0.22);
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
  flex-wrap: wrap;
}

.mode-tabs {
  display: inline-flex;
  padding: 3px;
  border-radius: 12px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  gap: 3px;
}

.mode-tab {
  padding: 7px 14px;
  border-radius: 9px;
  border: 0;
  background: transparent;
  color: var(--ink-dim);
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  transition:
    background 0.15s ease,
    color 0.15s ease;
}

.mode-tab:hover {
  color: var(--ink);
}

.mode-tab--active {
  background: linear-gradient(180deg, #f0d28c, #c99b47);
  color: #2c1d04;
}

/* 常驻段位 chip：跟着顶栏胶囊风格，窄屏收成小徽章 */
/* 规则预设选择器：预设清单来自引擎 data/rules/*.toml，前端只负责展示与持久化 */
.rules-pick {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 8px 4px 11px;
  border-radius: 999px;
  border: 1px solid var(--card-border);
  background: var(--card);
  font-size: 12.5px;
  color: var(--ink-dim);
}

.rules-pick-label {
  font-weight: 700;
  letter-spacing: 0.04em;
}

.rules-pick select {
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-weight: 600;
  padding: 3px 2px;
  cursor: pointer;
  max-width: 190px;
}

.rules-pick select:focus-visible {
  outline: 2px solid var(--gold-border);
  outline-offset: 2px;
  border-radius: 6px;
}

.rank-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 220px;
  padding: 6px 12px;
  border-radius: 999px;
  border: 1px solid var(--gold-border);
  background: var(--gold-bg);
  color: var(--gold);
  font-size: 12.5px;
  font-weight: 700;
  letter-spacing: 0.02em;
  cursor: pointer;
  transition:
    border-color 0.15s ease,
    background 0.15s ease;
}

.rank-chip:hover {
  border-color: var(--gold);
  background: #f3e2c4;
}

.rank-chip-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.rank-chip-pct {
  flex: none;
  padding-left: 6px;
  border-left: 1px solid var(--gold-border);
  color: var(--ink-dim);
  font-variant-numeric: tabular-nums;
}

.tab-short {
  display: none;
}

.stage {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.foot {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 8px;
  font-size: 12px;
  color: var(--ink-faint);
  letter-spacing: 0.04em;
}

.dot {
  opacity: 0.6;
}

/* ---------- 桌面端键盘流 ---------- */
kbd {
  font-family: inherit;
  font-size: 10.5px;
  font-weight: 700;
  line-height: 1;
  padding: 2px 5px;
  border-radius: 5px;
  border: 1px solid var(--card-border);
  border-bottom-width: 2px;
  background: var(--card);
  color: var(--ink-dim);
  white-space: nowrap;
}

.mode-tab {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.tab-kbd,
.keys-entry {
  display: none;
}

@media (min-width: 1121px) {
  .tab-kbd {
    display: inline-block;
    background: rgba(255, 255, 255, 0.5);
    border-color: rgba(120, 90, 40, 0.18);
  }

  .mode-tab--active .tab-kbd {
    background: rgba(255, 255, 255, 0.6);
    color: #4a3510;
  }

  .keys-entry {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 8px 12px;
    border-radius: 10px;
    border: 1px solid var(--card-border);
    background: var(--card);
    color: var(--ink-dim);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .keys-entry:hover {
    border-color: var(--gold-border);
    color: var(--gold);
  }
}

/* 桌面矮窗口（常见 768p 笔记本等）：压缩外框和顶栏，避免正文被挤出首屏 */
@media (min-width: 721px) and (max-height: 820px) {
  .app {
    padding: calc(12px + var(--safe-top)) calc(18px + var(--safe-right))
      calc(14px + var(--safe-bottom)) calc(18px + var(--safe-left));
    gap: 8px;
  }

  .topbar {
    gap: 10px;
  }

  .logo {
    width: 38px;
    height: 38px;
    border-radius: 10px;
    font-size: 21px;
  }

  .brand p {
    display: none;
  }

  .brand h1 {
    font-size: 17px;
  }

  .mode-tab {
    padding: 7px 12px;
    font-size: 12.5px;
  }

  .foot {
    margin-top: 4px;
  }
}

/* 手机：模式切换固定在底部，正文让出底部安全区，其余单列排布 */
@media (max-width: 720px) {
  .app {
    padding: calc(10px + var(--safe-top)) calc(10px + var(--safe-right))
      calc(76px + var(--safe-bottom)) calc(10px + var(--safe-left));
    gap: 10px;
  }

  .topbar {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }

  .logo {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    font-size: 20px;
  }

  .brand h1 {
    font-size: 15px;
  }

  .brand p {
    display: none;
  }

  .tab-short {
    display: inline;
  }

  .tab-full {
    display: none;
  }

  .actions {
    width: 100%;
    justify-content: space-between;
    gap: 8px;
  }

  .foot {
    display: none;
  }

  .mode-tabs {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 40;
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 2px;
    padding: 6px calc(6px + var(--safe-right)) calc(6px + var(--safe-bottom))
      calc(6px + var(--safe-left));
    border-radius: 0;
    border: 0;
    border-top: 1px solid var(--card-border);
    background: rgba(253, 250, 242, 0.96);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    box-shadow: 0 -4px 16px rgba(92, 74, 40, 0.12);
  }

  .mode-tab {
    padding: 9px 2px;
    border-radius: 8px;
    font-size: clamp(10.5px, 2.9vw, 12.5px);
    white-space: nowrap;
  }

  .mode-tab:active {
    filter: brightness(0.96);
  }

  .rules-pick {
    padding: 3px 6px 3px 9px;
    font-size: 11.5px;
    max-width: 160px;
  }

  .rules-pick select {
    max-width: 118px;
  }

  .rank-chip {
    padding: 4px 9px;
    gap: 5px;
    font-size: 11.5px;
    max-width: none;
  }

  .rank-chip-pct {
    padding-left: 5px;
  }
}

/* 手机横屏：放在移动端样式之后覆盖，压缩外框和顶部栏高度 */
@media (orientation: landscape) and (max-height: 600px) {
  .app {
    padding: 8px calc(12px + var(--safe-right)) 10px calc(12px + var(--safe-left));
    gap: 8px;
  }

  .topbar {
    gap: 8px;
  }

  .logo {
    width: 34px;
    height: 34px;
    border-radius: 9px;
    font-size: 19px;
  }

  .brand p {
    display: none;
  }

  .brand h1 {
    font-size: 15px;
  }

  .mode-tabs {
    gap: 4px;
  }

  .mode-tab {
    padding: 7px 11px;
    font-size: 12px;
  }

  .foot {
    display: none;
  }
}
</style>
