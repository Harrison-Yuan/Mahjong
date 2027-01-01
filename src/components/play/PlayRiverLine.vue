<script setup lang="ts">
import TileFace from '../common/TileFace.vue'
import type { RecentDiscardView } from '../../api'
import { seatName } from './playHelpers'

defineProps<{ discards: RecentDiscardView[] }>()
</script>

<template>
  <!-- 最近几手：谁在什么时候打了什么，最右就是刚打出的那张 -->
  <div v-if="discards.length" class="river-line">
    <span class="river-line-label" :title="`按出牌先后排列，最右是刚打出的那张；被碰 / 杠取走的牌仍然记在这里`">
      最近 {{ discards.length }} 手
    </span>
    <ol class="river-line-steps">
      <li
        v-for="(d, i) in discards"
        :key="`${i}-${d.tile.index}`"
        class="river-line-item"
        :class="{ 'river-line-item--newest': i === discards.length - 1 }"
      >
        <span class="river-line-seat">
          {{ seatName(d.seat) }}
          <b v-if="i === discards.length - 1" class="river-line-new">刚打</b>
        </span>
        <span class="river-line-tile">
          <TileFace
            :index="d.tile.index"
            :suit="d.tile.suit"
            :rank="d.tile.rank"
            size="xs"
          />
          <span v-if="d.tsumogiri" class="river-line-tsumo">切</span>
        </span>
        <span v-if="i < discards.length - 1" class="river-line-arrow" aria-hidden="true">›</span>
      </li>
    </ol>
    <span class="river-line-legend muted">切 = 摸切（摸来就打，通常进度领先）</span>
  </div>
</template>
