<script setup lang="ts">
import { computed } from 'vue'
import type { TileSuit } from '../../api'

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

// 低饱和墨线配色：以深墨描线为主，朱红只作少量点缀，避免大色块造成的视觉疲劳
const INK = '#2e4358'
const RED = '#9c3a34'
const BEAK = '#a8763a'
const BRANCH = '#8a7a63'

interface DotMark {
  x: number
  y: number
  r: number
  color: string
}

interface StickTone {
  body: string
  dark: string
  light: string
}

const STICK_JADE: StickTone = { body: '#2f6b57', dark: '#234f41', light: '#8cb8a6' }
const STICK_RED: StickTone = { body: '#9c3a34', dark: '#752722', light: '#cf9a92' }

interface StickMark {
  x: number
  y: number
  w: number
  h: number
  tone: StickTone
  rot?: number
}

const numeral = computed(() => NUMERALS[props.rank - 1] ?? String(props.rank))
const ariaLabel = computed(() => {
  if (props.suit === 'tiao' && props.rank === 1) return '一条（幺鸡）'
  if (props.suit === 'tong' && props.rank === 8) return '八筒（乌骨鸡）'
  return `${numeral.value}${SUIT_NAMES[props.suit]}`
})

// 一筒外圈的装饰珠点
const oneDotBeads = computed(() =>
  Array.from({ length: 8 }, (_, i) => {
    const angle = (Math.PI / 4) * i + Math.PI / 8
    return { x: 30 + Math.cos(angle) * 11.6, y: 42 + Math.sin(angle) * 11.6 }
  }),
)

// 筒子：保留传统点位，统一以墨蓝细线绘制，朱红只点在中心/中列作提示
const dots = computed<DotMark[]>(() => {
  if (props.suit !== 'tong' || props.rank === 1) return []
  const K = INK
  const R = RED
  const r = props.rank

  if (r === 2) {
    return [
      { x: 30, y: 25, r: 8.2, color: K },
      { x: 30, y: 59, r: 8.2, color: K },
    ]
  }
  if (r === 3) {
    return [
      { x: 16, y: 18, r: 7.4, color: K },
      { x: 30, y: 42, r: 7.4, color: R },
      { x: 44, y: 66, r: 7.4, color: K },
    ]
  }
  if (r === 4) {
    return [
      { x: 19, y: 24, r: 7.4, color: K },
      { x: 41, y: 24, r: 7.4, color: K },
      { x: 19, y: 60, r: 7.4, color: K },
      { x: 41, y: 60, r: 7.4, color: K },
    ]
  }
  if (r === 5) {
    return [
      { x: 18, y: 20, r: 7.0, color: K },
      { x: 42, y: 20, r: 7.0, color: K },
      { x: 30, y: 42, r: 8.0, color: R },
      { x: 18, y: 64, r: 7.0, color: K },
      { x: 42, y: 64, r: 7.0, color: K },
    ]
  }
  if (r === 6) {
    const marks: DotMark[] = []
    for (const [y, color] of [
      [16, K],
      [42, R],
      [68, K],
    ] as const) {
      marks.push({ x: 19.5, y, r: 6.4, color }, { x: 40.5, y, r: 6.4, color })
    }
    return marks
  }
  if (r === 7) {
    // 传统七筒：上方三筒斜排，下方四筒 2×2
    return [
      { x: 13.5, y: 14, r: 6.6, color: K },
      { x: 30, y: 22, r: 6.6, color: K },
      { x: 46.5, y: 30, r: 6.6, color: K },
      { x: 18, y: 49, r: 7.2, color: R },
      { x: 42, y: 49, r: 7.2, color: R },
      { x: 18, y: 69, r: 7.2, color: R },
      { x: 42, y: 69, r: 7.2, color: R },
    ]
  }
  if (r === 8) {
    const marks: DotMark[] = []
    for (let row = 0; row < 4; row++) {
      for (let col = 0; col < 2; col++) {
        marks.push({ x: col === 0 ? 19.5 : 40.5, y: 13 + row * 19, r: 5.8, color: K })
      }
    }
    return marks
  }
  // 九筒：三行，中行为红
  const marks: DotMark[] = []
  for (let row = 0; row < 3; row++) {
    for (let col = 0; col < 3; col++) {
      marks.push({ x: 14 + col * 16, y: 17 + row * 25, r: 5.6, color: row === 1 ? R : K })
    }
  }
  return marks
})

// 条子：统一墨玉竹竿，五条中心、七条顶部、九条中列用朱红点出牌值
const sticks = computed<StickMark[]>(() => {
  if (props.suit !== 'tiao' || props.rank === 1) return []
  const J = STICK_JADE
  const R = STICK_RED
  const r = props.rank
  const mk = (x: number, y: number, w: number, h: number, tone: StickTone, rot?: number): StickMark => ({
    x,
    y,
    w,
    h,
    tone,
    rot,
  })

  if (r === 2) {
    // 传统二条：两根竹竿上下纵排
    return [mk(30, 23, 7.4, 30, J), mk(30, 61, 7.4, 30, J)]
  }
  if (r === 3) {
    return [mk(30, 19, 6.6, 24, J), mk(18, 62, 6.6, 26, J), mk(42, 62, 6.6, 26, J)]
  }
  if (r === 4) {
    return [mk(19, 25, 6.4, 25, J), mk(41, 25, 6.4, 25, J), mk(19, 59, 6.4, 25, J), mk(41, 59, 6.4, 25, J)]
  }
  if (r === 5) {
    return [
      mk(17, 21, 6.2, 21, J),
      mk(43, 21, 6.2, 21, J),
      mk(30, 42, 7.4, 27, R),
      mk(17, 63, 6.2, 21, J),
      mk(43, 63, 6.2, 21, J),
    ]
  }
  if (r === 6) {
    // 传统六条：三列，每列两根竹竿（上下各一排三根）
    const marks: StickMark[] = []
    for (let row = 0; row < 2; row++) {
      for (const x of [12.5, 30, 47.5]) {
        marks.push(mk(x, 22 + row * 40, 6.4, 30, J))
      }
    }
    return marks
  }
  if (r === 7) {
    const marks: StickMark[] = [mk(30, 12, 6.6, 15, R)]
    for (let row = 0; row < 2; row++) {
      for (let col = 0; col < 3; col++) {
        marks.push(mk(14 + col * 16, 35 + row * 27, 5.4, 18.5, J))
      }
    }
    return marks
  }
  if (r === 8) {
    // 传统八条：上排倒 M（|Λ|，顶点在竖竹顶端、两臂下端与竖竹底端重合），下排 M（|V|，镜像）
    return [
      mk(11, 24, 6.4, 27, J),
      mk(20.5, 24, 5.8, 33, J, 35),
      mk(39.5, 24, 5.8, 33, J, -35),
      mk(49, 24, 6.4, 27, J),
      mk(11, 60, 6.4, 27, J),
      mk(20.5, 60, 5.8, 33, J, -35),
      mk(39.5, 60, 5.8, 33, J, 35),
      mk(49, 60, 6.4, 27, J),
    ]
  }
  // 九条：中列红，两侧墨玉
  const marks: StickMark[] = []
  for (let row = 0; row < 3; row++) {
    for (let col = 0; col < 3; col++) {
      marks.push(mk(14 + col * 16, 16 + row * 26, 5.4, 17.5, col === 1 ? R : J))
    }
  }
  return marks
})
</script>

<template>
  <span class="tile" :class="[`tile--${size}`, { 'tile--special': (suit === 'tiao' && rank === 1) || (suit === 'tong' && rank === 8) }]">
    <svg viewBox="0 0 60 84" role="img" :aria-label="ariaLabel">
      <!-- 牌面：暖象牙底 + 细描边，减少装饰噪点 -->
      <rect x="1" y="1" width="58" height="82" rx="9" fill="#fbf8ef" stroke="#c6bba4" stroke-width="1.4" />
      <rect x="4.5" y="4.5" width="51" height="75" rx="6" fill="none" stroke="#ebe3d2" stroke-width="0.8" />

      <!-- 筒子：铜钱式细墨线圆环 -->
      <template v-if="suit === 'tong'">
        <g v-if="rank === 1">
          <circle cx="30" cy="42" r="13.2" fill="#fbf8ef" :stroke="INK" stroke-width="2.4" />
          <circle v-for="(b, i) in oneDotBeads" :key="`bead-${i}`" :cx="b.x" :cy="b.y" r="0.8" :fill="INK" opacity="0.55" />
          <circle cx="30" cy="42" r="8.4" fill="none" :stroke="RED" stroke-width="1.8" />
          <circle cx="30" cy="42" r="4.6" fill="none" :stroke="INK" stroke-width="1.1" opacity="0.85" />
          <circle cx="30" cy="42" r="1.9" :fill="RED" />
        </g>
        <g v-else>
          <g v-for="(d, i) in dots" :key="`dot-${i}`">
            <circle :cx="d.x" :cy="d.y" :r="d.r" fill="#fbf8ef" :stroke="d.color" stroke-width="2.1" />
            <circle :cx="d.x" :cy="d.y" :r="d.r * 0.6" fill="none" :stroke="d.color" stroke-width="1.1" opacity="0.75" />
            <circle :cx="d.x" :cy="d.y" :r="d.r * 0.24" :fill="d.color" />
          </g>
        </g>
      </template>

      <!-- 条子 -->
      <template v-else-if="suit === 'tiao'">
        <!-- 一条：幺鸡（墨玉小鸟立于花枝） -->
        <g v-if="rank === 1">
          <!-- 尾羽 -->
          <path d="M32 53 C 38 61, 42 70, 43 79 C 37 74, 32 66, 29 58 Z" fill="#2f6b57" />
          <path d="M34 51 C 42 55, 48 63, 51 74 C 45 70, 39 63, 32 56 Z" fill="#2e4358" />
          <path d="M36 48 C 44 51, 51 57, 54 66 C 48 63, 41 58, 34 53 Z" fill="#9c3a34" />
          <!-- 花枝 -->
          <path d="M8 72 C 20 68, 38 70, 52 65" :stroke="BRANCH" stroke-width="2" fill="none" stroke-linecap="round" />
          <path d="M45 66 C 47 61, 50 60, 52 61 C 50 64, 48 66, 45 66 Z" fill="#2f6b57" />
          <path d="M12 70 C 10 66, 11 63, 13 63 C 15 65, 15 68, 12 70 Z" fill="#2f6b57" />
          <!-- 爪 -->
          <path
            d="M26 58 L 24.5 68.5 M 24.5 68.5 L 20.5 71 M 24.5 68.5 L 28.5 71.5"
            :stroke="BEAK"
            stroke-width="1.6"
            fill="none"
            stroke-linecap="round"
          />
          <path
            d="M31 59 L 31 68.5 M 31 68.5 L 27.5 71.5 M 31 68.5 L 35 72"
            :stroke="BEAK"
            stroke-width="1.6"
            fill="none"
            stroke-linecap="round"
          />
          <!-- 身体 -->
          <ellipse cx="30" cy="45" rx="11" ry="14.5" transform="rotate(16 30 45)" fill="#2f6b57" />
          <ellipse cx="27.5" cy="48.5" rx="5.6" ry="8.4" transform="rotate(16 27.5 48.5)" fill="#e8dcc0" opacity="0.9" />
          <!-- 翅膀 -->
          <path d="M26 40 C 33 37.5, 40 41, 41 47.5 C 37 53, 30 53.5, 25.5 50 C 23 46, 23.8 42, 26 40 Z" fill="#9c3a34" />
          <path d="M28.5 43 C 33 42, 36.5 44.5, 37 48" stroke="#e2c7a6" stroke-width="0.9" fill="none" opacity="0.7" />
          <path d="M27.5 47 C 31.5 46.5, 35 48.5, 36 51" stroke="#e2c7a6" stroke-width="0.8" fill="none" opacity="0.5" />
          <!-- 头与颈 -->
          <circle cx="20.5" cy="27" r="6.8" fill="#2f6b57" />
          <path d="M24 31 C 26 33, 27 35, 27 37" stroke="#9c3a34" stroke-width="1.6" fill="none" opacity="0.85" stroke-linecap="round" />
          <!-- 冠 -->
          <path d="M16.5 21 C 16 16, 19.5 14.5, 21 18.5 C 22.5 14.5, 26 16, 25 21 Z" fill="#9c3a34" />
          <!-- 喙 -->
          <path d="M14.5 26.5 L 7.5 29.5 L 14.8 32.2 Z" :fill="BEAK" />
          <!-- 眼 -->
          <circle cx="19" cy="26.3" r="1.9" fill="#26323a" />
          <circle cx="18.3" cy="25.6" r="0.6" fill="#fbf8ef" />
          <circle cx="16.2" cy="31.5" r="1.6" fill="#9c3a34" opacity="0.85" />
        </g>
        <g v-else>
          <g
            v-for="(s, i) in sticks"
            :key="`stick-${i}`"
            :transform="s.rot ? `rotate(${s.rot} ${s.x} ${s.y})` : undefined"
          >
            <!-- 竹竿中段（细腰） -->
            <rect
              :x="s.x - s.w * 0.33"
              :y="s.y - s.h / 2 + s.h * 0.12"
              :width="s.w * 0.66"
              :height="s.h * 0.76"
              :rx="s.w * 0.3"
              :fill="s.tone.body"
            />
            <!-- 两端鼓头 -->
            <rect
              :x="s.x - s.w / 2"
              :y="s.y - s.h / 2"
              :width="s.w"
              :height="s.h * 0.3"
              :rx="s.w * 0.5"
              :fill="s.tone.body"
            />
            <rect
              :x="s.x - s.w / 2"
              :y="s.y + s.h / 2 - s.h * 0.3"
              :width="s.w"
              :height="s.h * 0.3"
              :rx="s.w * 0.5"
              :fill="s.tone.body"
            />
            <!-- 中部双竹节环 -->
            <line
              :x1="s.x - s.w * 0.28"
              :x2="s.x + s.w * 0.28"
              :y1="s.y - s.h * 0.055"
              :y2="s.y - s.h * 0.055"
              :stroke="s.tone.light"
              stroke-width="1.15"
              stroke-linecap="round"
              opacity="0.9"
            />
            <line
              :x1="s.x - s.w * 0.28"
              :x2="s.x + s.w * 0.28"
              :y1="s.y + s.h * 0.055"
              :y2="s.y + s.h * 0.055"
              :stroke="s.tone.light"
              stroke-width="1.15"
              stroke-linecap="round"
              opacity="0.9"
            />
            <!-- 左侧柔和高光 -->
            <rect
              :x="s.x - s.w * 0.24"
              :y="s.y - s.h * 0.3"
              :width="s.w * 0.14"
              :height="s.h * 0.6"
              :rx="s.w * 0.07"
              :fill="s.tone.light"
              opacity="0.3"
            />
          </g>
        </g>
      </template>

      <!-- 万子：上数字、下红萬 -->
      <template v-else-if="suit === 'wan'">
        <text x="30" y="37" text-anchor="middle" class="glyph-num">{{ numeral }}</text>
        <text x="30" y="71" text-anchor="middle" class="glyph-wan">萬</text>
      </template>

      <!-- 字牌占位 -->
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
  filter: drop-shadow(0 1px 1px rgba(58, 72, 60, 0.18));
}

.tile--xs {
  width: var(--tile-xs, 18px);
}
.tile--s {
  width: var(--tile-s, 26px);
}
.tile--m {
  width: var(--tile-m, 38px);
}
.tile--l {
  width: var(--tile-l, 54px);
}

.tile--special svg {
  filter: drop-shadow(0 0 2px rgba(168, 130, 62, 0.42));
}

.glyph-num,
.glyph-wan {
  font-family: 'Kaiti SC', 'STKaiti', 'KaiTi', 'Songti SC', 'Noto Serif SC', 'STSong', 'SimSun', serif;
  font-weight: 700;
}

.glyph-num {
  font-size: 29px;
  fill: #2d3742;
}

.glyph-wan {
  font-size: 25px;
  fill: #9c3a34;
}
</style>
