<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import type { DrillFeedbackView, DrillQuestionView } from '../../api'
import TileFace from '../TileFace.vue'
import DrillShantenBreakdown from './DrillShantenBreakdown.vue'

const props = defineProps<{
  feedback: DrillFeedbackView
  question: DrillQuestionView
  loading: boolean
}>()

const emit = defineEmits<{ (e: 'next'): void }>()

const rootEl = ref<HTMLElement | null>(null)

const shantenFeedback = computed(() => props.feedback.shanten)
const discardFeedback = computed(() => props.feedback.discard)
const routeFeedback = computed(() => props.feedback.route)
const ukeireFeedback = computed(() => props.feedback.ukeire)
const waitsFeedback = computed(() => props.feedback.waits)
const fanFeedback = computed(() => props.feedback.fan)
const readFeedback = computed(() => props.feedback.read)

const isCorrect = computed(
  () =>
    !!(
      shantenFeedback.value?.correct ||
      discardFeedback.value?.correct ||
      routeFeedback.value?.correct ||
      ukeireFeedback.value?.correct ||
      waitsFeedback.value?.correct ||
      fanFeedback.value?.correct ||
      readFeedback.value?.correct
    ),
)

function shantenLabel(n: number): string {
  if (n < 0) return '已和牌'
  if (n === 0) return '听牌（0 向听）'
  return `${n} 向听`
}

function revealShantenLabel(n: number): string {
  if (n < 0) return '已和牌'
  if (n === 0) return '已听牌（0 向听）'
  return `${n} 向听`
}

const feedbackTitle = computed(() => {
  if (shantenFeedback.value) {
    const exact = shantenFeedback.value.answerExact
    return `· 答案：${shantenLabel(exact)}${exact >= 4 ? '（4 向听以上）' : ''}`
  }
  if (discardFeedback.value) {
    const q = discardFeedback.value.quality
    return `· ${q === 'best' ? '最佳弃牌' : q === 'same_shanten' ? '向听正确但进张较少' : '向听退步'}`
  }
  if (routeFeedback.value) {
    return `· 应瞄准：${routeFeedback.value.targetLabel}（最快向听 ${routeFeedback.value.bestShanten}，改做：${routeFeedback.value.actionLabel}）`
  }
  if (ukeireFeedback.value) return `· 答案：${ukeireFeedback.value.answerTotal} 张有效牌`
  if (waitsFeedback.value) {
    const waits = waitsFeedback.value.waits.map((w) => w.tile.label).join('、')
    return `· 答案：听 ${waits}`
  }
  if (fanFeedback.value) return `· 答案：${fanFeedback.value.answerFan} 番`
  if (readFeedback.value) {
    const reveal = readFeedback.value.reveals[readFeedback.value.answerIndex]
    return `· 答案：${reveal?.name ?? ''}`
  }
  return ''
})

const feedbackMessage = computed(
  () =>
    shantenFeedback.value?.message ||
    discardFeedback.value?.message ||
    routeFeedback.value?.message ||
    ukeireFeedback.value?.message ||
    waitsFeedback.value?.message ||
    fanFeedback.value?.message ||
    readFeedback.value?.message ||
    '',
)

const fanKindLabel = computed(() => (fanFeedback.value && props.question.selfDraw ? '自摸' : '点胡'))

// 本题的算法过程：把方法逐步套到这道题上，学习者能照着复核
const ukeireTileNames = computed(() =>
  (ukeireFeedback.value?.effective ?? []).map((e) => e.tile.label).join('、'),
)

const ukeireTrace = computed(() => {
  const fb = ukeireFeedback.value
  if (!fb) return ''
  const parts = fb.effective.map((e) => `${e.tile.label} ${e.remaining} 张`)
  return `${parts.join(' ＋ ')} ＝ ${fb.answerTotal} 张`
})

const waitsTotal = computed(() =>
  (waitsFeedback.value?.waits ?? []).reduce((sum, w) => sum + w.remaining, 0),
)

const fanTrace = computed(() => {
  const sheet = fanFeedback.value?.sheet
  if (!sheet) return ''
  const additive = sheet.lines
    .filter((l) => l.kind === 'additive')
    .reduce((sum, l) => sum + l.value, 0)
  return `名目 ${sheet.mainFanTotal} 番，加小项 ${additive} 番，共 ${sheet.fanTotal} 番`
})

const discardTrace = computed(() => {
  const fb = discardFeedback.value
  if (!fb) return ''
  const names = fb.bestDiscards.map((t) => t.label).join('、')
  const bestUkeire = fb.candidates.find((c) => c.isBest)?.ukeireTotal ?? 0
  return `打 ${names} 最划算：仍是 ${fb.bestShanten} 向听，能摸的牌还有 ${bestUkeire} 张`
})

const gateBadge = computed(() => {
  const fb = fanFeedback.value
  if (!fb) return { text: '', ok: false }
  if (props.question.selfDraw) return { text: '自摸不限番', ok: true }
  if (props.question.hasPass) return { text: '有豆 · 点胡不限番', ok: true }
  return fb.canWinByDiscard
    ? { text: '无豆 · ≥5 番可点胡', ok: true }
    : { text: '无豆 · 不足 5 番只能自摸', ok: false }
})

onMounted(() => {
  // 手机上把“对/错 + 结论”滚到眼前，下一题按钮在底部操作坞随时可点
  rootEl.value?.scrollIntoView({ behavior: 'smooth', block: 'start' })
})
</script>

<template>
  <div ref="rootEl" class="feedback" :class="isCorrect ? 'feedback--ok' : 'feedback--bad'">
    <p class="feedback-title">
      {{ isCorrect ? '正确！' : '再想一想' }} {{ feedbackTitle }}
    </p>
    <p class="feedback-msg">
      {{ feedbackMessage }}
    </p>

    <!-- 向听拆解：具体面子 / 搭子 / 将牌 / 未用牌 -->
    <DrillShantenBreakdown v-if="shantenFeedback" :fb="shantenFeedback" />

    <!-- 弃牌候选表 -->
    <div v-if="discardFeedback" class="candidates">
      <p class="method-note">
        <b>怎么选</b>：逐张试打，打完变慢的直接淘汰 → 剩下的一样快时比能摸的牌谁更多 →
        还并列就留两面和连形。本题 {{ discardTrace }}。
      </p>
      <div class="candidate-head-row">
        <span>最优弃牌</span>
        <span class="best-chips">
          <span v-for="b in discardFeedback.bestDiscards" :key="b.index" class="wait-chip">
            <TileFace :index="b.index" :suit="b.suit" :rank="b.rank" size="xs" />
            {{ b.label }}
          </span>
        </span>
      </div>
      <div class="fold">
        <input id="fold-discard" class="fold-toggle" type="checkbox" />
        <label class="fold-head" for="fold-discard">逐张对比：打完向听 · 进张 · 复合形</label>
        <div class="fold-body">
          <div v-if="discardFeedback.shapeNotes.length" class="shape-notes">
            <span class="shape-notes-title">手上的复合形（别拆中间张）</span>
            <p v-for="(n, ni) in discardFeedback.shapeNotes" :key="`dshape-${ni}`">{{ n }}</p>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>弃牌</th>
                  <th>打后</th>
                  <th>有效牌剩余</th>
                  <th></th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="c in discardFeedback.candidates"
                  :key="c.tile.index"
                  :class="{
                    'row--best': c.isBest,
                    'row--chosen': c.tile.index === discardFeedback.chosen.tile.index,
                  }"
                >
                  <td>
                    <span class="tile-cell">
                      <TileFace :index="c.tile.index" :suit="c.tile.suit" :rank="c.tile.rank" size="xs" />
                      {{ c.tile.label }}
                    </span>
                  </td>
                  <td>{{ shantenLabel(c.shantenAfter) }}</td>
                  <td class="num">{{ c.ukeireTotal }} 张</td>
                  <td>
                    <span v-if="c.isBest" class="tag tag--gold">推荐</span>
                    <span
                      v-if="c.tile.index === discardFeedback.chosen.tile.index"
                      class="tag tag--green"
                    >
                      你选的
                    </span>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </div>

    <!-- 做牌路线评估表 -->
    <div v-if="routeFeedback" class="candidates fold">
      <input id="fold-route" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-route">四条路线对比（番值 · 向听 · 溢价）</label>
      <div class="fold-body">
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>路线</th>
                <th>番值</th>
                <th>专用向听</th>
                <th>承诺做</th>
                <th>顺其自然</th>
                <th>溢价（分/局）</th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="o in routeFeedback.options"
                :key="o.route"
                :class="{
                  'row--best': o.route === routeFeedback.target,
                  'row--chosen': o.route === routeFeedback.chosen,
                }"
              >
                <td>{{ o.label }}</td>
                <td class="num">{{ o.value }} 番</td>
                <td>{{ o.available ? `${o.distance} 向听` : '不成立' }}</td>
                <td class="num">{{ o.available ? `${o.arrivePct}%` : '—' }}</td>
                <td class="num">{{ o.available ? `${o.naturalPct}%` : '—' }}</td>
                <td class="num">{{ o.available ? o.edge.toFixed(1) : '—' }}</td>
                <td>
                  <span v-if="o.route === routeFeedback.target" class="tag tag--gold">应瞄准</span>
                  <span v-if="o.route === routeFeedback.action" class="tag">改做</span>
                  <span v-if="o.route === routeFeedback.chosen" class="tag tag--green">
                    你选的
                  </span>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
      <p class="route-note">
        判定规则：目标牌型 = 不慢于最快向听里番值最高的路线；但「瞄准」不等于「锁死」——
        专家口径实测的承诺溢价几乎全为负（只有清一色专用 ≤2 向听微正），
        不值得为任何大牌放弃碰牌与速度，七对顺其自然反而有更高的出现率。
      </p>
    </div>

    <!-- 数进张：有效牌明细 + 求和过程 -->
    <div v-if="ukeireFeedback" class="candidates">
      <p class="method-note">
        <b>怎么数</b>：打 {{ question.discard?.label ?? '' }} 后把差一张的半成品圈出来 → 要摸的牌列成清单（
        {{ ukeireFeedback.effective.length }} 种：{{ ukeireTileNames }}）→ 每种剩几张 = 4 − 已见张数，再加起来：
        {{ ukeireTrace }}
      </p>
      <div class="candidate-head-row">
        <span>有效牌明细（共 {{ ukeireFeedback.answerTotal }} 张）</span>
        <span class="best-chips">
          <span v-for="e in ukeireFeedback.effective" :key="e.tile.index" class="wait-chip">
            <TileFace :index="e.tile.index" :suit="e.tile.suit" :rank="e.tile.rank" size="xs" />
            {{ e.tile.label }} ×{{ e.remaining }}
          </span>
        </span>
      </div>
      <div class="candidate-head-row">
        <span>同样最优的弃牌</span>
        <span class="best-chips">
          <span v-for="b in ukeireFeedback.bestDiscards" :key="b.index" class="wait-chip">
            <TileFace :index="b.index" :suit="b.suit" :rank="b.rank" size="xs" />
            {{ b.label }}
          </span>
        </span>
      </div>
    </div>

    <!-- 听口识别：全部和牌张与剩余 -->
    <div v-if="waitsFeedback" class="candidates">
      <p class="method-note">
        <b>怎么找全</b>：先找出没配完的那处 → 按半成品写下和牌张 → 连着的牌多切几种试 →
        去重后逐张验证。本题 {{ waitsFeedback.waits.length }} 种和牌张，每张剩 = 4 − 已见，一共还能摸到
        {{ waitsTotal }} 张。
      </p>
      <div class="candidate-head-row">
        <span>全部和牌张</span>
        <span class="best-chips">
          <span v-for="w in waitsFeedback.waits" :key="w.tile.index" class="wait-chip">
            <TileFace :index="w.tile.index" :suit="w.tile.suit" :rank="w.tile.rank" size="xs" />
            {{ w.tile.label }} · 剩 {{ w.remaining }} 张
            <span
              v-if="waitsFeedback.missed.some((m) => m.index === w.tile.index)"
              class="tag tag--gold"
            >
              漏选
            </span>
          </span>
        </span>
      </div>
      <div v-if="waitsFeedback.extra.length" class="candidate-head-row">
        <span>多选的牌（不成和）</span>
        <span class="best-chips">
          <span v-for="x in waitsFeedback.extra" :key="x.index" class="wait-chip">
            <TileFace :index="x.index" :suit="x.suit" :rank="x.rank" size="xs" />
            {{ x.label }}
          </span>
        </span>
      </div>
    </div>

    <!-- 算番门槛：番种明细与门槛结论 -->
    <div v-if="fanFeedback" class="candidates">
      <p class="method-note">
        <b>怎么算</b>：先把这手牌说成一个名字 → 能合成更贵的名字就用贵的（低名不再重复计）→
        自摸等小项逐条加 → 最后比通行证门槛。本题 {{ fanTrace }}。
      </p>
      <div class="candidate-head-row">
        <span>
          算番单（{{ fanKindLabel }}）
          <span class="tag" :class="gateBadge.ok ? 'tag--gold' : ''">{{ gateBadge.text }}</span>
        </span>
        <span class="best-chips">
          <span class="tag tag--gold">共 {{ fanFeedback.answerFan }} 番</span>
        </span>
      </div>
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>番种</th>
              <th>番数</th>
              <th>说明</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="(l, li) in fanFeedback.sheet.lines" :key="li">
              <td>{{ l.label }}</td>
              <td class="num">{{ l.value }}</td>
              <td>{{ l.detail }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <p class="route-note">
        门槛：无豆时点胡需 ≥5 番（大对子及以上），自摸任意番型可胡；有豆（任意杠）点胡不限番。
      </p>
    </div>

    <!-- 对手推测：作答后揭示三家真实手牌 -->
    <div v-if="readFeedback" class="read-reveals">
      <div
        v-for="(r, ri) in readFeedback.reveals"
        :key="r.seat"
        class="read-reveal"
        :class="{ 'read-reveal--best': ri === readFeedback.answerIndex }"
      >
        <div class="read-opp-head">
          <b>{{ r.name }}</b>
          <span class="tag" :class="{ 'tag--gold': ri === readFeedback.answerIndex }">
            {{ revealShantenLabel(r.shanten) }}
          </span>
          <span v-if="r.declaredTing" class="tag">已报听</span>
          <span class="muted">读牌启发式：{{ r.tenpaiLabel }}（{{ r.tenpaiScore }}）</span>
        </div>
        <div class="decomp-groups">
          <TileFace
            v-for="(t, ti) in r.hand"
            :key="ti"
            :index="t.index"
            :suit="t.suit"
            :rank="t.rank"
            size="xs"
          />
          <span v-for="(m, mi) in r.melds" :key="`m-${mi}`" class="block-group block-group--meld">
            <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
            <span class="block-kind">{{ m.label }}</span>
          </span>
        </div>
        <p v-if="r.notes.length" class="route-note">{{ r.notes.join('；') }}</p>
      </div>
    </div>

    <div class="feedback-actions">
      <button type="button" class="act-btn" :disabled="loading" title="快捷键 Enter / N" @click="emit('next')">
        下一题 <kbd class="kbd">Enter</kbd>
      </button>
    </div>
  </div>
</template>

<style scoped>
.feedback {
  border-radius: 14px;
  padding: 12px 14px;
  display: flex;
  flex-direction: column;
  gap: 9px;
}

.feedback--ok {
  background: var(--ok-bg);
  border: 1px solid var(--ok-border);
}

.feedback--bad {
  background: var(--warn-bg);
  border: 1px solid var(--warn-border);
}

.feedback-title {
  margin: 0;
  font-size: 14px;
  font-weight: 700;
  color: var(--ink);
}

.feedback-msg {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--ink-dim);
}

.route-note {
  margin: 0;
  font-size: 11.5px;
  line-height: 1.55;
  color: var(--ink-dim);
}

.method-note {
  margin: 0;
  padding: 8px 11px;
  border-radius: 10px;
  border-left: 3px solid var(--gold);
  background: var(--gold-bg);
  font-size: 12px;
  line-height: 1.65;
  color: var(--ink);
}

.method-note b {
  color: var(--gold);
}

.candidates {
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.candidate-head-row {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  font-size: 12.5px;
  color: var(--ink);
}

.best-chips {
  display: inline-flex;
  gap: 5px;
  flex-wrap: wrap;
}

.wait-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 8px 2px 3px;
  border-radius: 999px;
  background: var(--line);
  font-size: 12px;
}

.table-wrap {
  overflow-x: auto;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card-soft);
}

.data-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12.5px;
}

.data-table th,
.data-table td {
  padding: 8px 10px;
  text-align: left;
  border-bottom: 1px solid var(--line);
  white-space: nowrap;
}

.data-table th {
  font-size: 11.5px;
  color: var(--ink-dim);
  font-weight: 600;
}

.data-table tbody tr:last-child td {
  border-bottom: 0;
}

.data-table td.num {
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}

.row--best {
  background: var(--ok-bg);
}

.row--chosen {
  outline: 1px solid var(--gold);
  outline-offset: -1px;
}

.tile-cell {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.read-reveals {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.read-reveal {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 10px;
  border-radius: 10px;
  border: 1px solid var(--card-border);
  background: var(--card);
}

.read-reveal--best {
  border-color: var(--gold);
  background: var(--card-soft);
}

.read-opp-head {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  font-size: 13px;
}

.feedback-actions {
  display: flex;
  justify-content: flex-end;
}

@media (max-width: 720px) {
  .feedback {
    padding: 10px 12px;
  }
  .feedback-actions {
    display: none;
  }
  .table-wrap {
    -webkit-overflow-scrolling: touch;
  }
}
</style>
