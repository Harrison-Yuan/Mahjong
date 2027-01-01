<script setup lang="ts">
import { CIRCLED, type DrillMeta } from './meta'

defineProps<{
  meta: DrillMeta
  index: number
  total: number
  mastered: boolean
  recentAcc: number | null
  recentCount: number
  suggestMeta: DrillMeta | null
  suggestIndex: number
  window: number
  pct: number
}>()
</script>

<template>
  <section class="purpose-card">
    <div class="purpose-head">
      <span class="tag tag--gold">{{ CIRCLED[index] }} {{ meta.title }}</span>
      <span class="muted">第 {{ index + 1 }} / {{ total }} 步</span>
      <span class="mastery-row">
        <template v-if="recentAcc !== null">
          掌握度：近 {{ window }} 题 {{ recentAcc }}%
          <span v-if="mastered" class="tag tag--gold">已掌握</span>
          <span v-else class="muted">（≥{{ pct }}% 即掌握）</span>
        </template>
        <template v-else>
          掌握度：再练 {{ window - recentCount }} 题可评估（近 {{ window }} 题 ≥{{ pct }}%）
        </template>
      </span>
    </div>
    <div class="fold">
      <input id="fold-purpose" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-purpose">训练目的 · 意义 · 算法 · 要点（点开看）</label>
      <div class="fold-body">
        <div class="purpose-body">
          <p class="purpose-line"><b>训练目的</b>{{ meta.goal }}</p>
          <p class="purpose-line"><b>训练意义</b>{{ meta.meaning }}</p>
          <p class="purpose-line">
            <b>本项算法</b>{{ meta.formula }}
            <span class="muted">
              （分 {{ meta.steps.length }} 步照做：{{ meta.steps.map((s) => s.head).join(' → ') }}；每步怎么做见方法栏，手机上点题目上方的「方法指导」）
            </span>
          </p>
          <p v-if="suggestMeta" class="purpose-line purpose-line--hint">
            <b>学习建议</b>前面的基础项「{{ CIRCLED[suggestIndex] }} {{ suggestMeta.tab }}」还没掌握，建议先练它再练本项。
          </p>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.purpose-card {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 12px 16px;
  border-radius: 14px;
  border: 1px solid var(--card-border);
  background: var(--card-soft);
}

.purpose-head {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}

.mastery-row {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--ink);
}

.purpose-body {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.purpose-line {
  margin: 0;
  font-size: 13px;
  line-height: 1.65;
  color: var(--ink);
}

.purpose-line b {
  margin-right: 8px;
  color: var(--ink-dim);
  font-size: 12px;
  letter-spacing: 0.04em;
}

.purpose-line--hint {
  color: var(--ink-dim);
}
</style>
