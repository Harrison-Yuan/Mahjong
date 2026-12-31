<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import DrillView from './components/DrillView.vue'
import LearnView from './components/LearnView.vue'
import PlayView from './components/PlayView.vue'
import ReplayView from './components/ReplayView.vue'
import type { DrillKindKey } from './api'

type Mode = 'learn' | 'drill' | 'play' | 'replay'

const MODES: Mode[] = ['learn', 'drill', 'play', 'replay']
const MODE_NAMES: Record<Mode, string> = {
  learn: '系统教学',
  drill: '专项练习',
  play: '对局演练',
  replay: '复盘与统计',
}
const MODE_SHORT: Record<Mode, string> = {
  learn: '教学',
  drill: '练习',
  play: '对局',
  replay: '复盘',
}

const mode = ref<Mode>('learn')
const showKeys = ref(false)
const drillKind = ref<DrillKindKey>('shanten')

function openDrill(kind: DrillKindKey = 'shanten') {
  drillKind.value = kind
  mode.value = 'drill'
}

onMounted(() => {
  window.addEventListener('keydown', onGlobalKey)
})

onBeforeUnmount(() => window.removeEventListener('keydown', onGlobalKey))

// 桌面端全局键位：Alt+1..4 切模式、? 看快捷键、当前模式内的动作键由各自的视图组件处理
function onGlobalKey(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey) return
  const t = e.target as HTMLElement | null
  if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return

  if (e.altKey) {
    const idx = ['1', '2', '3', '4'].indexOf(e.key)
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
          <p>贵州捉鸡 · 系统学习与实战训练</p>
        </div>
      </div>
      <div class="actions">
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

    <div v-if="showKeys" class="keys-modal" role="dialog" aria-label="快捷键" @click.self="showKeys = false">
      <div class="keys-card">
        <header class="keys-head">
          <h3>键盘操作一览</h3>
          <button type="button" class="keys-close" aria-label="关闭" @click="showKeys = false">×</button>
        </header>
        <dl class="keys-list">
          <div class="keys-group">
            <dt>全局</dt>
            <dd><kbd>Alt</kbd><kbd>1</kbd>–<kbd>4</kbd> 切换教学 / 练习 / 对局 / 复盘</dd>
            <dd><kbd>?</kbd> 打开或收起本面板 · <kbd>Esc</kbd> 收起</dd>
          </div>
          <div class="keys-group">
            <dt>系统教学</dt>
            <dd><kbd>←</kbd><kbd>→</kbd> 上一章 / 下一章</dd>
          </div>
          <div class="keys-group">
            <dt>专项练习</dt>
            <dd><kbd>1</kbd>–<kbd>5</kbd> 选择答案 · <kbd>←</kbd><kbd>→</kbd> 在手牌间移动</dd>
            <dd><kbd>Enter</kbd> 打出选中牌 / 看下一题 · <kbd>N</kbd> 换一题</dd>
          </div>
          <div class="keys-group">
            <dt>对局演练</dt>
            <dd><kbd>←</kbd><kbd>→</kbd> 选牌 · <kbd>Enter</kbd> 执行（出牌 / 碰杠胡 / 再来一局）</dd>
            <dd><kbd>H</kbd> 直接采纳教练推荐 · <kbd>C</kbd> 教练提示开关 · <kbd>R</kbd> 重新开局</dd>
          </div>
          <div class="keys-group">
            <dt>单局分析（对局演练内）</dt>
            <dd><kbd>N</kbd> 换一副新牌 · <kbd>O</kbd> 显示 / 隐藏其他三家</dd>
          </div>
          <div class="keys-group">
            <dt>复盘与统计</dt>
            <dd><kbd>←</kbd><kbd>→</kbd> 上一步 / 下一步 · <kbd>空格</kbd> 播放或暂停</dd>
          </div>
        </dl>
      </div>
    </div>

    <main class="stage">
      <template v-if="mode === 'learn'">
        <LearnView @practice="openDrill" />
      </template>
      <template v-else-if="mode === 'drill'">
        <DrillView :initial-kind="drillKind" />
      </template>
      <template v-else-if="mode === 'play'">
        <PlayView />
      </template>
      <template v-else>
        <ReplayView />
      </template>
    </main>

    <footer class="foot">
      <span>M2 · 系统教学 / 专项练习 / 对局演练（含单局分析） / 复盘统计（捉鸡完整规则与结算）</span>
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

.keys-modal {
  position: fixed;
  inset: 0;
  z-index: 60;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(38, 32, 20, 0.42);
  backdrop-filter: blur(4px);
  -webkit-backdrop-filter: blur(4px);
}

.keys-card {
  width: min(560px, 100%);
  max-height: min(80vh, 620px);
  overflow-y: auto;
  padding: 18px 20px;
  border-radius: 18px;
  background: var(--card);
  border: 1px solid var(--gold-border);
  box-shadow: 0 18px 48px rgba(60, 45, 15, 0.28);
}

.keys-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}

.keys-head h3 {
  margin: 0;
  font-size: 17px;
}

.keys-close {
  border: 1px solid var(--card-border);
  background: var(--card-soft);
  color: var(--ink-dim);
  width: 28px;
  height: 28px;
  border-radius: 8px;
  font-size: 17px;
  line-height: 1;
  cursor: pointer;
}

.keys-list {
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.keys-group {
  display: grid;
  grid-template-columns: 104px minmax(0, 1fr);
  gap: 4px 10px;
  align-items: baseline;
}

.keys-group dt {
  font-size: 12.5px;
  font-weight: 700;
  color: var(--gold);
}

.keys-group dd {
  margin: 0;
  grid-column: 2;
  font-size: 12.5px;
  line-height: 1.9;
  color: var(--ink-dim);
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
    grid-template-columns: repeat(4, minmax(0, 1fr));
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
    font-size: clamp(11px, 3.2vw, 12.5px);
    white-space: nowrap;
  }

  .mode-tab:active {
    filter: brightness(0.96);
  }
}
</style>
