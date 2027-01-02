<script setup lang="ts">
import { computed, ref } from 'vue'
import PlayTable3D from './PlayTable3D.vue'
import PlayActionBar from './PlayActionBar.vue'
import type {
  ActionOption,
  ActionPayload,
  PlayPlayerView,
  PlayStateView,
  TableReadView,
} from '../../api'
import { dangerClass } from './playHelpers'
import { selectedRulesetDetail } from '../../composables/useRuleset'

/** 鸡牌说明读当前规则预设（鸡番不是固定 1 / 2 番） */
const chickenLegend = computed(() => {
  const c = selectedRulesetDetail.value?.chicken
  return c ? `幺鸡 ${c.yaojiFan} 番 · 乌骨鸡 ${c.wugujiFan} 番` : '鸡牌'
})

const props = defineProps<{
  state: PlayStateView
  tableRead: TableReadView | null
  selectedTile: number | null
  clickableList: number[]
  recommendedList: number[]
  coachEnabled: boolean
  loading: boolean
  self: PlayPlayerView
  settlement: boolean
  humanTurn: boolean
  tingOptions: ActionOption[]
  tingMode: boolean
  specialActions: ActionOption[]
  discardOptions: ActionOption[]
  selectedOptions: ActionOption[]
}>()

const emit = defineEmits<{
  (e: 'pick', index: number): void
  (e: 'deselect'): void
  (e: 'fallback'): void
  (e: 'runAction', action: ActionPayload): void
  (e: 'update:tingMode', value: boolean): void
}>()

/** 双指放大的当前倍率，>1 时给一个可点的复位标签 */
const zoom = ref(1)
const tableRef = ref<InstanceType<typeof PlayTable3D> | null>(null)

/** 桌心胶囊：阶段 + 牌墙，悬浮说明给这一阶段该盯什么 */
const stageLabel = computed(() => props.tableRead?.stageLabel ?? '')
const centerTitle = computed(() => {
  const wall = `牌墙剩余 ${props.state.wallRemaining} 张 · 巡目进度 ${props.tableRead?.stage ?? 0}%`
  const focus = props.tableRead?.stageFocus
  return focus ? `${stageLabel.value}｜${focus}\n${wall}` : wall
})

/**
 * 本家手里最该防的 1～3 张：同种牌只记一次，按危险度降序。
 * 开局（危险度基本是噪声）或整桌读数为 0 时整条不出，避免噪声。
 */
const dangerTips = computed(() => {
  const read = props.tableRead
  if (!read || read.stageLabel === '开局') return []
  const scores = read.dangerScores ?? []
  if (!scores.some((s) => s > 0)) return []
  const seen = new Set<number>()
  const tips: { tile: string; score: number; level: string; dealInPct: number }[] = []
  for (const t of props.self.hand) {
    if (seen.has(t.index)) continue
    seen.add(t.index)
    const score = scores[t.index] ?? 0
    if (score <= 0) continue
    tips.push({
      tile: t.label,
      score,
      level: read.dangerLabels?.[t.index] ?? '',
      dealInPct: read.dangerDealInPct?.[t.index] ?? 0,
    })
  }
  return tips.sort((a, b) => b.score - a.score).slice(0, 3)
})
const topDanger = computed(() => dangerTips.value[0] ?? null)
const dangerTitle = computed(() => {
  const top = topDanger.value
  const list = dangerTips.value.map((d) => `${d.tile} ${d.score}`).join(' · ')
  const detail = top
    ? `${top.tile}：${top.level} · 约 ${top.dealInPct}% 被和 —— 先打现物（三家牌河出现过的牌），生张留给上家与对家`
    : ''
  return `手里最危险的牌：${list}\n分档：≥75 危险 / ≥50 偏危险 / ≥30 中等 / 其余安全\n${detail}`
})
</script>

<template>
  <div class="play3d-wrap">
    <PlayTable3D
      ref="tableRef"
      :state="state"
      :selected-tile="selectedTile"
      :clickable-tiles="clickableList"
      :recommended-tiles="recommendedList"
      :coach-enabled="coachEnabled"
      :loading="loading"
      @pick="emit('pick', $event)"
      @deselect="emit('deselect')"
      @fallback="emit('fallback')"
      @zoom="zoom = $event"
    />

    <!-- 放大是相机重绘，不是位图拉伸；给个显眼的倍率与复位入口 -->
    <button
      v-if="zoom > 1.02"
      type="button"
      class="zoom-tag"
      title="单指拖动看别处，点我回到默认取景"
      @click="tableRef?.resetZoom()"
    >
      {{ zoom.toFixed(1) }}× 复位
    </button>

    <!-- 决策条：浮在本家手牌正上方，碰 / 杠 / 胡 / 过 与打出确认都在牌眼前点 -->
    <PlayActionBar
      :human-turn="humanTurn"
      :loading="loading"
      :ting-options="tingOptions"
      :ting-mode="tingMode"
      :special-actions="specialActions"
      :discard-options="discardOptions"
      :selected-options="selectedOptions"
      @run-action="emit('runAction', $event)"
      @update:ting-mode="emit('update:tingMode', $event)"
    />

    <!-- 桌心 HUD：只留牌墙与鸡，收成单行压在中部空盘心上，不再摊开压住本家牌河 -->
    <div class="center-hud">
      <p class="wall-label" :title="centerTitle">
        <span v-if="stageLabel" class="stage-chip">{{ stageLabel }}</span>
        <span v-if="stageLabel" class="wall-sep">·</span>牌墙 <b>{{ state.wallRemaining }}</b>
      </p>
      <span
        v-if="state.wallRemaining === 0 && !settlement"
        class="tag tag--gold"
        :title="state.phase === 'claim' ? '牌墙已摸完，胡最后一张弃牌计河底捞鱼' : '牌墙已摸完，自摸最后一张计海底捞月'"
      >
        {{ state.phase === 'claim' ? '河底捞鱼' : '海底牌' }}
      </span>
      <div class="chicken-row">
        <template v-if="state.chickens.indicator">
          <span class="center-chicken-tile" :title="`翻牌鸡 ${state.chickens.chickenTile?.label ?? ''}`">{{
            state.chickens.chickenTile?.label ?? ''
          }}</span>
          <span v-if="state.chickens.goldYaoji" class="tag tag--gold">金幺鸡</span>
          <span v-if="state.chickens.goldWuguji" class="tag tag--gold">金乌骨鸡</span>
        </template>
        <span v-else class="center-chicken-tile" :title="chickenLegend">鸡 —</span>
      </div>
    </div>

    <!-- 危险牌提示条：只报手里最该防的 1~3 张，落在手牌带旁的空桌布上，不遮按钮也不压牌面 -->
    <div v-if="dangerTips.length" class="danger-strip" :title="dangerTitle">
      <span class="danger-strip-label">最危险</span>
      <span class="danger-tips">
        <span
          v-for="d in dangerTips"
          :key="d.tile"
          class="danger-tip"
          :class="dangerClass(d.score)"
        >
          <span class="danger-dot"></span>{{ d.tile }} <b>{{ d.score }}</b>
        </span>
      </span>
      <span v-if="topDanger" class="danger-strip-note">
        {{ topDanger.level }} · 约 {{ topDanger.dealInPct }}% 被和
      </span>
    </div>
  </div>
</template>
