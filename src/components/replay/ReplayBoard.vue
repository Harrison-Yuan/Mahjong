<script setup lang="ts">
import { computed } from 'vue'
import TileFace from '../common/TileFace.vue'
import type { PlayPlayerView, PlayStateView } from '../../api'

const props = defineProps<{
  frame: PlayStateView
}>()

const SEAT_NAMES = ['本家', '下家', '对家', '上家']

const players = computed<Record<number, PlayPlayerView>>(() => {
  const map: Record<number, PlayPlayerView> = {}
  for (const p of props.frame.players) map[p.seat] = p
  return map
})
const self = computed(() => players.value[0])
const right = computed(() => players.value[1])
const top = computed(() => players.value[2])
const left = computed(() => players.value[3])
</script>

<template>
  <div class="rboard">
    <section class="rseat rseat--top">
      <header class="rseat-head">
        <b>对家</b>
        <span v-if="top.isDealer" class="r-dealer">庄</span>
        <span v-if="top.isCurrent" class="r-current">行动中</span>
        <span v-if="top.declaredTing" class="r-tag r-tag--gold">报听</span>
        <span v-if="top.passedWin" class="r-tag r-tag--pass">过水</span>
        <span class="r-muted">手牌 {{ top.handCount }} 张</span>
      </header>
      <div v-if="top.melds.length" class="r-melds">
        <div v-for="(m, i) in top.melds" :key="i" class="r-meld">
          <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
        </div>
      </div>
      <div class="r-river">
        <TileFace
          v-for="(d, i) in top.discards"
          :key="i"
          :index="d.tile.index"
          :suit="d.tile.suit"
          :rank="d.tile.rank"
          size="xs"
        />
      </div>
      <div v-if="top.hand.length" class="r-hand">
        <TileFace
          v-for="(t, i) in top.hand"
          :key="i"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="s"
        />
      </div>
    </section>

    <section class="rseat rseat--left">
      <header class="rseat-head">
        <b>上家</b>
        <span v-if="left.isDealer" class="r-dealer">庄</span>
        <span v-if="left.isCurrent" class="r-current">行动中</span>
        <span v-if="left.passedWin" class="r-tag r-tag--pass">过水</span>
        <span class="r-muted">{{ left.handCount }} 张</span>
      </header>
      <div v-if="left.melds.length" class="r-melds">
        <div v-for="(m, i) in left.melds" :key="i" class="r-meld">
          <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
        </div>
      </div>
      <div class="r-river">
        <TileFace
          v-for="(d, i) in left.discards"
          :key="i"
          :index="d.tile.index"
          :suit="d.tile.suit"
          :rank="d.tile.rank"
          size="xs"
        />
      </div>
      <div v-if="left.hand.length" class="r-hand">
        <TileFace
          v-for="(t, i) in left.hand"
          :key="i"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="s"
        />
      </div>
    </section>

    <div class="rcenter">
      <p class="r-muted">牌墙剩余 <b>{{ frame.wallRemaining }}</b> 张</p>
      <p v-if="frame.dealer !== null" class="r-muted">庄家 {{ SEAT_NAMES[frame.dealer] }}</p>
      <p v-if="frame.wallRemaining === 0" class="r-tag r-tag--gold">牌墙已空</p>
    </div>

    <section class="rseat rseat--right">
      <header class="rseat-head">
        <b>下家</b>
        <span v-if="right.isDealer" class="r-dealer">庄</span>
        <span v-if="right.isCurrent" class="r-current">行动中</span>
        <span v-if="right.passedWin" class="r-tag r-tag--pass">过水</span>
        <span class="r-muted">{{ right.handCount }} 张</span>
      </header>
      <div v-if="right.melds.length" class="r-melds">
        <div v-for="(m, i) in right.melds" :key="i" class="r-meld">
          <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
        </div>
      </div>
      <div class="r-river">
        <TileFace
          v-for="(d, i) in right.discards"
          :key="i"
          :index="d.tile.index"
          :suit="d.tile.suit"
          :rank="d.tile.rank"
          size="xs"
        />
      </div>
      <div v-if="right.hand.length" class="r-hand">
        <TileFace
          v-for="(t, i) in right.hand"
          :key="i"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="s"
        />
      </div>
    </section>

    <section class="rseat rseat--bottom">
      <header class="rseat-head">
        <b>本家</b>
        <span v-if="self.isDealer" class="r-dealer">庄</span>
        <span v-if="self.isCurrent" class="r-current">行动中</span>
        <span v-if="self.declaredTing" class="r-tag r-tag--gold">报听</span>
        <span v-if="self.passedWin" class="r-tag r-tag--pass">过水</span>
        <span class="r-muted">手牌 {{ self.handCount }} 张</span>
      </header>
      <div v-if="self.melds.length" class="r-melds">
        <div v-for="(m, i) in self.melds" :key="i" class="r-meld">
          <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="s" />
        </div>
      </div>
      <div v-if="self.hand.length" class="r-hand r-hand--large">
        <TileFace
          v-for="(t, i) in self.hand"
          :key="`${t.index}-${i}`"
          :index="t.index"
          :suit="t.suit"
          :rank="t.rank"
          size="m"
        />
      </div>
      <div class="r-river">
        <TileFace
          v-for="(d, i) in self.discards"
          :key="i"
          :index="d.tile.index"
          :suit="d.tile.suit"
          :rank="d.tile.rank"
          size="xs"
        />
      </div>
    </section>
  </div>
</template>

<style scoped>
.rboard {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr) minmax(0, 1fr);
  grid-template-areas:
    '. top .'
    'left center right'
    '. bottom .';
  gap: 10px;
  align-items: start;
}

.rseat {
  padding: 10px 12px;
  border-radius: 14px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.rseat--top {
  grid-area: top;
}
.rseat--left {
  grid-area: left;
}
.rseat--right {
  grid-area: right;
}
.rseat--bottom {
  grid-area: bottom;
}

.rseat-head {
  display: flex;
  align-items: center;
  gap: 5px;
  flex-wrap: wrap;
  font-size: 13px;
}

.r-current {
  font-size: 10.5px;
  font-weight: 700;
  padding: 1px 6px;
  border-radius: 999px;
  background: rgba(226, 189, 114, 0.24);
  color: #8a6212;
}

.r-dealer {
  font-size: 10.5px;
  font-weight: 700;
  padding: 1px 6px;
  border-radius: 6px;
  background: linear-gradient(180deg, #f0d08a, #c79a45);
  color: #3b2a08;
}

.r-tag {
  font-size: 10.5px;
  font-weight: 700;
  padding: 1px 6px;
  border-radius: 6px;
}

.r-tag--gold {
  background: var(--gold-bg);
  color: var(--gold);
}

.r-tag--pass {
  background: rgba(226, 106, 106, 0.14);
  color: #a32626;
}

.r-muted {
  font-size: 12px;
  color: var(--ink-dim);
}

.rcenter {
  grid-area: center;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 12px;
  border-radius: 14px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.rcenter p {
  margin: 0;
}

.r-melds,
.r-river,
.r-hand {
  display: flex;
  flex-wrap: wrap;
  gap: 3px;
}

.r-hand--large {
  gap: 4px;
}

@media (max-width: 860px) {
  .rboard {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    grid-template-areas:
      'top top'
      'left right'
      'center center'
      'bottom bottom';
  }
}
</style>
