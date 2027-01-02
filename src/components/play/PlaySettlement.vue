<script setup lang="ts">
import { computed } from 'vue'
import type { SettlementView } from '../../api'
import type { SettleLineGroup } from '../../settlement'
import { seatName } from './playHelpers'

const props = defineProps<{
  settlement: SettlementView
  settleGroups: SettleLineGroup[]
  loading: boolean
}>()

const emit = defineEmits<{
  (e: 'newGame'): void
  (e: 'openDetail'): void
}>()

/** 情境番：一手难遇，命中时在标题下单独亮出来，避免淹在算番长表里 */
const CONTEXT_FANS = new Set([
  'gang_shang_hua',
  'gang_shang_pao',
  'qiang_gang_hu',
  'haidi_laoyue',
  'hedi_laoyu',
  'tian_hu',
  'di_hu',
  'bao_ting',
  'lian_zhuang',
])
const contextFans = computed(() =>
  (props.settlement.fanSheet?.lines ?? []).filter((l) => CONTEXT_FANS.has(l.id)),
)
</script>

<template>
  <section class="settle">
    <header class="settle-head">
      <div>
        <p class="eyebrow">本局结算</p>
        <h2 class="settle-title">
          {{ settlement.outcomeText }}
          <template v-if="settlement.winner !== null">
            · {{ seatName(settlement.winner) }}和牌
          </template>
        </h2>
        <div v-if="contextFans.length" class="settle-context">
          <span v-for="f in contextFans" :key="f.id" class="ctx-chip">
            {{ f.label }} +{{ f.value }} 番
          </span>
        </div>
        <p class="settle-sub">
          <template v-if="settlement.winTile">
            和牌张：{{ settlement.winTile.label }}
          </template>
          <template v-else>
            四人听牌状态：{{ settlement.ting.map((t, i) => `${seatName(i)}${t ? '听' : '未听'}`).join(' / ') }}
          </template>
        </p>
      </div>
      <div class="settle-actions">
        <button class="btn-ghost" type="button" @click="emit('openDetail')">四家明细</button>
        <button class="btn" type="button" :disabled="loading" @click="emit('newGame')">再来一局</button>
      </div>
    </header>

    <div v-if="settlement.fanSheet" class="settle-block">
      <h3>牌型算番（共 {{ settlement.fanSheet.fanTotal }} 番）</h3>
      <div class="fan-lines">
        <div v-for="l in settlement.fanSheet.lines" :key="l.id" class="fan-line">
          <span class="fan-name">{{ l.label }}</span>
          <span v-if="l.kind === 'additive'" class="kind-tag kind-tag--additive">附加</span>
          <span class="fan-value">+{{ l.value }} 番</span>
          <span class="muted">{{ l.detail }}</span>
        </div>
      </div>
    </div>

    <div class="settle-block">
      <h3>四家净分（零和）</h3>
      <div class="net-grid">
        <div
          v-for="(n, i) in settlement.net"
          :key="i"
          class="net-cell"
          :class="{ 'net-cell--pos': n > 0, 'net-cell--neg': n < 0 }"
        >
          <span class="net-name">{{ seatName(i) }}</span>
          <span class="net-value">{{ n > 0 ? `+${n}` : n }}</span>
          <span class="muted">{{ settlement.ting[i] ? '听牌' : '未听' }}</span>
        </div>
      </div>
      <p class="settle-sub">
        豆分 {{ settlement.gangPoints }} · 鸡分 {{ settlement.chickenPoints }} · 下一局庄家
        {{ seatName(settlement.nextDealer) }}（连庄 {{ settlement.nextLianZhuang }}）
      </p>
    </div>

    <div v-if="settleGroups.length" class="settle-block">
      <h3>结算明细</h3>
      <div class="settle-lines">
        <div
          v-for="g in settleGroups"
          :key="g.key"
          class="settle-line"
          :class="{ 'settle-line--mine': g.involvesSelf }"
        >
          <span class="kind-tag" :class="`kind-tag--${g.kind}`">{{ g.kindLabel }}</span>
          <div class="settle-line-body">
            <div class="settle-line-title">
              <b>{{ g.label }}</b>
              <span v-if="!g.payers.length" class="muted">仅说明</span>
              <span v-else-if="g.payers.length === 1" class="settle-transfer">
                {{ seatName(g.payers[0]) }} → {{ seatName(g.to) }} ·
                <b>{{ g.totalAmount }} 分</b>
              </span>
              <span v-else class="settle-transfer">
                {{ g.payers.map(seatName).join('、') }} → {{ seatName(g.to) }} · 各付
                {{ g.perAmount }} 分（共 <b>{{ g.totalAmount }} 分</b>）
              </span>
            </div>
            <span v-if="g.detail" class="muted">{{ g.detail }}</span>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
