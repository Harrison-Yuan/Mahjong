<script setup lang="ts">
import { computed } from 'vue'
import PlayTable3D from '../PlayTable3D.vue'
import TileFace from '../TileFace.vue'
import PlayActionBar from './PlayActionBar.vue'
import type { ActionOption, ActionPayload, PlayPlayerView, PlayStateView } from '../../api'
import { latestDiscard, seatName } from './playHelpers'

const props = defineProps<{
  state: PlayStateView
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
</script>

<template>
  <div class="play3d-wrap">
    <PlayTable3D
      :state="state"
      :selected-tile="selectedTile"
      :clickable-tiles="clickableList"
      :recommended-tiles="recommendedList"
      :coach-enabled="coachEnabled"
      :loading="loading"
      @pick="emit('pick', $event)"
      @deselect="emit('deselect')"
      @fallback="emit('fallback')"
    />

    <!-- 座位 HUD（DOM 覆盖层，不参与 3D 拾取）：各家最新弃牌直接给牌面 -->
    <div class="seat-hud seat-hud--top">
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
    </div>
    <div class="seat-hud seat-hud--left">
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
    </div>
    <div class="seat-hud seat-hud--right">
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
    </div>
    <div class="seat-hud seat-hud--bottom">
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

    <!-- 桌心 HUD：牌墙 / 翻牌鸡 / 轮次提示 -->
    <div class="center-hud">
      <p class="wall-label">牌墙剩余 <b>{{ state.wallRemaining }}</b></p>
      <span v-if="state.wallRemaining === 0 && !settlement" class="tag tag--gold">
        {{ state.phase === 'claim' ? '河底捞鱼（最后一张弃牌）' : '海底牌（最后一张）' }}
      </span>
      <div class="chicken-row">
        <template v-if="state.chickens.indicator">
          <span class="muted">翻牌鸡</span>
          <span class="center-chicken-tile">{{
            state.chickens.chickenTile?.label ?? ''
          }}</span>
          <span v-if="state.chickens.goldYaoji" class="tag tag--gold">金幺鸡</span>
          <span v-if="state.chickens.goldWuguji" class="tag tag--gold">金乌骨鸡</span>
        </template>
        <span v-else class="muted">幺鸡 1番 · 乌骨鸡 2番</span>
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
  </div>
</template>
