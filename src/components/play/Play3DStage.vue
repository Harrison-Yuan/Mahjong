<script setup lang="ts">
import { computed, ref } from 'vue'
import PlayTable3D from './PlayTable3D.vue'
import TileFace from '../common/TileFace.vue'
import PlayActionBar from './PlayActionBar.vue'
import type {
  ActionOption,
  ActionPayload,
  CoachOpponentReadView,
  PlayPlayerView,
  PlayStateView,
  TableReadView,
} from '../../api'
import { barWidth, dangerClass, latestDiscard } from './playHelpers'

const props = defineProps<{
  state: PlayStateView
  tableRead: TableReadView | null
  selectedTile: number | null
  clickableList: number[]
  recommendedList: number[]
  coachEnabled: boolean
  loading: boolean
  self: PlayPlayerView
  right: PlayPlayerView
  top: PlayPlayerView
  left: PlayPlayerView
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

/** 各家牌河最后一张 + 本家刚摸进的那张：HUD 上直接给牌面，不用在牌堆里找 */
const topLast = computed(() => latestDiscard(props.top))
const leftLast = computed(() => latestDiscard(props.left))
const rightLast = computed(() => latestDiscard(props.right))
const drawn = computed(() => props.state.drawnTile)
/** 双指放大的当前倍率，>1 时给一个可点的复位标签 */
const zoom = ref(1)
const tableRef = ref<InstanceType<typeof PlayTable3D> | null>(null)

/** 读牌按座位索引：seat 1 下家 / 2 对家 / 3 上家（与本家 HUD 的方位一一对应） */
const readBySeat = computed<Record<number, CoachOpponentReadView>>(() => {
  const map: Record<number, CoachOpponentReadView> = {}
  for (const o of props.tableRead?.opponents ?? []) map[o.seat] = o
  return map
})
const topRead = computed(() => readBySeat.value[2] ?? null)
const leftRead = computed(() => readBySeat.value[3] ?? null)
const rightRead = computed(() => readBySeat.value[1] ?? null)

/** 桌心胶囊：阶段 + 牌墙，悬浮说明给这一阶段该盯什么 */
const stageLabel = computed(() => props.tableRead?.stageLabel ?? '')
const centerTitle = computed(() => {
  const wall = `牌墙剩余 ${props.state.wallRemaining} 张 · 巡目进度 ${props.tableRead?.stage ?? 0}%`
  const focus = props.tableRead?.stageFocus
  return focus ? `${stageLabel.value}｜${focus}\n${wall}` : wall
})

/** 听牌分色条分档：≥80 红 / ≥55 橙 / ≥30 黄 / 其余灰（HUD 上比面板多一档黄，方便扫一眼） */
function threatTier(score: number): string {
  if (score >= 80) return 'threat--red'
  if (score >= 55) return 'threat--orange'
  if (score >= 30) return 'threat--yellow'
  return 'threat--gray'
}

function threatTitle(o: CoachOpponentReadView): string {
  return `${o.name}听牌可能 ${o.tenpaiScore}/100（${o.tenpaiLabel}）· 座位权重 ×${o.pressure.toFixed(
    2,
  )}：放铳给这家的代价系数`
}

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
  <div class="play3d-wrap" :class="{ 'play3d-wrap--danger': dangerTips.length > 0 }">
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

    <!-- 座位 HUD（DOM 覆盖层，不参与 3D 拾取）：各家最新弃牌直接给牌面，金环呼吸点表示轮到谁 -->
    <div class="seat-hud seat-hud--top" :class="{ 'seat-hud--active': state.current === 2 && !settlement }">
      <div class="pseat-head">
        <span class="pseat-name">对家</span>
        <span v-if="top.isDealer" class="dealer-badge">庄</span>
        <span v-if="top.declaredTing" class="tag tag--gold">报听</span>
        <span v-if="top.hasPass" class="tag tag--green">有豆</span>
        <span v-if="top.passedWin" class="tag tag--pass">过水</span>
        <span class="muted">{{ top.handCount }} 张</span>
        <span
          v-if="topLast"
          class="hud-latest"
          :title="topLast.tsumogiri ? '摸切：摸来就打，手牌进度领先' : '手切：拆手里的牌打出'"
        >
          <span class="hud-latest-label">打出</span>
          <TileFace
            :index="topLast.tile.index"
            :suit="topLast.tile.suit"
            :rank="topLast.tile.rank"
            size="xs"
          />
          <span v-if="topLast.tsumogiri" class="hud-tsumogiri">摸切</span>
        </span>
      </div>
      <span v-if="topRead" class="threat-bar" :title="threatTitle(topRead)"
        ><span
          class="threat-fill"
          :class="threatTier(topRead.tenpaiScore)"
          :style="{ width: barWidth(topRead.tenpaiScore) }"
        ></span
      ></span>
    </div>
    <div class="seat-hud seat-hud--left" :class="{ 'seat-hud--active': state.current === 3 && !settlement }">
      <div class="pseat-head pseat-head--wrap">
        <span class="pseat-name">上家</span>
        <span v-if="left.isDealer" class="dealer-badge">庄</span>
        <span v-if="left.declaredTing" class="tag tag--gold">报听</span>
        <span v-if="left.hasPass" class="tag tag--green">有豆</span>
        <span v-if="left.passedWin" class="tag tag--pass">过水</span>
        <span class="muted">{{ left.handCount }} 张</span>
        <span
          v-if="leftLast"
          class="hud-latest"
          :title="leftLast.tsumogiri ? '摸切：摸来就打，手牌进度领先' : '手切：拆手里的牌打出'"
        >
          <span class="hud-latest-label">打出</span>
          <TileFace
            :index="leftLast.tile.index"
            :suit="leftLast.tile.suit"
            :rank="leftLast.tile.rank"
            size="xs"
          />
          <span v-if="leftLast.tsumogiri" class="hud-tsumogiri">摸切</span>
        </span>
      </div>
      <span v-if="leftRead" class="threat-bar" :title="threatTitle(leftRead)"
        ><span
          class="threat-fill"
          :class="threatTier(leftRead.tenpaiScore)"
          :style="{ width: barWidth(leftRead.tenpaiScore) }"
        ></span
      ></span>
    </div>
    <div class="seat-hud seat-hud--right" :class="{ 'seat-hud--active': state.current === 1 && !settlement }">
      <div class="pseat-head pseat-head--wrap">
        <span class="pseat-name">下家</span>
        <span v-if="right.isDealer" class="dealer-badge">庄</span>
        <span v-if="right.declaredTing" class="tag tag--gold">报听</span>
        <span v-if="right.hasPass" class="tag tag--green">有豆</span>
        <span v-if="right.passedWin" class="tag tag--pass">过水</span>
        <span class="muted">{{ right.handCount }} 张</span>
        <span
          v-if="rightLast"
          class="hud-latest"
          :title="rightLast.tsumogiri ? '摸切：摸来就打，手牌进度领先' : '手切：拆手里的牌打出'"
        >
          <span class="hud-latest-label">打出</span>
          <TileFace
            :index="rightLast.tile.index"
            :suit="rightLast.tile.suit"
            :rank="rightLast.tile.rank"
            size="xs"
          />
          <span v-if="rightLast.tsumogiri" class="hud-tsumogiri">摸切</span>
        </span>
      </div>
      <span v-if="rightRead" class="threat-bar" :title="threatTitle(rightRead)"
        ><span
          class="threat-fill"
          :class="threatTier(rightRead.tenpaiScore)"
          :style="{ width: barWidth(rightRead.tenpaiScore) }"
        ></span
      ></span>
      <!-- 下家权重 1.15：紧接着就摸你打出的下一张，生张先给他最亏 -->
      <span
        v-if="rightRead && rightRead.pressure > 1.02"
        class="threat-flag"
        title="下家优先防：他紧接着摸你打出的下一张，点炮给他的概率与代价最高（座位权重 ×1.15）"
      ></span>
    </div>
    <div class="seat-hud seat-hud--bottom" :class="{ 'seat-hud--active': state.current === 0 && !settlement }">
      <div class="pseat-head">
        <span class="pseat-name">本家</span>
        <span v-if="self.isDealer" class="dealer-badge">庄</span>
        <span v-if="self.declaredTing" class="tag tag--gold">报听</span>
        <span v-if="self.hasPass" class="tag tag--green">有豆</span>
        <span v-if="self.passedWin" class="tag tag--pass">过水</span>
        <span class="muted">{{ self.handCount }} 张</span>
        <span v-if="drawn" class="hud-latest hud-latest--drawn" title="刚从牌墙摸进的一张，已单独放在手牌最右">
          <span class="hud-latest-label">刚摸</span>
          <TileFace
            :index="drawn.index"
            :suit="drawn.suit"
            :rank="drawn.rank"
            size="xs"
          />
        </span>
      </div>
    </div>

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
        <span v-else class="center-chicken-tile" title="幺鸡 1 番 · 乌骨鸡 2 番">鸡 —</span>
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
