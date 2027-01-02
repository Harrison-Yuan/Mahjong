<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import type { DrillFeedbackView, DrillQuestionView } from '../../api'
import { selectedRulesetDetail } from '../../composables/useRuleset'
import TileFace from '../common/TileFace.vue'
import DrillShantenBreakdown from './DrillShantenBreakdown.vue'

const props = defineProps<{
  feedback: DrillFeedbackView
  question: DrillQuestionView
  loading: boolean
  /** 本题作答的牌种索引：防守题用它标出「你选的」那一张 */
  lastAnswer?: number | null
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
const defenseFeedback = computed(() => props.feedback.defense)

const isCorrect = computed(
  () =>
    !!(
      shantenFeedback.value?.correct ||
      discardFeedback.value?.correct ||
      routeFeedback.value?.correct ||
      ukeireFeedback.value?.correct ||
      waitsFeedback.value?.correct ||
      fanFeedback.value?.correct ||
      readFeedback.value?.correct ||
      defenseFeedback.value?.correct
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
  if (defenseFeedback.value) {
    return `· 答案：打 ${defenseFeedback.value.answerTile.label}`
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
    defenseFeedback.value?.message ||
    '',
)

/** 防守题：答案依据（引擎没给理由时，答案牌就是各家的现物） */
const defenseReasons = computed(() => {
  const fb = defenseFeedback.value
  if (!fb) return ''
  return fb.answerReasons.join('；') || '答案牌是各家牌河里的现物'
})

const DEFENSE_SEATS = ['下家', '对家', '上家']

/** 危险度上色分档：≥75 危险 / ≥50 偏危险 / ≥30 中等 / 其余安全 */
function dangerClass(danger: number): string {
  if (danger >= 75) return 'danger--high'
  if (danger >= 50) return 'danger--mid'
  if (danger >= 30) return 'danger--low'
  return 'danger--safe'
}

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

/** 多搭取舍题：进张打平，判据要下钻到分块质量 */
const isMultiDiscard = computed(() => discardFeedback.value?.pattern === '多搭取舍')

/** 题面门槛提示：数值与开关读自当前规则预设，不写死 */
const gateBadge = computed(() => {
  const fb = fanFeedback.value
  if (!fb) return { text: '', ok: false }
  const d = selectedRulesetDetail.value
  const gate = d?.winGate.minFanByDiscard ?? 0
  const selfGate = d?.winGate.minFanBySelfDraw ?? 1
  if (props.question.selfDraw) {
    return { text: `自摸最低 ${selfGate} 番`, ok: fb.canWinBySelfDraw }
  }
  if (d && !d.winGate.passRequiredForLowFan) {
    return { text: `点胡最低 ${gate} 番`, ok: fb.canWinByDiscard }
  }
  if (props.question.hasPass) return { text: '有豆 · 点胡不限番', ok: true }
  return fb.canWinByDiscard
    ? { text: `无豆 · ≥${gate} 番可点胡`, ok: true }
    : { text: `无豆 · 不足 ${gate} 番只能自摸`, ok: false }
})

const gateNote = computed(() => {
  const d = selectedRulesetDetail.value
  if (!d) return ''
  const gate = d.winGate.minFanByDiscard
  const selfGate = d.winGate.minFanBySelfDraw
  if (!d.winGate.passRequiredForLowFan) {
    return `门槛：点胡需 ≥${gate} 番、自摸需 ≥${selfGate} 番（本预设未启用通行证门槛）。`
  }
  return d.gangGrantsPass
    ? `门槛：无豆时点胡需 ≥${gate} 番，自摸需 ≥${selfGate} 番；有豆（任意杠）点胡不限番。`
    : `门槛：点胡需 ≥${gate} 番，自摸需 ≥${selfGate} 番。`
})

const gateStepLabel = computed(() =>
  selectedRulesetDetail.value?.winGate.passRequiredForLowFan ? '点胡门槛' : '和牌门槛',
)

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

    <!-- 向听拆解：具体面子 / 搭子 / 将牌 / 富余块 / 未用牌 -->
    <DrillShantenBreakdown v-if="shantenFeedback" :fb="shantenFeedback" />

    <!-- 弃牌候选表 -->
    <div v-if="discardFeedback" class="candidates">
      <p class="method-note">
        <b>怎么选</b>：<template v-if="isMultiDiscard">搭子过剩时向听和进张都看不出差别，得先把牌拆成块——
        胡牌只要 4 面子 + 1 将共 5 块，多出来的那块就是富余块，先打它涉及的牌；
        两块一样差时比谁的重叠等张更多、谁还留着两头等的弹性。这就是「进张多 ≠ 更快」：块数满后，多出来的进张不再降向听。本题 {{ discardTrace }}。</template
        ><template v-else>逐张试打，打完变慢的直接淘汰 → 剩下的一样快时比能摸的牌谁更多 →
        还并列就比留下的搭子质量，拆掉最差的愚形（边张 < 嵌张 < 对子搭 < 两面）。
        但先记一条：块数（面子 + 搭子）满 4 块后，多出来的进张不再降向听——进张多 ≠ 更快，先数块数再比进张。本题
        {{ discardTrace }}。</template>
      </p>
      <div v-if="isMultiDiscard && discardFeedback.blockPlan.length" class="block-plan">
        <span class="block-plan-title">题面分块（前 5 块计入向听）</span>
        <ol class="block-plan-list">
          <li
            v-for="(line, li) in discardFeedback.blockPlan"
            :key="`plan-${li}`"
            :class="{ 'block-plan--surplus': line.startsWith('富余'), 'block-plan--verdict': line.includes('比五搭子多') }"
          >
            {{ line }}
          </li>
        </ol>
      </div>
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
        <label class="fold-head" for="fold-discard">
          逐张对比：打完向听 · 进张<template v-if="isMultiDiscard"> · 五块质量 · 富余 · 重叠</template> · 复合形
        </label>
        <div class="fold-body">
          <div v-if="discardFeedback.shapeNotes.length" class="shape-notes">
            <span class="shape-notes-title">手上的复合形（【角色｜口诀】+ 拆法）：先看块数满没满，再比进张</span>
            <p v-for="(n, ni) in discardFeedback.shapeNotes" :key="`dshape-${ni}`">{{ n }}</p>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>弃牌</th>
                  <th>打后</th>
                  <th>有效牌剩余</th>
                  <th v-if="isMultiDiscard">五块质量</th>
                  <th v-if="isMultiDiscard">富余块</th>
                  <th v-if="isMultiDiscard">重叠等张</th>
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
                  <td v-if="isMultiDiscard" class="num">{{ c.quality }}</td>
                  <td v-if="isMultiDiscard" class="num">{{ c.reserve || '—' }}</td>
                  <td v-if="isMultiDiscard" class="num">{{ c.overlap }}</td>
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
      <p class="route-note">
        注意：这里是账面枚数（4 − 自己已有），对手暗手里扣着的摸不到——墙里真值平均只有账面 ×0.58。
        估算自摸率时先把账面枚数打 0.58 折（详见「系统教学 → 听牌」的三口径实测）。
      </p>
    </div>

    <!-- 算番门槛：番种明细与门槛结论 -->
    <div v-if="fanFeedback" class="candidates">
      <p class="method-note">
        <b>怎么算</b>：先把这手牌说成一个名字 → 能合成更贵的名字就用贵的（低名不再重复计）→
        自摸等小项逐条加 → 最后比{{ gateStepLabel }}。本题 {{ fanTrace }}。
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
      <p class="route-note">{{ gateNote }}</p>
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

    <!-- 防守与收手：逐张危险度对比 + 答案依据 + 三家真实暗手 -->
    <div v-if="defenseFeedback" class="candidates">
      <p class="method-note">
        <b>答案依据</b>：{{ defenseReasons }}
      </p>
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>弃牌</th>
              <th>打后向听</th>
              <th>有效牌</th>
              <th>危险度</th>
              <th>分家放铳率</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="c in defenseFeedback.candidates"
              :key="c.tile.index"
              :class="{ 'row--best': c.isBest, 'row--chosen': c.tile.index === lastAnswer }"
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
                <span class="tag" :class="dangerClass(c.danger)">{{ c.danger }} · {{ c.dangerLabel }}</span>
              </td>
              <td>
                <span v-for="(p, si) in c.perSeat" :key="si" class="seat-cell">
                  {{ DEFENSE_SEATS[si] }} {{ p }}%
                  <span v-if="c.genbutsu[si]" class="tag tag--green">现物</span>
                </span>
              </td>
              <td>
                <span v-if="c.isBest" class="tag tag--gold">推荐</span>
                <span v-if="c.tile.index === lastAnswer" class="tag tag--green">你选的</span>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div class="read-reveals">
        <div
          v-for="(r, ri) in defenseFeedback.reveals"
          :key="`d-reveal-${ri}`"
          class="read-reveal"
          :class="{ 'read-reveal--best': r.shanten === 0 }"
        >
          <div class="read-opp-head">
            <b>{{ r.name }}</b>
            <span class="tag" :class="{ 'tag--gold': r.shanten === 0 }">
              {{ revealShantenLabel(r.shanten) }}
            </span>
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
          </div>
        </div>
      </div>
    </div>

    <div class="feedback-actions">
      <button type="button" class="act-btn" :disabled="loading" title="快捷键 Enter / N" @click="emit('next')">
        下一题 <kbd class="kbd">Enter</kbd>
      </button>
    </div>
  </div>
</template>

<style scoped src="../../styles/drill/feedback.css"></style>
