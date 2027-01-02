<script setup lang="ts">
import { computed } from 'vue'
import TileFace from '../common/TileFace.vue'
import type { SettlementView } from '../../api'
import { buildSeatSettleDetails, type SeatSettleItem } from '../../settlement'
import { seatName } from './playHelpers'

const props = defineProps<{
  settlement: SettlementView
  loading: boolean
}>()

const emit = defineEmits<{
  (e: 'close'): void
  (e: 'newGame'): void
}>()

const seats = computed(() => buildSeatSettleDetails(props.settlement))

const signed = (n: number) => (n > 0 ? `+${n}` : `${n}`)

/** 明细类别的图形字标：一眼分清牌型 / 豆 / 鸡 / 查叫 / 罚分 */
const KIND_ICONS: Record<string, string> = {
  fan: '牌',
  gang: '豆',
  chicken: '鸡',
  chajiao: '查',
  penalty: '罚',
}
const kindIcon = (kind: string) => KIND_ICONS[kind] ?? '分'

/** 行内短文案：牌型行保留「自摸 6番×2」口径，其余用细分标签（冲锋鸡 / 责任鸡…）+ 番数 */
function chipLabel(it: SeatSettleItem): string {
  if (it.kind === 'fan') {
    const prefix = it.label.split(/\s/)[0] ?? '牌型'
    const mult = it.label.match(/×\s*\d+/)?.[0] ?? ''
    return `${prefix} ${it.fan}番${mult}`
  }
  return it.fan > 0 ? `${it.kindLabel} ${it.fan}番` : it.kindLabel
}

/** 悬浮说明给完整流水文案与收付对象 */
function chipTitle(it: SeatSettleItem): string {
  const money =
    it.delta === 0
      ? ''
      : ` · ${it.delta > 0 ? '收' : '付'} ${Math.abs(it.delta)} 分${it.count > 1 ? `（${it.count} 家）` : ''}`
  return `${it.label}${it.detail ? `｜${it.detail}` : ''}${money}`
}

/** 和牌形态（引擎 form 字段）：翻译成玩家熟悉的说法 */
const formLabel = computed(() => {
  const form = props.settlement.fanSheet?.form
  return form === 'seven_pairs' ? '七对' : '标准型'
})

const winnerName = computed(() => seatName(props.settlement.winner ?? 0))
</script>

<template>
  <div class="settle-board" role="dialog" aria-modal="true" aria-label="本局结算明细" @pointerdown.stop>
    <header class="settle-board-head">
      <div class="settle-board-title">
        <span class="settle-board-mark" aria-hidden="true">结</span>
        <div class="settle-board-heading">
          <h3>
            {{ settlement.outcomeText }}
            <template v-if="settlement.winner !== null"> · {{ winnerName }}和牌</template>
          </h3>
          <div class="settle-board-meta">
            <span v-if="settlement.winTile" class="settle-board-tile">
              <TileFace
                :index="settlement.winTile.index"
                :suit="settlement.winTile.suit"
                :rank="settlement.winTile.rank"
                size="s"
              />
              和牌张 {{ settlement.winTile.label }}
            </span>
            <span v-if="settlement.fanSheet">{{ formLabel }} · {{ settlement.fanSheet.fanTotal }} 番</span>
            <span>
              下一局庄家 {{ seatName(settlement.nextDealer) }}（连庄 {{ settlement.nextLianZhuang }}）
            </span>
          </div>
        </div>
      </div>
      <div class="settle-board-actions">
        <button class="btn settle-board-btn" type="button" :disabled="loading" @click="emit('newGame')">
          再来一局
        </button>
        <button class="settle-board-close" type="button" aria-label="关闭" @click="emit('close')">×</button>
      </div>
    </header>

    <!-- 牌型 + 翻牌鸡：牌面小图 + 短标签挤在一行 -->
    <div v-if="settlement.fanSheet || settlement.chickenTile || settlement.indicator" class="settle-board-strip">
      <div v-if="settlement.fanSheet" class="settle-board-fans">
        <span class="settle-board-cap">牌型</span>
        <span
          v-for="l in settlement.fanSheet.lines"
          :key="l.id"
          class="fan-pill"
          :class="{ 'fan-pill--add': l.kind === 'additive' }"
          :title="l.detail"
        >
          {{ l.label }}<b>+{{ l.value }}</b>
        </span>
      </div>
      <div v-if="settlement.chickenTile || settlement.indicator" class="settle-board-chicken">
        <span class="settle-board-cap">翻鸡</span>
        <template v-if="settlement.indicator">
          <TileFace
            :index="settlement.indicator.index"
            :suit="settlement.indicator.suit"
            :rank="settlement.indicator.rank"
            size="s"
          />
          <span class="settle-board-arrow" aria-hidden="true">→</span>
        </template>
        <TileFace
          v-if="settlement.chickenTile"
          :index="settlement.chickenTile.index"
          :suit="settlement.chickenTile.suit"
          :rank="settlement.chickenTile.rank"
          size="s"
        />
        <span v-if="settlement.goldYaoji" class="fan-pill fan-pill--gold">金幺鸡</span>
        <span v-if="settlement.goldWuguji" class="fan-pill fan-pill--gold">金乌骨鸡</span>
      </div>
    </div>

    <!-- 四家各一行：座位徽标 + 状态 + 明细 chips + 净分 -->
    <div class="settle-board-rows">
      <div
        v-for="d in seats"
        :key="d.seat"
        class="settle-row"
        :class="{ 'settle-row--winner': d.isWinner, 'settle-row--self': d.seat === 0 }"
      >
        <span class="settle-seat" :title="seatName(d.seat)">{{ seatName(d.seat).slice(0, 1) }}</span>
        <span
          class="settle-state"
          :class="{ 'is-win': d.isWinner, 'is-ting': !d.isWinner && d.ting }"
        >
          {{ d.isWinner ? '和牌' : d.ting ? '听牌' : '未听' }}
        </span>
        <div class="settle-chips">
          <span
            v-for="it in d.items"
            :key="it.key"
            class="settle-chip"
            :class="`settle-chip--${it.kind}`"
            :title="chipTitle(it)"
          >
            <i class="settle-chip-ico" aria-hidden="true">{{ kindIcon(it.kind) }}</i>
            <span class="settle-chip-text">{{ chipLabel(it) }}</span>
            <b
              v-if="it.delta !== 0"
              class="settle-chip-delta"
              :class="{ 'is-pos': it.delta > 0, 'is-neg': it.delta < 0 }"
            >
              {{ signed(it.delta) }}
            </b>
            <em v-if="it.count > 1" class="settle-chip-count">{{ it.count }}家</em>
          </span>
          <span v-if="!d.items.length" class="settle-row-empty">本局无收支</span>
        </div>
        <b
          class="settle-row-net"
          :class="{ 'is-pos': d.net > 0, 'is-neg': d.net < 0 }"
        >
          {{ signed(d.net) }}
        </b>
      </div>
    </div>
  </div>
</template>
