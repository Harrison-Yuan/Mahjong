<script setup lang="ts">
import { computed } from 'vue'
import type { DrillKindKey } from '../../api'
import { selectedRulesetDetail } from '../../composables/useRuleset'
import { buildDrillMeta } from './meta'

const props = withDefaults(defineProps<{ kind: DrillKindKey; expanded?: boolean }>(), {
  expanded: false,
})

/** 当前题型自己的算法（数值 / 门槛取自当前规则预设）：一步一个动作，跟着做完就得到答案 */
const meta = computed(() => {
  const list = buildDrillMeta(selectedRulesetDetail.value)
  return list.find((m) => m.key === props.kind) ?? list[0]
})
</script>

<template>
  <aside class="side" :class="{ 'side--expanded': expanded }">
    <section class="side-card fold">
      <h3>{{ meta.methodTitle }}</h3>
      <input id="fold-side-method" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-side-method">{{ meta.methodTitle }}</label>
      <div class="fold-body">
        <div class="formula formula--card">{{ meta.formula }}</div>
        <ol class="steps">
          <li v-for="(s, si) in meta.steps" :key="si">
            <b>{{ s.head }}</b>：{{ s.body }}
          </li>
        </ol>
        <p class="example">{{ meta.example }}</p>
        <template v-if="meta.quickRef">
          <p class="notes-title">速查表</p>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>{{ meta.quickRefHead?.[0] ?? '牌形' }}</th>
                  <th>{{ meta.quickRefHead?.[1] ?? '要摸的牌' }}</th>
                  <th>{{ meta.quickRefHead?.[2] ?? '满额张数' }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="(q, qi) in meta.quickRef" :key="qi">
                  <td>{{ q.shape }}</td>
                  <td>{{ q.tiles }}</td>
                  <td class="num">{{ q.count }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </template>
        <p class="notes-title">容易算错的地方</p>
        <ul class="tips">
          <li v-for="(n, ni) in meta.notes" :key="ni">{{ n }}</li>
        </ul>
      </div>
    </section>
  </aside>
</template>

<style scoped>
.side {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.side-card {
  border-radius: 16px;
  padding: 15px 17px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.side-card h3 {
  margin: 0 0 9px;
  font-size: 13.5px;
  color: var(--gold);
  letter-spacing: 0.04em;
}

.steps,
.tips {
  margin: 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--ink-dim);
}

.steps {
  margin-bottom: 6px;
}

.steps b,
.tips b {
  color: var(--ink);
}

.tips {
  margin-top: 9px;
}

.example {
  margin: 10px 0 0;
  padding: 9px 12px;
  border-radius: 10px;
  border: 1px solid var(--card-border);
  background: var(--card-soft);
  color: var(--ink);
  font-size: 12.5px;
  line-height: 1.7;
  white-space: pre-line;
}

.formula {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--ink);
}

.formula--card {
  margin-bottom: 10px;
  padding: 9px 12px;
  border-radius: 10px;
  background: var(--gold-bg);
  color: var(--gold);
  text-align: center;
  font-size: 13.5px;
  letter-spacing: 0.02em;
}

.table-wrap {
  margin-top: 7px;
  overflow-x: auto;
  border-radius: 10px;
  border: 1px solid var(--card-border);
}

.data-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 11.5px;
  line-height: 1.55;
}

.data-table th,
.data-table td {
  padding: 6px 8px;
  text-align: left;
  border-bottom: 1px solid var(--line);
  color: var(--ink-dim);
  vertical-align: top;
}

.data-table th {
  font-weight: 600;
  color: var(--ink);
  background: var(--card-soft);
}

.data-table td:first-child {
  color: var(--ink);
  font-weight: 600;
  white-space: nowrap;
}

.data-table tbody tr:last-child td {
  border-bottom: 0;
}

.data-table td.num {
  color: var(--gold);
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.notes-title {
  margin: 11px 0 0;
  font-size: 11.5px;
  font-weight: 700;
  letter-spacing: 0.04em;
  color: var(--ink-dim);
}

@media (min-width: 1001px) {
  .side {
    position: sticky;
    top: 14px;
    max-height: calc(100vh - 28px);
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
  }
}

@media (max-width: 720px) {
  .side-card {
    padding: 12px;
    border-radius: 14px;
  }
  .side-card h3 {
    display: none;
  }
  .fold-body .tips,
  .fold-body .steps {
    margin-top: 8px;
  }
  /* 在方法指导弹层里：直接展开全文，不再让用户点一次折叠 */
  .side--expanded .side-card h3 {
    display: block;
    margin-bottom: 8px;
  }
  .side--expanded .fold-head,
  .side--expanded .fold-toggle {
    display: none;
  }
  .side--expanded .fold-body {
    display: block;
  }
}
</style>
