<script setup lang="ts">
import { computed } from 'vue'
import type { DrillFeedbackView, DrillKindKey, DrillQuestionView } from '../../api'
import { selectedRulesetDetail } from '../../composables/useRuleset'
import TileFace from '../common/TileFace.vue'
import { SHANTEN_OPTIONS, WAIT_TILES, buildRouteOptions } from './meta'

const props = defineProps<{
  kind: DrillKindKey
  question: DrillQuestionView
  feedback: DrillFeedbackView | null
  answered: boolean
  loading: boolean
  selectedTile: number | null
  lastAnswer: number | null
  waitsSelected: number[]
}>()

const emit = defineEmits<{ (e: 'submit', value: number): void; (e: 'toggleWait', index: number): void }>()

/** 路线选项的番值读当前规则预设 */
const routeOptions = computed(() => buildRouteOptions(selectedRulesetDetail.value))
const shantenAnswer = computed(() => props.feedback?.shanten?.answerBucket ?? null)
const routeTarget = computed(() => props.feedback?.route?.target ?? null)
const routeChosen = computed(() => props.feedback?.route?.chosen ?? null)
const numericAnswer = computed(() => {
  if (props.kind === 'ukeire') return props.feedback?.ukeire?.answerTotal ?? null
  if (props.kind === 'fan') return props.feedback?.fan?.answerFan ?? null
  return null
})
const readAnswer = computed(() => props.feedback?.read?.answerIndex ?? null)
const readChosen = computed(() => props.feedback?.read?.chosenIndex ?? null)

const selectedWaitLabels = computed(() =>
  props.waitsSelected
    .slice()
    .sort((a, b) => a - b)
    .map((i) => {
      const t = WAIT_TILES[i]
      const suits: Record<string, string> = { wan: '万', tong: '筒', tiao: '条' }
      return `${t.rank}${suits[t.suit]}`
    })
    .join(' '),
)

function submitWaits() {
  if (!props.waitsSelected.length) return
  const mask = props.waitsSelected.reduce((acc, i) => acc | (1 << i), 0)
  emit('submit', mask >>> 0)
}
</script>

<template>
  <!-- 读牌题：三家公开信息（牌河 / 副露 / 是否报听 / 是否有豆） -->
  <div v-if="kind === 'read'" class="read-table">
    <div v-for="o in question.opponents" :key="o.seat" class="read-opp">
      <div class="read-opp-head">
        <b>{{ o.name }}</b>
        <span class="muted">暗手 {{ o.handCount }} 张</span>
        <span v-if="o.declaredTing" class="tag tag--gold">已报听</span>
        <span v-if="o.hasPass" class="tag">有豆</span>
      </div>
      <div class="read-opp-row">
        <span class="decomp-label">副露</span>
        <span v-if="!o.melds.length" class="muted">无</span>
        <span v-for="(m, mi) in o.melds" :key="mi" class="block-group block-group--meld">
          <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
          <span class="block-kind">{{ m.label }}</span>
        </span>
      </div>
      <div class="read-opp-row">
        <span class="decomp-label">牌河</span>
        <span v-if="!o.discards.length" class="muted">无</span>
        <TileFace
          v-for="(t, ti) in o.discards"
          :key="ti"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="xs"
        />
      </div>
    </div>
  </div>

  <!-- 答题区：看向听 -->
  <div v-if="kind === 'shanten'" class="options">
    <button
      v-for="(opt, oi) in SHANTEN_OPTIONS"
      :key="opt.bucket"
      type="button"
      class="option-btn"
      :class="{
        'option-btn--correct': answered && shantenAnswer === opt.bucket,
        'option-btn--wrong': answered && lastAnswer === opt.bucket && shantenAnswer !== opt.bucket,
      }"
      :disabled="answered || loading"
      @click="emit('submit', opt.bucket)"
    >
      <kbd class="opt-kbd">{{ oi + 1 }}</kbd>
      <b>{{ opt.label }}</b>
      <span>{{ opt.desc }}</span>
    </button>
  </div>

  <!-- 答题区：做牌路线 -->
  <div v-else-if="kind === 'route'" class="route-options">
    <button
      v-for="(opt, oi) in routeOptions"
      :key="opt.key"
      type="button"
      class="route-btn"
      :class="{
        'route-btn--correct': answered && routeTarget === opt.key,
        'route-btn--wrong': answered && routeChosen === opt.key && routeTarget !== opt.key,
      }"
      :disabled="answered || loading"
      @click="emit('submit', opt.idx)"
    >
      <kbd class="opt-kbd">{{ oi + 1 }}</kbd>
      <b>{{ opt.label }}</b>
      <span>{{ opt.desc }}</span>
    </button>
  </div>

  <!-- 答题区：数进张 / 算番（数字选项） -->
  <div v-else-if="kind === 'ukeire' || kind === 'fan'" class="options options--four">
    <button
      v-for="(opt, oi) in question.options"
      :key="opt"
      type="button"
      class="option-btn"
      :class="{
        'option-btn--correct': answered && numericAnswer === opt,
        'option-btn--wrong': answered && lastAnswer === opt && numericAnswer !== opt,
      }"
      :disabled="answered || loading"
      @click="emit('submit', opt)"
    >
      <kbd class="opt-kbd">{{ oi + 1 }}</kbd>
      <b>{{ opt }} {{ kind === 'ukeire' ? '张' : '番' }}</b>
    </button>
  </div>

  <!-- 答题区：听口识别（多选和牌张） -->
  <div v-else-if="kind === 'waits'" class="wait-picker">
    <div class="wait-grid">
      <button
        v-for="t in WAIT_TILES"
        :key="t.index"
        type="button"
        class="tile-btn wait-tile"
        :class="{
          'tile-btn--selected': waitsSelected.includes(t.index),
          'tile-btn--disabled': answered,
        }"
        :disabled="answered || loading"
        @click="emit('toggleWait', t.index)"
      >
        <TileFace :index="t.index" :suit="t.suit" :rank="t.rank" size="s" />
      </button>
    </div>
    <div class="discard-submit">
      <button
        type="button"
        class="act-btn"
        :disabled="!waitsSelected.length || answered || loading"
        @click="submitWaits"
      >
        确认和牌张 <kbd v-if="waitsSelected.length" class="kbd">Enter</kbd>
      </button>
      <span v-if="!waitsSelected.length && !answered" class="muted">
        在上面点选所有能和牌的牌（已选 {{ selectedWaitLabels || '无' }}）
      </span>
    </div>
  </div>

  <!-- 答题区：对手推测（选一家） -->
  <div v-else-if="kind === 'read'" class="route-options route-options--three">
    <button
      v-for="(o, oi) in question.opponents"
      :key="o.seat"
      type="button"
      class="route-btn"
      :class="{
        'route-btn--correct': answered && readAnswer === oi,
        'route-btn--wrong': answered && readChosen === oi && readAnswer !== oi,
      }"
      :disabled="answered || loading"
      @click="emit('submit', oi)"
    >
      <kbd class="opt-kbd">{{ oi + 1 }}</kbd>
      <b>{{ o.name }}</b>
      <span>
        暗手 {{ o.handCount }} 张 ·
        {{ o.melds.length ? `副露 ${o.melds.length} 组` : '无副露' }} · 牌河
        {{ o.discards.length }} 张
      </span>
    </button>
  </div>

  <!-- 答题区：选弃牌 -->
  <div v-else class="discard-submit">
    <button
      type="button"
      class="act-btn"
      :disabled="selectedTile === null || answered || loading"
      @click="selectedTile !== null && emit('submit', selectedTile)"
    >
      打出这张 <kbd v-if="selectedTile !== null" class="kbd">Enter</kbd>
    </button>
    <span v-if="selectedTile === null && !answered" class="muted">
      直接点上方手牌即可作答<span class="kbd-only"
        >（<kbd class="kbd">←</kbd> <kbd class="kbd">→</kbd> 移动 · <kbd class="kbd">Enter</kbd> 打出）</span
      >
    </span>
  </div>
</template>

<style scoped>
.options {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 8px;
}

.options--four {
  grid-template-columns: repeat(4, minmax(0, 1fr));
}

.route-options {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
}

.route-options--three {
  grid-template-columns: repeat(3, minmax(0, 1fr));
}

.route-btn,
.option-btn {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  padding: 12px 8px;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card);
  color: var(--ink-dim);
  cursor: pointer;
  text-align: center;
}

.option-btn {
  gap: 3px;
  padding: 10px 8px;
}

.route-btn b {
  color: var(--ink);
  font-size: 14px;
}

.option-btn b {
  color: var(--ink);
  font-size: 13px;
}

.route-btn span,
.option-btn span {
  font-size: 11px;
  line-height: 1.4;
}

.route-btn:hover:not(:disabled),
.option-btn:hover:not(:disabled) {
  border-color: var(--gold);
}

.route-btn:disabled,
.option-btn:disabled {
  cursor: default;
}

.route-btn--correct,
.option-btn--correct {
  border-color: var(--ok-border);
  background: var(--ok-bg);
}

.route-btn--wrong,
.option-btn--wrong {
  border-color: var(--danger-border);
  background: var(--danger-bg);
}

.wait-picker {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.wait-grid {
  display: grid;
  grid-template-columns: repeat(9, minmax(0, 1fr));
  gap: 6px;
  justify-items: center;
}

.wait-tile:hover:not(:disabled) {
  transform: translateY(-2px);
}

.discard-submit {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  flex-wrap: wrap;
}

.read-table {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.read-opp {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 10px;
  border-radius: 10px;
  border: 1px solid var(--card-border);
  background: var(--card);
}

.read-opp-head {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  font-size: 13px;
}

.read-opp-row {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-wrap: wrap;
}

.opt-kbd {
  display: none;
}

@media (min-width: 721px) {
  .option-btn,
  .route-btn {
    position: relative;
    padding-top: 24px;
  }

  .opt-kbd {
    display: inline-block;
    position: absolute;
    top: 6px;
    left: 7px;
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
}

@media (max-width: 1000px) {
  .options,
  .route-options {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 720px) {
  .discard-submit {
    display: none;
  }
  .options,
  .route-options {
    gap: 6px;
  }
  .option-btn,
  .route-btn {
    min-height: 48px;
    padding: 10px 6px;
  }
  .route-btn b {
    font-size: 13px;
  }
  .wait-grid {
    gap: 2px;
  }
}
</style>
