<script setup lang="ts">
import type { ActionOption, ActionPayload } from '../../api'

defineProps<{
  humanTurn: boolean
  loading: boolean
  tingOptions: ActionOption[]
  tingMode: boolean
  specialActions: ActionOption[]
  discardOptions: ActionOption[]
  selectedOptions: ActionOption[]
}>()

const emit = defineEmits<{
  (e: 'runAction', action: ActionPayload): void
  (e: 'update:tingMode', value: boolean): void
}>()

/** 动作分色：胡＝红金发光、碰杠＝墨玉、打出＝暖金、报听＝黛青、过＝素玻璃 */
const ACTION_CLASS: Record<string, string> = {
  win: 'act-btn act-btn--win',
  peng: 'act-btn act-btn--jade',
  gang_ming: 'act-btn act-btn--jade',
  gang_an: 'act-btn act-btn--jade',
  gang_bu: 'act-btn act-btn--jade',
  declare_ting: 'act-btn act-btn--ting',
  discard: 'act-btn act-btn--gold',
  pass: 'act-btn act-btn--ghost',
}

function actionButtonClass(type: string): string {
  return ACTION_CLASS[type] ?? 'act-btn act-btn--gold'
}
</script>

<template>
  <!-- 决策直接摆在手牌上方：碰 / 杠 / 胡 / 过、报听口径、打出确认，眼睛不用离开牌 -->
  <div v-if="humanTurn" class="hand-actions">
    <div v-if="tingOptions.length" class="ting-bar">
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

    <div v-if="specialActions.length" class="hand-actions-row">
      <button
        v-for="a in specialActions"
        :key="a.type + (a.tile?.index ?? '')"
        type="button"
        :class="actionButtonClass(a.type)"
        :disabled="loading"
        @click="emit('runAction', a.action)"
      >
        {{ a.label }}
      </button>
    </div>

    <div v-if="discardOptions.length || selectedOptions.length" class="hand-actions-row">
      <button
        v-if="discardOptions.length === 1"
        type="button"
        :class="actionButtonClass(discardOptions[0].type)"
        :disabled="loading"
        @click="emit('runAction', discardOptions[0].action)"
      >
        {{ discardOptions[0].label }}
      </button>

      <button
        v-for="o in selectedOptions"
        :key="o.type"
        type="button"
        :class="actionButtonClass(o.type)"
        :disabled="loading"
        @click="emit('runAction', o.action)"
      >
        {{ o.label }}<kbd v-if="o.type !== 'declare_ting'" class="kbd">Enter</kbd>
      </button>

      <span v-if="discardOptions.length > 1 && !selectedOptions.length" class="hint">
        点手牌抬起 · 再点一次打出<span class="kbd-strip">（<kbd class="kbd">←</kbd>
        <kbd class="kbd">→</kbd> 移牌 · <kbd class="kbd">Enter</kbd> 打出）</span>
      </span>
    </div>
  </div>
</template>
