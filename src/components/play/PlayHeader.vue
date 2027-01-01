<script setup lang="ts">
import type { PlayStateView } from '../../api'
import { seatName } from './playHelpers'

defineProps<{
  state: PlayStateView | null
  coachEnabled: boolean
  loading: boolean
  subView: 'play' | 'analyze'
}>()

const emit = defineEmits<{
  (e: 'update:subView', value: 'play' | 'analyze'): void
  (e: 'toggleCoach'): void
  (e: 'newGame'): void
}>()
</script>

<template>
  <nav class="play-subnav" aria-label="对局演练功能">
    <button
      type="button"
      class="subnav-btn"
      :class="{ 'subnav-btn--active': subView === 'play' }"
      @click="emit('update:subView', 'play')"
    >
      实战对局
    </button>
    <button
      type="button"
      class="subnav-btn"
      :class="{ 'subnav-btn--active': subView === 'analyze' }"
      @click="emit('update:subView', 'analyze')"
    >
      单局分析 · 随机发牌
    </button>
  </nav>

  <header class="play-head">
    <div v-if="state" class="meta-row">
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
        @click="emit('toggleCoach')"
      >
        教练提示：{{ coachEnabled ? '开' : '关' }}
      </button>
      <button class="btn" type="button" :disabled="loading" title="快捷键 R" @click="emit('newGame')">
        {{ loading ? '处理中…' : '重新开局' }}
      </button>
    </div>
  </header>
</template>
