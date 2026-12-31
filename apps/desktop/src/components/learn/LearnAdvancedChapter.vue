<script setup lang="ts">
import type { DrillKindKey, StrategyView } from '../../api'

defineProps<{
  planningLessons: StrategyView[]
  strategies: StrategyView[]
  mastered: boolean
}>()

const emit = defineEmits<{ (e: 'practice', kind: DrillKindKey): void }>()
</script>

<template>
  <section class="block">
    <h3 class="block-title">做牌型：先判断值不值得做，再决定做什么</h3>
    <p class="block-note">
      做牌不是一上来就锁死清一色 / 大牌，而是先看起手结构、算路线差距、算收益与捉鸡门槛；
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
          <tr>
            <td>平胡速攻</td>
            <td class="num">1 番</td>
            <td>散牌多、2–4 向听</td>
            <td>默认路线，保持五搭子 + 两面先下叫；无豆只能自摸</td>
          </tr>
          <tr>
            <td>大对子</td>
            <td class="num">5 番</td>
            <td>≥3 对 / 刻，碰牌顺</td>
            <td>不慢于最快向听时做；5 番正好无豆可点胡</td>
          </tr>
          <tr>
            <td>七对</td>
            <td class="num">10 番</td>
            <td>5 对起顺路看，6 对即听</td>
            <td>对子自然多时做；5 对别硬追，3 张同牌可奔龙七对</td>
          </tr>
          <tr>
            <td>清一色</td>
            <td class="num">10 番</td>
            <td>同花色 ≤2 向听</td>
            <td>差距不落后才做；3 向听起转亏，不足 10 张强做会又慢又易放炮</td>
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
    <h3 class="block-title">高阶攻防：通行证 · 鸡牌 · 胡过 · 防守</h3>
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
