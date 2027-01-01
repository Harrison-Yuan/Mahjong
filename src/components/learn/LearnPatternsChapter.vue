<script setup lang="ts">
import { computed } from 'vue'
import TileFace from '../common/TileFace.vue'
import type { DrillKindKey, LearnStatsView, PatternLessonView } from '../../api'

const props = defineProps<{
  stats: LearnStatsView
  patterns: PatternLessonView[]
  mastered: boolean
}>()

const emit = defineEmits<{ (e: 'practice', kind: DrillKindKey): void }>()

const shantenLabels = ['0 向听（已听）', '1 向听', '2 向听', '3 向听', '4+ 向听']

const maxShantenPct = computed(() =>
  Math.max(1, ...(props.stats.startShantenPct ?? [1])),
)

function stars(n: number): string {
  return '★'.repeat(Math.max(1, Math.min(5, n))) + '☆'.repeat(Math.max(0, 5 - n))
}
</script>

<template>
  <section class="stats-card">
    <div class="stats-row">
      <div class="stat">
        <span class="stat-value">{{ stats.winRatePct }}%</span>
        <span class="stat-label">每局有和牌率</span>
      </div>
      <div class="stat">
        <span class="stat-value">{{ stats.selfDrawSharePct }}%</span>
        <span class="stat-label">自摸占和牌</span>
      </div>
      <div class="stat">
        <span class="stat-value">{{ stats.discardWinSharePct }}%</span>
        <span class="stat-label">点胡占和牌</span>
      </div>
      <div class="stat">
        <span class="stat-value">{{ stats.avgTotalFan }}</span>
        <span class="stat-label">平均总番</span>
      </div>
      <div class="stat">
        <span class="stat-value">{{ stats.sampleHands }}</span>
        <span class="stat-label">实测局数</span>
      </div>
    </div>
    <div class="start-dist">
      <span class="muted">起手向听分布：</span>
      <div v-for="(pct, i) in stats.startShantenPct" :key="i" class="dist-bar">
        <span class="dist-label">{{ shantenLabels[i] }} {{ pct }}%</span>
        <span class="dist-track">
          <span :style="{ width: `${(pct / maxShantenPct) * 100}%` }" />
        </span>
      </div>
    </div>
    <p class="stats-note">{{ stats.methodNote }}</p>
  </section>

  <section class="block">
    <h3 class="block-title">按实战出现频率排序（越高越容易和）</h3>
    <div class="pattern-list">
      <article
        v-for="(p, i) in patterns"
        :key="p.fanId"
        class="pattern-card"
        :class="{ 'pattern-card--top': i < 3 }"
      >
        <header class="pattern-head">
          <span class="rank-index">#{{ i + 1 }}</span>
          <h4 class="pattern-name">{{ p.name }}</h4>
          <span class="value-badge">{{ p.value }} 番</span>
          <span class="occurrence-badge" :class="{ 'occurrence-badge--rare': p.occurrencePct < 1 }">
            {{ p.occurrencePct > 0 ? `实战出现 ${p.occurrencePct}%` : '稀有 · 需主动规划' }}
          </span>
          <span class="stars muted" :title="`成型难度 ${p.difficulty}/5`">{{ stars(p.difficulty) }}</span>
        </header>
        <p class="pattern-summary">{{ p.summary }}</p>
        <div class="example-row">
          <TileFace
            v-for="(t, ti) in p.example"
            :key="ti"
            :index="t.index"
            :suit="t.suit"
            :rank="t.rank"
            size="s"
          />
          <span class="win-tile-label muted">
            和牌张
            <TileFace
              :index="p.exampleWinTile.index"
              :suit="p.exampleWinTile.suit"
              :rank="p.exampleWinTile.rank"
              size="xs"
            />
          </span>
        </div>
        <p class="pattern-tips">{{ p.tips }}</p>
      </article>
    </div>
  </section>
  <div class="case-actions">
    <button type="button" class="practice-btn" @click="emit('practice', 'fan')">
      去「专项练习 → 算番门槛」检验番型与门槛
    </button>
    <span v-if="mastered" class="tag tag--green">已掌握</span>
  </div>
</template>
