<script setup lang="ts">
import { computed } from 'vue'
import TileFace from '../common/TileFace.vue'
import type { PlayerView, TableView } from '../../api'

const props = defineProps<{
  table: TableView
  showOthers: boolean
}>()

const SEAT_NAMES = ['本家', '下家', '对家', '上家']

const bySeat = computed<Record<number, PlayerView>>(() => {
  const map: Record<number, PlayerView> = {}
  for (const p of props.table.players) map[p.seat] = p
  return map
})

const self = computed(() => bySeat.value[0])
const right = computed(() => bySeat.value[1])
const top = computed(() => bySeat.value[2])
const left = computed(() => bySeat.value[3])

const sides = computed(() => [
  { key: 'left', name: SEAT_NAMES[3], player: left.value },
  { key: 'right', name: SEAT_NAMES[1], player: right.value },
])
</script>

<template>
  <div class="board">
    <section class="seat seat--top" :class="{ 'seat--dealer': top.seat === table.dealer }">
      <header class="seat-head">
        <span class="seat-name">对家</span>
        <span v-if="top.seat === table.dealer" class="dealer-badge">庄</span>
        <span class="seat-count">{{ top.hand.length }} 张</span>
      </header>
      <div v-if="showOthers" class="hand hand--small">
        <TileFace
          v-for="(t, i) in top.hand"
          :key="`top-${i}`"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="s"
        />
      </div>
      <div v-else class="hand-hidden">已隐藏（可勾选「显示其他三家」）</div>
    </section>

    <section
      v-for="side in sides"
      :key="side.key"
      class="seat seat--side"
      :class="[`seat--${side.key}`, { 'seat--dealer': side.player.seat === table.dealer }]"
    >
      <header class="seat-head seat-head--stack">
        <span class="seat-name">{{ side.name }}</span>
        <span v-if="side.player.seat === table.dealer" class="dealer-badge">庄</span>
        <span class="seat-count">{{ side.player.hand.length }} 张</span>
      </header>
      <div v-if="showOthers" class="hand hand--small hand--narrow">
        <TileFace
          v-for="(t, i) in side.player.hand"
          :key="`${side.key}-${i}`"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="s"
        />
      </div>
      <div v-else class="hand-hidden hand-hidden--narrow">已隐藏</div>
    </section>

    <div class="center">
      <div class="wall">
        <div class="wall-stack" aria-hidden="true">
          <span v-for="n in 3" :key="n" class="wall-layer" />
        </div>
        <p class="wall-label">牌墙剩余 <b>{{ table.wallRemaining }}</b> 张</p>
        <p class="wall-sub">108 张 · 万 / 筒 / 条</p>
      </div>
    </div>

    <section class="seat seat--bottom" :class="{ 'seat--dealer': self.seat === table.dealer }">
      <header class="seat-head">
        <span class="seat-name">本家</span>
        <span v-if="self.seat === table.dealer" class="dealer-badge">庄</span>
        <span class="seat-count">{{ self.hand.length }} 张手牌</span>
      </header>
      <div class="hand hand--large">
        <TileFace
          v-for="(t, i) in self.hand"
          :key="`self-${i}`"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="l"
        />
      </div>
    </section>
  </div>
</template>

<style scoped>
.board {
  display: grid;
  grid-template-areas:
    'left top right'
    'left center right'
    'left bottom right';
  grid-template-columns: minmax(0, 1fr) minmax(0, 2.4fr) minmax(0, 1fr);
  grid-template-rows: auto 1fr auto;
  gap: 10px 14px;
  min-height: 600px;
  padding: 20px 22px 24px;
  border-radius: 20px;
  border: 2px solid var(--felt-border);
  background: radial-gradient(ellipse at 50% 42%, var(--felt-0) 0%, var(--felt-1) 52%, var(--felt-2) 100%);
  box-shadow:
    inset 0 0 40px rgba(70, 96, 78, 0.18),
    var(--shadow-soft);
}

.seat {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 8px 6px;
  border-radius: 14px;
  min-width: 0;
}

.seat--dealer {
  background: rgba(138, 90, 24, 0.1);
  box-shadow: inset 0 0 0 1px rgba(138, 90, 24, 0.3);
}

.seat--top {
  grid-area: top;
  grid-column: 1 / -1;
}
.seat--bottom {
  grid-area: bottom;
  grid-column: 1 / -1;
  gap: 12px;
}
.seat--left {
  grid-area: left;
}
.seat--right {
  grid-area: right;
}

.seat-head {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--ink-dim);
  letter-spacing: 0.04em;
}

.seat-head--stack {
  flex-wrap: wrap;
  justify-content: center;
  row-gap: 4px;
}

.seat-name {
  color: var(--ink);
  font-weight: 600;
}

.dealer-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: linear-gradient(180deg, #f0d08a, #c79a45);
  color: #3b2a08;
  font-size: 12px;
  font-weight: 700;
  box-shadow: 0 1px 3px rgba(92, 74, 40, 0.25);
}

.seat-count {
  opacity: 0.85;
}

.hand {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
}

.hand--small {
  gap: 3px;
  max-width: 220px;
}

.hand--narrow {
  max-width: 119px;
}

.seat--top .hand--small {
  max-width: 100%;
}

.hand--large {
  gap: 6px;
  max-width: 100%;
}

/* 宽屏：本家 13 张手牌一行排开，与右侧分析栏同时看清 */
@media (min-width: 1121px) {
  .hand--large {
    --tile-l: 48px;
    gap: 4px;
  }
}

.hand-hidden {
  font-size: 12px;
  color: #465247;
  padding: 10px 8px;
  border: 1px dashed rgba(60, 80, 66, 0.38);
  border-radius: 10px;
}

.hand-hidden--narrow {
  max-width: 92px;
  text-align: center;
}

.center {
  grid-area: center;
  display: flex;
  align-items: center;
  justify-content: center;
}

.wall {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 18px 28px;
  border-radius: 16px;
  background: rgba(255, 252, 244, 0.62);
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.65);
}

.wall-stack {
  position: relative;
  width: 52px;
  height: 34px;
  margin-bottom: 2px;
}

.wall-layer {
  position: absolute;
  left: 0;
  width: 52px;
  height: 22px;
  border-radius: 5px;
  background: linear-gradient(180deg, #dce9dd, #b9cfbf);
  border: 1px solid rgba(92, 118, 98, 0.45);
  box-shadow: 0 2px 4px rgba(70, 96, 78, 0.22);
}

.wall-layer:nth-child(1) {
  top: 0;
  opacity: 0.45;
}
.wall-layer:nth-child(2) {
  top: 6px;
  opacity: 0.7;
}
.wall-layer:nth-child(3) {
  top: 12px;
}

.wall-label {
  margin: 0;
  font-size: 14px;
  color: var(--ink-dim);
}

.wall-label b {
  color: var(--gold);
  font-size: 20px;
  margin: 0 2px;
}

.wall-sub {
  margin: 0;
  font-size: 12px;
  color: var(--ink-faint);
}

@media (max-width: 1080px) {
  .board {
    min-height: 540px;
    padding: 16px 14px 18px;
    gap: 8px;
  }
  .hand--small {
    max-width: 180px;
  }
  .hand--narrow {
    max-width: 119px;
  }
}

/* 手机：真实牌桌视角（本家下方 / 对家上方 / 上家左 / 下家右 / 牌墙居中） */
@media (max-width: 720px) {
  .board {
    grid-template-areas:
      'top top top'
      'left center right'
      'bottom bottom bottom';
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.45fr) minmax(0, 1fr);
    grid-template-rows: auto;
    min-height: auto;
    padding: 10px 6px 12px;
    gap: 6px;
    border-radius: 16px;
  }

  .seat--bottom {
    gap: 8px;
  }

  .seat {
    padding: 6px 4px;
    gap: 6px;
  }

  .hand {
    gap: 2px;
  }

  .hand--large {
    gap: 3px;
  }

  .hand--small,
  .hand--narrow,
  .seat--top .hand--small {
    max-width: 100%;
  }

  .seat-head {
    font-size: 12px;
  }

  .wall {
    padding: 9px 10px;
    gap: 5px;
  }

  .wall-label {
    font-size: 12px;
  }

  .wall-sub {
    font-size: 10.5px;
  }
}
</style>
