<script setup lang="ts">
import { computed } from 'vue'
import type { DrillKindKey, StrategyView } from '../../api'
import { selectedRulesetDetail } from '../../composables/useRuleset'

defineProps<{
  planningLessons: StrategyView[]
  strategies: StrategyView[]
  mastered: boolean
}>()

const emit = defineEmits<{ (e: 'practice', kind: DrillKindKey): void }>()

/** 四条路线速查表：番值与门槛全部读当前规则预设，不在页面里写死 */
const routes = computed(() => {
  const d = selectedRulesetDetail.value
  const fan = (id: string) => d?.fans.find((f) => f.id === id)?.value ?? null
  const fmt = (v: number | null) => (v === null ? '—' : `${v} 番`)
  const gate = d?.winGate.minFanByDiscard ?? 0
  const passGate = !!d?.requiresPassForRon
  const rows: Array<{ name: string; value: string; cond: string; how: string }> = []

  const ping = fan('ping_hu')
  rows.push({
    name: '平胡速攻',
    value: fmt(ping),
    cond: '散牌多、2–4 向听',
    how: passGate
      ? '默认路线，保持五搭子 + 两面先下叫；无豆（或不足门槛）只能自摸'
      : '默认路线，保持五搭子 + 两面先下叫',
  })
  const dadui = fan('da_dui_zi')
  if (dadui !== null) {
    rows.push({
      name: '大对子',
      value: fmt(dadui),
      cond: '≥3 对 / 刻，碰牌顺',
      how: passGate
        ? dadui >= gate
          ? `不慢于最快向听时做；${dadui} 番正好达到无豆点胡门槛（≥${gate} 番）`
          : `不慢于最快向听时做；点胡还需凑够 ≥${gate} 番`
        : '不慢于最快向听时做；刻子路线顺路做',
    })
  }
  const qidui = fan('qi_dui')
  if (qidui !== null) {
    rows.push({
      name: '七对',
      value: fmt(qidui),
      cond: '5 对起顺路看，6 对即听',
      how: '对子自然多时做；5 对别硬追，3 张同牌可奔龙七对',
    })
  }
  const qys = fan('qing_yi_se')
  if (qys !== null) {
    rows.push({
      name: '清一色',
      value: fmt(qys),
      cond: '同花色 ≤2 向听',
      how: '差距不落后才做；3 向听起转亏，不足 10 张强做会又慢又易放炮',
    })
  }
  return rows
})

const strategyHeading = computed(() => {
  const d = selectedRulesetDetail.value
  const parts: string[] = []
  if (d?.requiresPassForRon || d?.gangGrantsPass) parts.push('通行证')
  if (d?.hasChicken) parts.push('鸡牌')
  parts.push('胡过', '防守')
  return `高阶攻防：${parts.join(' · ')}`
})
</script>

<template>
  <section class="block">
    <h3 class="block-title">做牌型：先判断值不值得做，再决定做什么</h3>
    <p class="block-note">
      做牌不是一上来就锁死清一色 / 大牌，而是先看起手结构、算路线差距、算收益与点胡门槛；
      大牌路线慢于最快向听就果断放弃。
    </p>
    <div class="priority-list">
      <article
        v-for="(lesson, i) in planningLessons"
        :key="lesson.id"
        class="priority-card"
      >
        <span class="priority-rank">#{{ i + 1 }}</span>
        <div class="priority-body">
          <div class="priority-head">
            <h4>{{ lesson.levelName }} · {{ lesson.title }}</h4>
          </div>
          <p class="pattern-summary">{{ lesson.summary }}</p>
          <ul class="planning-points">
            <li v-for="(p, pi) in lesson.points" :key="pi">{{ p }}</li>
          </ul>
        </div>
      </article>
    </div>
  </section>

  <section class="block">
    <h3 class="block-title">四条主路线速查</h3>
    <div class="table-wrap">
      <table class="data-table">
        <thead>
          <tr>
            <th>路线</th>
            <th>番值</th>
            <th>起手条件</th>
            <th>怎么做</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="r in routes" :key="r.name">
            <td>{{ r.name }}</td>
            <td class="num">{{ r.value }}</td>
            <td>{{ r.cond }}</td>
            <td>{{ r.how }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <div class="case-actions" style="margin-top: 10px">
      <button type="button" class="practice-btn" @click="emit('practice', 'route')">
        去做「做牌路线」练习
      </button>
      <span v-if="mastered" class="tag tag--green">已掌握</span>
    </div>
  </section>

  <section class="block">
    <h3 class="block-title">{{ strategyHeading }}</h3>
    <div class="strategy-list">
      <article v-for="s in strategies" :key="s.id" class="strategy-card">
        <header class="strategy-head">
          <span class="level-badge" :class="`level-badge--${s.level}`">{{ s.levelName }}</span>
          <h4>{{ s.title }}</h4>
        </header>
        <p class="pattern-summary">{{ s.summary }}</p>
        <ul class="strategy-points">
          <li v-for="(p, pi) in s.points" :key="pi">{{ p }}</li>
        </ul>
      </article>
    </div>
  </section>
</template>
