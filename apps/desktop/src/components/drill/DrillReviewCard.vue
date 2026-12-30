<script setup lang="ts">
defineProps<{
  reviewing: boolean
  wrongTotal: number
  dueCount: number
  reviewProgress: number
  reviewTotal: number
  reviewCorrect: number
  tabName: string
  loading: boolean
  summary: string
}>()

const emit = defineEmits<{ (e: 'start'): void; (e: 'skip'): void }>()
</script>

<template>
  <div class="review-wrap">
    <section v-if="!reviewing" class="review-card">
      <div class="review-info">
        <b>错题复习</b>
        <span>错题本 {{ wrongTotal }} 题 · 今日待复习 <b>{{ dueCount }}</b> 题</span>
        <span class="muted">答错后 1 / 3 / 7 天复习，连对 3 次毕业；进度已保存在本机</span>
      </div>
      <button
        type="button"
        class="act-btn review-btn"
        :disabled="loading || dueCount === 0"
        @click="emit('start')"
      >
        {{ dueCount ? `开始复习（${dueCount} 题）` : '暂无到期错题' }}
      </button>
    </section>
    <section v-else class="review-card review-card--active">
      <div class="review-info">
        <b>错题复习中</b>
        <span>第 {{ reviewProgress }} / {{ reviewTotal }} 题 · 已答对 {{ reviewCorrect }} 题</span>
        <span class="muted">题型：{{ tabName }}（同一道错题原样复现）</span>
      </div>
      <button type="button" class="btn-ghost" :disabled="loading" @click="emit('skip')">
        跳过本题 <kbd class="kbd">N</kbd>
      </button>
    </section>
    <p v-if="summary" class="review-summary">{{ summary }}</p>
  </div>
</template>

<style scoped>
.review-wrap {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.review-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  padding: 10px 16px;
  border-radius: 14px;
  border: 1px solid var(--card-border);
  background: var(--card);
}

.review-card--active {
  border-color: var(--gold);
  background: var(--card-soft);
}

.review-info {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  font-size: 12.5px;
  color: var(--ink);
}

.review-btn {
  flex: 0 0 auto;
}

.review-summary {
  margin: 0;
  padding: 8px 14px;
  border-radius: 10px;
  border: 1px solid var(--ok-border);
  background: var(--ok-bg);
  color: var(--ink);
  font-size: 12.5px;
}
</style>
