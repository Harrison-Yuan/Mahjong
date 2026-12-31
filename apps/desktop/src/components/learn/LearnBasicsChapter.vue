<script setup lang="ts">
import type { DrillKindKey, StrategyView } from '../../api'

defineProps<{
  basics: StrategyView[]
  mastered: boolean
}>()

const emit = defineEmits<{ (e: 'practice', kind: DrillKindKey): void }>()
</script>

<template>
  <section class="block">
    <h3 class="block-title">打牌地基：先看清结构，再谈路线</h3>
    <p class="block-note">
      无论做什么牌型，底层都是同一套结构判断：五搭子、定将、好形与愚形。这三课是后面所有策略与练习的地基。
    </p>
    <div class="strategy-list">
      <article v-for="s in basics" :key="s.id" class="strategy-card">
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
  <div class="case-actions">
    <button type="button" class="practice-btn" @click="emit('practice', 'ukeire')">
      去「专项练习 → 数进张」验证地基
    </button>
    <span v-if="mastered" class="tag tag--green">已掌握</span>
  </div>
</template>
