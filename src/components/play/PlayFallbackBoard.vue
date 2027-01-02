<script setup lang="ts">
import { computed } from 'vue'
import TileBack from '../common/TileBack.vue'
import TileFace from '../common/TileFace.vue'
import PlayActionBar from './PlayActionBar.vue'
import type {
  ActionOption,
  ActionPayload,
  CoachAdviceView,
  PlayPlayerView,
  PlayStateView,
  TableReadView,
} from '../../api'
import { dangerClass, handWithDrawnLast, latestDiscard, seatName } from './playHelpers'
import { selectedRulesetDetail } from '../../composables/useRuleset'

/** 鸡牌说明读当前规则预设（鸡番不是固定 1 / 2 番） */
const chickenLegend = computed(() => {
  const c = selectedRulesetDetail.value?.chicken
  return c ? `幺鸡 ${c.yaojiFan} 番 · 乌骨鸡 ${c.wugujiFan} 番` : '鸡牌'
})

const props = defineProps<{
  state: PlayStateView
  self: PlayPlayerView
  right: PlayPlayerView
  top: PlayPlayerView
  left: PlayPlayerView
  selectedTile: number | null
  clickableTiles: Set<number>
  coach: CoachAdviceView | null
  coachEnabled: boolean
  humanTurn: boolean
  loading: boolean
  settlement: boolean
  tableRead: TableReadView | null
  tingOptions: ActionOption[]
  tingMode: boolean
  specialActions: ActionOption[]
  discardOptions: ActionOption[]
  selectedOptions: ActionOption[]
}>()

const emit = defineEmits<{
  (e: 'pick', index: number): void
  (e: 'runAction', action: ActionPayload): void
  (e: 'update:tingMode', value: boolean): void
}>()

/** 本家手牌显示顺序：理好的牌在前，刚摸进的那张挪到最右手边 */
const selfHand = computed(() => handWithDrawnLast(props.self.hand, props.state.drawnTile))
const drawnPos = computed(() => (props.state.drawnTile ? selfHand.value.length - 1 : -1))
/** 胡牌 / 荒庄结算：四家推倒亮牌，对手手牌这时才给出牌面 */
const settled = computed(() => props.state.phase === 'settled')
/** 各家牌河最后一张：座位标签里直接给牌面，不用回牌堆里找 */
const topLast = computed(() => latestDiscard(props.top))
const drawn = computed(() => props.state.drawnTile)

/** 上下家手牌立体感：越靠下（离本家越近）的牌略大，形成近大远小 */
function sideBackStyle(n: number, total: number): Record<string, string> {
  const t = total > 1 ? (n - 1) / (total - 1) : 1
  const scale = 0.82 + 0.18 * t
  return { '--side-scale': scale.toFixed(3) }
}

function tileDanger(index: number): { score: number; label: string; dealInPct: number } | null {
  const scores = props.tableRead?.dangerScores
  if (!scores || scores.length <= index) return null
  return {
    score: scores[index],
    label: props.tableRead?.dangerLabels?.[index] ?? '',
    dealInPct: props.tableRead?.dangerDealInPct?.[index] ?? 0,
  }
}
</script>

<template>
  <div class="play-grid">
    <section
      class="pseat pseat--top"
      :class="{ 'pseat--current': top.isCurrent, 'pseat--dealer': top.isDealer }"
    >
      <div class="pseat-head">
        <span class="pseat-name">对家</span>
        <span v-if="top.isDealer" class="dealer-badge">庄</span>
        <span v-if="top.declaredTing" class="tag tag--gold">报听</span>
        <span v-if="top.hasPass" class="tag tag--green">有豆</span>
        <span
          v-if="top.passedWin"
          class="tag tag--pass"
          title="过水：本巡放弃过点胡，到再次摸牌/碰杠前不能再点胡"
        >过水</span>
        <span class="muted">手牌 {{ top.handCount }} 张</span>
        <span
          v-if="topLast"
          class="hud-latest hud-latest--light"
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
      <!-- 对家手牌只露背面，一排摆开；结算推倒亮牌 -->
      <div
        v-if="settled && top.hand.length"
        class="hand-backs hand-backs--top hand-backs--revealed"
        title="本局已结算：四家亮牌"
      >
        <TileFace
          v-for="(t, i) in top.hand"
          :key="`top-f-${i}`"
          :style="{ '--i': i }"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="s"
        />
      </div>
      <div v-else-if="top.handCount" class="hand-backs hand-backs--top">
        <TileBack v-for="n in top.handCount" :key="`top-b-${n}`" size="s" />
      </div>
      <div v-if="top.melds.length" class="melds">
        <div v-for="(m, i) in top.melds" :key="i" class="meld">
          <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="s" />
          <span class="meld-label">{{ m.label }}</span>
        </div>
      </div>
    </section>

    <section
      v-for="side in [
        { key: 'left', name: '上家', player: left },
        { key: 'right', name: '下家', player: right },
      ]"
      :key="side.key"
      class="pseat pseat--side"
      :class="[`pseat--${side.key}`, { 'pseat--current': side.player.isCurrent, 'pseat--dealer': side.player.isDealer }]"
    >
      <div class="pseat-head pseat-head--wrap">
        <span class="pseat-name">{{ side.name }}</span>
        <span v-if="side.player.isDealer" class="dealer-badge">庄</span>
        <span v-if="side.player.declaredTing" class="tag tag--gold">报听</span>
        <span v-if="side.player.hasPass" class="tag tag--green">有豆</span>
        <span
          v-if="side.player.passedWin"
          class="tag tag--pass"
          title="过水：本巡放弃过点胡，到再次摸牌/碰杠前不能再点胡"
        >过水</span>
        <span class="muted">{{ side.player.handCount }} 张</span>
        <span
          v-if="latestDiscard(side.player)"
          class="hud-latest hud-latest--light"
          :title="
            latestDiscard(side.player)!.tsumogiri
              ? '摸切：摸来就打，手牌进度领先'
              : '手切：拆手里的牌打出'
          "
        >
          <span class="hud-latest-label">打出</span>
          <TileFace
            :index="latestDiscard(side.player)!.tile.index"
            :suit="latestDiscard(side.player)!.tile.suit"
            :rank="latestDiscard(side.player)!.tile.rank"
            size="xs"
          />
          <span v-if="latestDiscard(side.player)!.tsumogiri" class="hud-tsumogiri">摸切</span>
        </span>
      </div>
      <!-- 上下家手牌：侧面视角只看到立牌厚度；结算推倒亮牌 -->
      <div
        v-if="settled && side.player.hand.length"
        class="hand-backs hand-backs--side hand-backs--revealed"
        :class="`hand-backs--${side.key}`"
        title="本局已结算：四家亮牌"
      >
        <TileFace
          v-for="(t, i) in side.player.hand"
          :key="`${side.key}-f-${i}`"
          :style="{ '--i': i }"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="s"
        />
      </div>
      <div
        v-else-if="side.player.handCount"
        class="hand-backs hand-backs--side"
        :class="`hand-backs--${side.key}`"
      >
        <TileBack
          v-for="n in side.player.handCount"
          :key="`${side.key}-b-${n}`"
          size="s"
          :style="sideBackStyle(n, side.player.handCount)"
        />
      </div>
      <div v-if="side.player.melds.length" class="melds melds--narrow">
        <div v-for="(m, i) in side.player.melds" :key="i" class="meld">
          <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
        </div>
      </div>
    </section>

    <!-- 牌桌中央：四家牌河按真实方位摆在中间 -->
    <div class="center">
      <div class="table-center">
        <div class="river-zone river-zone--top" aria-label="对家牌河">
          <TileFace
            v-for="(d, i) in top.discards"
            :key="`top-r-${i}`"
            :class="{ 'river-latest': i === top.discards.length - 1 }"
            :index="d.tile.index"
            :suit="d.tile.suit"
            :rank="d.tile.rank"
            size="xs"
          />
        </div>
        <div class="river-zone river-zone--left" aria-label="上家牌河">
          <TileFace
            v-for="(d, i) in left.discards"
            :key="`left-r-${i}`"
            :class="{ 'river-latest': i === left.discards.length - 1 }"
            :index="d.tile.index"
            :suit="d.tile.suit"
            :rank="d.tile.rank"
            size="xs"
          />
        </div>
        <div class="center-card">
          <p class="wall-label">牌墙剩余 <b>{{ state.wallRemaining }}</b></p>
          <p v-if="state.wallRemaining === 0 && !settlement" class="wall-last-tag">
            <span class="tag tag--gold" title="牌墙已摸完：当前自摸和牌计海底捞月，打出的最后一张被胡计河底捞鱼">
              {{ state.phase === 'claim' ? '河底捞鱼（最后一张弃牌）' : '海底牌（最后一张）' }}
            </span>
          </p>
          <div class="chicken-row">
            <template v-if="state.chickens.indicator">
              <span class="muted">翻牌鸡</span>
              <TileFace
                :index="state.chickens.chickenTile!.index"
                :suit="state.chickens.chickenTile!.suit"
                :rank="state.chickens.chickenTile!.rank"
                size="xs"
              />
              <span v-if="state.chickens.goldYaoji" class="tag tag--gold">金幺鸡</span>
              <span v-if="state.chickens.goldWuguji" class="tag tag--gold">金乌骨鸡</span>
            </template>
            <span v-else class="muted">{{ chickenLegend }}</span>
          </div>
          <p v-if="humanTurn" class="turn-hint">
            {{
              state.phase === 'claim'
                ? '等待你决定是否碰 / 杠 / 胡'
                : drawn
                  ? `轮到你出牌 · 刚摸 ${drawn.label}`
                  : '轮到你出牌'
            }}
          </p>
          <p v-else-if="!settlement" class="turn-hint muted">{{ seatName(state.current) }} 行动中…</p>
        </div>
        <div class="river-zone river-zone--right" aria-label="下家牌河">
          <TileFace
            v-for="(d, i) in right.discards"
            :key="`right-r-${i}`"
            :class="{ 'river-latest': i === right.discards.length - 1 }"
            :index="d.tile.index"
            :suit="d.tile.suit"
            :rank="d.tile.rank"
            size="xs"
          />
        </div>
        <div class="river-zone river-zone--bottom" aria-label="本家牌河">
          <TileFace
            v-for="(d, i) in self.discards"
            :key="`self-r-${i}`"
            :class="{ 'river-latest': i === self.discards.length - 1 }"
            :index="d.tile.index"
            :suit="d.tile.suit"
            :rank="d.tile.rank"
            size="xs"
          />
        </div>
      </div>
    </div>

    <section
      class="pseat pseat--bottom"
      :class="{ 'pseat--current': self.isCurrent, 'pseat--dealer': self.isDealer }"
    >
      <div class="pseat-head">
        <span class="pseat-name">本家</span>
        <span v-if="self.isDealer" class="dealer-badge">庄</span>
        <span v-if="self.declaredTing" class="tag tag--gold">报听</span>
        <span v-if="self.hasPass" class="tag tag--green">有豆（通行证）</span>
        <span
          v-if="self.passedWin"
          class="tag tag--pass"
          title="过水：本巡放弃过点胡，到再次摸牌/碰杠前不能再点胡"
        >过水（本巡不能点胡）</span>
        <span class="muted">手牌 {{ self.handCount }} 张</span>
        <span v-if="drawn" class="hud-latest hud-latest--light hud-latest--drawn">
          <span class="hud-latest-label">刚摸</span>
          <TileFace :index="drawn.index" :suit="drawn.suit" :rank="drawn.rank" size="xs" />
        </span>
      </div>
      <div v-if="self.melds.length" class="melds">
        <div v-for="(m, i) in self.melds" :key="i" class="meld">
          <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="s" />
          <span class="meld-label">{{ m.label }}</span>
        </div>
      </div>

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

      <div class="hand hand--large">
        <button
          v-for="(t, i) in selfHand"
          :key="`${t.index}-${i}`"
          type="button"
          class="tile-btn"
          :class="{
            'tile-btn--selected': selectedTile === t.index,
            'tile-btn--drawn': i === drawnPos,
            'tile-btn--coach':
              coachEnabled &&
              !!coach?.recommendedTiles.some((rt) => rt.index === t.index),
            'tile-btn--disabled': humanTurn && !clickableTiles.has(t.index),
          }"
          :disabled="loading || !humanTurn || !clickableTiles.has(t.index)"
          @click="emit('pick', t.index)"
        >
          <TileFace :index="t.index" :suit="t.suit" :rank="t.rank" size="l" />
          <span v-if="i === drawnPos" class="drawn-flag">刚摸</span>
          <span
            v-if="coachEnabled && tileDanger(t.index)"
            class="tile-danger"
            :class="dangerClass(tileDanger(t.index)!.score)"
            :title="`放铳危险度 ${tileDanger(t.index)!.score}/100（${tileDanger(t.index)!.label}）· 约 ${tileDanger(t.index)!.dealInPct}% 被和`"
          >
            {{ tileDanger(t.index)!.score }}
          </span>
        </button>
      </div>
    </section>

    <!-- 桌面上的结算明细卡片等覆盖层（由父级按需传入） -->
    <slot name="overlay" />
  </div>
</template>
