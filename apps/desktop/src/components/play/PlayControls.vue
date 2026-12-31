<script setup lang="ts">
import type { ActionOption, ActionPayload, CoachAdviceView } from '../../api'

defineProps<{
  lastEval: { ok: boolean; text: string } | null
  coachEnabled: boolean
  coach: CoachAdviceView | null
  humanTurn: boolean
  coachMiniAction: string
  coachMiniMetrics: string
  coachMiniReason: string
  tingOptions: ActionOption[]
  tingMode: boolean
  specialActions: ActionOption[]
  discardOptions: ActionOption[]
  selectedOptions: ActionOption[]
  loading: boolean
}>()

const emit = defineEmits<{
  (e: 'runAction', action: ActionPayload): void
  (e: 'openCoach', tab: 'coach' | 'read' | 'memory'): void
  (e: 'update:tingMode', value: boolean): void
}>()

function actionButtonClass(type: string): string {
  if (type === 'win') return 'act-btn act-btn--win'
  if (type === 'pass') return 'act-btn act-btn--ghost'
  return 'act-btn act-btn--primary'
}
</script>

<template>
  <div class="play-controls">
    <p
      v-if="lastEval"
      class="last-eval last-eval--inline"
      :class="lastEval.ok ? 'last-eval--ok' : 'last-eval--bad'"
    >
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
      <button type="button" class="coach-mini-more" @click="emit('openCoach', 'coach')">详细</button>
    </section>

    <div v-if="humanTurn && tingOptions.length" class="ting-bar">
      <span class="ting-bar-label">首巡可报听</span>
      <button
        type="button"
        class="ting-opt"
        :class="{ 'ting-opt--on': !tingMode }"
        @click="emit('update:tingMode', false)"
      >
        正常出牌
      </button>
      <button
        type="button"
        class="ting-opt"
        :class="{ 'ting-opt--on': tingMode }"
        @click="emit('update:tingMode', true)"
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
          @click="emit('runAction', a.action)"
        >
          {{ a.label }}
        </button>
      </template>

      <template v-if="discardOptions.length === 1">
        <button
          type="button"
          class="act-btn act-btn--primary"
          :disabled="loading"
          @click="emit('runAction', discardOptions[0].action)"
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
          @click="emit('runAction', o.action)"
        >
          {{ o.label }}<kbd v-if="o.type !== 'declare_ting'" class="kbd">Enter</kbd>
        </button>
      </template>

      <span v-if="discardOptions.length > 1 && !selectedOptions.length" class="hint muted">
        点手牌抬起，再点一次打出（点其他牌切换）<span class="kbd-strip">（<kbd class="kbd">←</kbd> <kbd class="kbd">→</kbd> 移动 · <kbd class="kbd">Enter</kbd> 打出 · <kbd class="kbd">H</kbd> 交给教练）</span>
      </span>
    </div>
  </div>
</template>
