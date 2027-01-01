<script setup lang="ts">
defineProps<{
  open: boolean
}>()

const emit = defineEmits<{
  (e: 'close'): void
}>()
</script>

<template>
  <div v-if="open" class="keys-modal" role="dialog" aria-label="快捷键" @click.self="emit('close')">
    <div class="keys-card">
      <header class="keys-head">
        <h3>键盘操作一览</h3>
        <button type="button" class="keys-close" aria-label="关闭" @click="emit('close')">×</button>
      </header>
      <dl class="keys-list">
        <div class="keys-group">
          <dt>全局</dt>
          <dd><kbd>Alt</kbd><kbd>1</kbd>–<kbd>5</kbd> 切换教学 / 练习 / 对局 / 复盘 / 天梯</dd>
          <dd><kbd>?</kbd> 打开或收起本面板 · <kbd>Esc</kbd> 收起</dd>
        </div>
        <div class="keys-group">
          <dt>系统教学</dt>
          <dd><kbd>←</kbd><kbd>→</kbd> 上一章 / 下一章</dd>
        </div>
        <div class="keys-group">
          <dt>专项练习</dt>
          <dd><kbd>1</kbd>–<kbd>5</kbd> 选择答案 · <kbd>←</kbd><kbd>→</kbd> 在手牌间移动</dd>
          <dd><kbd>Enter</kbd> 打出选中牌 / 看下一题 · <kbd>N</kbd> 换一题</dd>
        </div>
        <div class="keys-group">
          <dt>对局演练</dt>
          <dd><kbd>←</kbd><kbd>→</kbd> 选牌 · <kbd>Enter</kbd> 执行（出牌 / 碰杠胡 / 再来一局）</dd>
          <dd><kbd>H</kbd> 直接采纳教练推荐 · <kbd>C</kbd> 教练提示开关 · <kbd>R</kbd> 重新开局</dd>
        </div>
        <div class="keys-group">
          <dt>单局分析（对局演练内）</dt>
          <dd><kbd>N</kbd> 换一副新牌 · <kbd>O</kbd> 显示 / 隐藏其他三家</dd>
        </div>
        <div class="keys-group">
          <dt>复盘与统计</dt>
          <dd><kbd>←</kbd><kbd>→</kbd> 上一步 / 下一步 · <kbd>空格</kbd> 播放或暂停</dd>
        </div>
      </dl>
    </div>
  </div>
</template>

<style scoped>
kbd {
  font-family: inherit;
  font-size: 10.5px;
  font-weight: 700;
  line-height: 1;
  padding: 2px 5px;
  border-radius: 5px;
  border: 1px solid var(--card-border);
  border-bottom-width: 2px;
  background: var(--card);
  color: var(--ink-dim);
  white-space: nowrap;
}

.keys-modal {
  position: fixed;
  inset: 0;
  z-index: 60;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(38, 32, 20, 0.42);
  backdrop-filter: blur(4px);
  -webkit-backdrop-filter: blur(4px);
}

.keys-card {
  width: min(560px, 100%);
  max-height: min(80vh, 620px);
  overflow-y: auto;
  padding: 18px 20px;
  border-radius: 18px;
  background: var(--card);
  border: 1px solid var(--gold-border);
  box-shadow: 0 18px 48px rgba(60, 45, 15, 0.28);
}

.keys-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}

.keys-head h3 {
  margin: 0;
  font-size: 17px;
}

.keys-close {
  border: 1px solid var(--card-border);
  background: var(--card-soft);
  color: var(--ink-dim);
  width: 28px;
  height: 28px;
  border-radius: 8px;
  font-size: 17px;
  line-height: 1;
  cursor: pointer;
}

.keys-list {
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.keys-group {
  display: grid;
  grid-template-columns: 104px minmax(0, 1fr);
  gap: 4px 10px;
  align-items: baseline;
}

.keys-group dt {
  font-size: 12.5px;
  font-weight: 700;
  color: var(--gold);
}

.keys-group dd {
  margin: 0;
  grid-column: 2;
  font-size: 12.5px;
  line-height: 1.9;
  color: var(--ink-dim);
}
</style>
