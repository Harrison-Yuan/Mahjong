<script setup lang="ts">
import { computed } from 'vue'
import type { TileSuit } from '../api'

const props = withDefaults(
  defineProps<{
    index: number
    suit: TileSuit
    rank: number
    size?: 'xs' | 's' | 'm' | 'l'
  }>(),
  { size: 'm' },
)

const NUMERALS = ['一', '二', '三', '四', '五', '六', '七', '八', '九'] as const
const SUIT_NAMES: Record<TileSuit, string> = { wan: '万', tong: '筒', tiao: '条', honor: '字' }
const DOT_COLORS = ['#1f8a5b', '#2f6fb3', '#c0392b'] as const
const STICK_GREEN = '#1f8a5b'
const STICK_RED = '#c0392b'

interface DotMark {
  x: number
  y: number
  r: number
  color: string
}

interface StickMark {
  x: number
  y: number
  w: number
  h: number
  color: string
}

const numeral = computed(() => NUMERALS[props.rank - 1] ?? String(props.rank))
const ariaLabel = computed(() => {
  if (props.suit === 'tiao' && props.rank === 1) return '一条（幺鸡）'
  if (props.suit === 'tong' && props.rank === 8) return '八筒（乌骨鸡）'
  return `${numeral.value}${SUIT_NAMES[props.suit]}`
})

// 筒 / 条 共用的点位布局（60 x 84 视口内）
const LAYOUTS: Record<number, Array<[number, number]>> = {
  1: [[30, 42]],
  2: [[30, 26], [30, 58]],
  3: [[30, 18], [18, 58], [42, 58]],
  4: [[18, 28], [42, 28], [18, 58], [42, 58]],
  5: [[18, 22], [42, 22], [30, 42], [18, 62], [42, 62]],
  6: [[18, 20], [42, 20], [18, 42], [42, 42], [18, 64], [42, 64]],
  7: [[30, 14], [18, 34], [42, 34], [18, 52], [42, 52], [18, 70], [42, 70]],
  8: [[18, 16], [42, 16], [18, 33], [42, 33], [18, 51], [42, 51], [18, 68], [42, 68]],
  9: [[17, 18], [30, 18], [43, 18], [17, 42], [30, 42], [43, 42], [17, 66], [30, 66], [43, 66]],
}

const dots = computed<DotMark[]>(() => {
  if (props.suit !== 'tong') return []
  const layout = LAYOUTS[props.rank] ?? []
  const isOne = props.rank === 1
  return layout.map(([x, y], i) => ({
    x,
    y,
    r: isOne ? 11 : 6.6,
    color: props.rank === 5 && i === 2 ? STICK_RED : DOT_COLORS[i % DOT_COLORS.length],
  }))
})

const sticks = computed<StickMark[]>(() => {
  if (props.suit !== 'tiao') return []
  if (props.rank === 1) {
    // 幺鸡：单根加粗红竹
    return [{ x: 30, y: 42, w: 9, h: 38, color: STICK_RED }]
  }
  const layout = LAYOUTS[props.rank] ?? []
  return layout.map(([x, y], i) => ({
    x,
    y,
    w: 5.4,
    h: 16,
    color: i % 2 === 1 ? STICK_RED : STICK_GREEN,
  }))
})
</script>

<template>
  <span class="tile" :class="[`tile--${size}`, { 'tile--special': (suit === 'tiao' && rank === 1) || (suit === 'tong' && rank === 8) }]">
    <svg viewBox="0 0 60 84" role="img" :aria-label="ariaLabel">
      <rect x="1" y="1" width="58" height="82" rx="8" fill="#fdfaf1" stroke="#c9bda1" stroke-width="1.4" />
      <rect x="4.5" y="4.5" width="51" height="75" rx="5.5" fill="none" stroke="#eadfc7" stroke-width="1" />

      <template v-if="suit === 'tong'">
        <circle
          v-for="(d, i) in dots"
          :key="`ring${i}`"
          :cx="d.x"
          :cy="d.y"
          :r="d.r"
          fill="#fdfaf1"
          :stroke="d.color"
          stroke-width="2.6"
        />
        <circle v-for="(d, i) in dots" :key="`core${i}`" :cx="d.x" :cy="d.y" :r="d.r * 0.42" :fill="d.color" />
      </template>

      <template v-else-if="suit === 'tiao'">
        <rect
          v-for="(s, i) in sticks"
          :key="`stick${i}`"
          :x="s.x - s.w / 2"
          :y="s.y - s.h / 2"
          :width="s.w"
          :height="s.h"
          :rx="s.w / 2"
          :fill="s.color"
        />
        <rect v-if="rank === 1" x="22" y="16" width="16" height="4.6" rx="2.3" fill="#e9b949" />
      </template>

      <template v-else-if="suit === 'wan'">
        <text x="30" y="40" text-anchor="middle" class="glyph-num">{{ numeral }}</text>
        <text x="30" y="70" text-anchor="middle" class="glyph-wan">萬</text>
      </template>

      <template v-else>
        <text x="30" y="46" text-anchor="middle" class="glyph-num">{{ numeral }}</text>
      </template>
    </svg>
  </span>
</template>

<style scoped>
.tile {
  display: inline-block;
  line-height: 0;
  flex: none;
}

.tile svg {
  display: block;
  width: 100%;
  height: auto;
  filter: drop-shadow(0 1.5px 1.5px rgba(0, 0, 0, 0.32));
}

.tile--xs {
  width: 18px;
}
.tile--s {
  width: 26px;
}
.tile--m {
  width: 38px;
}
.tile--l {
  width: 54px;
}

.tile--special svg {
  filter: drop-shadow(0 0 3.5px rgba(233, 185, 73, 0.75));
}

.glyph-num {
  font-family: 'Songti SC', 'Noto Serif SC', 'STSong', 'SimSun', serif;
  font-size: 28px;
  font-weight: 700;
  fill: #1c3a5e;
}

.glyph-wan {
  font-family: 'Songti SC', 'Noto Serif SC', 'STSong', 'SimSun', serif;
  font-size: 25px;
  font-weight: 700;
  fill: #b6382c;
}
</style>
