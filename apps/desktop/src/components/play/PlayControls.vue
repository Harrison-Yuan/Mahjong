<script setup lang="ts">
import type { CoachAdviceView } from '../../api'

defineProps<{
  lastEval: { ok: boolean; text: string } | null
  coachEnabled: boolean
  coach: CoachAdviceView | null
  humanTurn: boolean
  coachMiniAction: string
  coachMiniMetrics: string
  coachMiniReason: string
}>()

const emit = defineEmits<{
  (e: 'openCoach', tab: 'coach' | 'read' | 'memory'): void
}>()
</script>

<template>
  <!-- 出牌 / 碰杠胡过 的决策按钮已移到手牌上方（PlayActionBar），这里只留评估与教练摘要 -->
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
  </div>
</template>
