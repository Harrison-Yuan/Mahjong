<script setup lang="ts">
import PlayTable3D from '../PlayTable3D.vue'
import type { PlayPlayerView, PlayStateView } from '../../api'

defineProps<{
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
}>()

const emit = defineEmits<{
  (e: 'pick', index: number): void
  (e: 'deselect'): void
  (e: 'fallback'): void
}>()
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

    <!-- 座位 HUD（DOM 覆盖层，不参与 3D 拾取） -->
    <div class="seat-hud seat-hud--top">
      <div class="pseat-head">
        <span class="pseat-name">对家</span>
        <span v-if="top.isDealer" class="dealer-badge">庄</span>
        <span v-if="top.declaredTing" class="tag tag--gold">报听</span>
        <span v-if="top.hasPass" class="tag tag--green">有豆</span>
        <span v-if="top.passedWin" class="tag tag--pass">过水</span>
        <span class="muted">{{ top.handCount }} 张</span>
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
      </div>
    </div>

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
        {{ state.phase === 'claim' ? '等待你决定是否碰 / 杠 / 胡' : '轮到你出牌' }}
      </p>
      <p v-else-if="!settlement" class="turn-hint muted">对手行动中…</p>
    </div>
  </div>
</template>
