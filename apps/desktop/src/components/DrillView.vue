<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import TileFace from './TileFace.vue'
import {
  answerDrill,
  nextDrill,
  type DrillFeedbackView,
  type DrillKindKey,
  type DrillQuestionView,
} from '../api'

const SHANTEN_OPTIONS = [
  { bucket: 0, label: '听牌（0 向听）', desc: '已经下叫，只差和牌张' },
  { bucket: 1, label: '1 向听', desc: '再进一张有效牌即可听牌' },
  { bucket: 2, label: '2 向听', desc: '还差两步到听牌' },
  { bucket: 3, label: '3 向听', desc: '还差三步到听牌' },
  { bucket: 4, label: '4 向听以上', desc: '离听牌较远' },
]

// 顺序与核心 RouteKind::ALL 一致
const ROUTE_OPTIONS = [
  { idx: 0, key: 'ping_hu', label: '平胡速攻', desc: '最快听牌 · 1 番' },
  { idx: 1, key: 'qi_dui', label: '七对', desc: '7 个对子 · 10 番' },
  { idx: 2, key: 'da_dui_zi', label: '大对子', desc: '4 刻 + 将 · 5 番' },
  { idx: 3, key: 'qing_yi_se', label: '清一色', desc: '全同花色 · 10 番' },
]

interface ModeStats {
  total: number
  correct: number
  streak: number
  bestStreak: number
}

const props = withDefaults(defineProps<{ initialKind?: DrillKindKey }>(), {
  initialKind: 'shanten',
})

const kind = ref<DrillKindKey>(props.initialKind)
const question = ref<DrillQuestionView | null>(null)
const feedback = ref<DrillFeedbackView | null>(null)
const selectedTile = ref<number | null>(null)
const lastAnswer = ref<number | null>(null)
const loading = ref(false)
const error = ref<string | null>(null)

const stats = reactive<Record<DrillKindKey, ModeStats>>({
  shanten: { total: 0, correct: 0, streak: 0, bestStreak: 0 },
  discard: { total: 0, correct: 0, streak: 0, bestStreak: 0 },
  route: { total: 0, correct: 0, streak: 0, bestStreak: 0 },
})

const currentStats = computed(() => stats[kind.value])
const accuracy = computed(() =>
  currentStats.value.total === 0
    ? 0
    : Math.round((currentStats.value.correct / currentStats.value.total) * 100),
)
const answered = computed(() => feedback.value !== null)
const shantenFeedback = computed(() => feedback.value?.shanten ?? null)
const discardFeedback = computed(() => feedback.value?.discard ?? null)
const routeFeedback = computed(() => feedback.value?.route ?? null)
const isCorrect = computed(
  () =>
    !!(
      shantenFeedback.value?.correct ||
      discardFeedback.value?.correct ||
      routeFeedback.value?.correct
    ),
)

function shantenLabel(n: number): string {
  if (n < 0) return '已和牌'
  if (n === 0) return '听牌（0 向听）'
  return `${n} 向听`
}

async function loadQuestion() {
  if (loading.value) return
  loading.value = true
  error.value = null
  feedback.value = null
  selectedTile.value = null
  lastAnswer.value = null
  try {
    question.value = await nextDrill(kind.value)
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

function switchKind(k: DrillKindKey) {
  if (kind.value === k) return
  kind.value = k
  void loadQuestion()
}

async function submitAnswer(answer: number) {
  if (loading.value || feedback.value) return
  loading.value = true
  error.value = null
  lastAnswer.value = answer
  try {
    const fb = await answerDrill(answer)
    feedback.value = fb
    const correct = !!(fb.shanten?.correct || fb.discard?.correct || fb.route?.correct)
    const s = stats[kind.value]
    s.total += 1
    if (correct) {
      s.correct += 1
      s.streak += 1
      s.bestStreak = Math.max(s.bestStreak, s.streak)
    } else {
      s.streak = 0
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

function selectTile(index: number) {
  if (answered.value || loading.value) return
  selectedTile.value = selectedTile.value === index ? null : index
}

function submitDiscard() {
  if (selectedTile.value === null) return
  void submitAnswer(selectedTile.value)
}

onMounted(loadQuestion)
</script>

<template>
  <div class="drill">
    <header class="drill-head">
      <div>
        <p class="eyebrow">专项练习 · 新手训练</p>
        <h2 class="drill-title">向听 · 下叫 · 做牌路线训练</h2>
        <p class="drill-sub">
          先练“一眼看向听”，再练“选对弃牌最快下叫”，最后练“这手牌该做什么牌型”。每题都有引擎拆解。
        </p>
      </div>
      <div class="mode-tabs">
        <button
          type="button"
          class="mode-tab"
          :class="{ 'mode-tab--active': kind === 'shanten' }"
          @click="switchKind('shanten')"
        >
          ① 看向听数
        </button>
        <button
          type="button"
          class="mode-tab"
          :class="{ 'mode-tab--active': kind === 'discard' }"
          @click="switchKind('discard')"
        >
          ② 快速下叫（选弃牌）
        </button>
        <button
          type="button"
          class="mode-tab"
          :class="{ 'mode-tab--active': kind === 'route' }"
          @click="switchKind('route')"
        >
          ③ 做牌路线
        </button>
      </div>
    </header>

    <p v-if="error" class="error">出错了：{{ error }}</p>

    <div class="drill-layout">
      <section class="problem-card">
        <div class="problem-head">
          <div class="problem-meta">
            <span class="pill">已练 <b>{{ currentStats.total }}</b> 题</span>
            <span class="pill">正确率 <b>{{ accuracy }}%</b></span>
            <span class="pill pill--gold">连对 <b>{{ currentStats.streak }}</b></span>
            <span class="pill">最佳连对 <b>{{ currentStats.bestStreak }}</b></span>
          </div>
          <button type="button" class="btn-ghost" :disabled="loading" @click="loadQuestion">
            {{ question ? '换一题' : '加载中…' }}
          </button>
        </div>

        <template v-if="question">
          <p class="prompt">
            <template v-if="kind === 'shanten'">
              下面这手 13 张牌是几向听？（0 向听 = 已经听牌）
            </template>
            <template v-else-if="kind === 'route'">
              下面这手 13 张牌最适合瞄准哪个牌型？（看对子、同花色与专用向听是否拖慢速度）
            </template>
            <template v-else>
              下面这手 14 张牌，打哪一张能最快下叫 / 保持最快向听？（点击手牌选择）
            </template>
          </p>

          <div class="hand" :class="{ 'hand--pickable': kind === 'discard' && !answered }">
            <button
              v-for="(t, i) in question.tiles"
              :key="`${t.index}-${i}`"
              type="button"
              class="tile-btn"
              :class="{
                'tile-btn--selected': kind === 'discard' && selectedTile === t.index,
                'tile-btn--disabled': kind !== 'discard' || answered,
              }"
              :disabled="kind !== 'discard' || answered || loading"
              @click="selectTile(t.index)"
            >
              <TileFace :index="t.index" :suit="t.suit" :rank="t.rank" size="l" />
            </button>
          </div>

          <!-- 答题区：看向听 -->
          <div v-if="kind === 'shanten'" class="options">
            <button
              v-for="opt in SHANTEN_OPTIONS"
              :key="opt.bucket"
              type="button"
              class="option-btn"
              :class="{
                'option-btn--correct': answered && shantenFeedback?.answerBucket === opt.bucket,
                'option-btn--wrong':
                  answered && lastAnswer === opt.bucket && shantenFeedback?.answerBucket !== opt.bucket,
              }"
              :disabled="answered || loading"
              @click="submitAnswer(opt.bucket)"
            >
              <b>{{ opt.label }}</b>
              <span>{{ opt.desc }}</span>
            </button>
          </div>

          <!-- 答题区：做牌路线 -->
          <div v-else-if="kind === 'route'" class="route-options">
            <button
              v-for="opt in ROUTE_OPTIONS"
              :key="opt.key"
              type="button"
              class="route-btn"
              :class="{
                'route-btn--correct': answered && routeFeedback?.target === opt.key,
                'route-btn--wrong':
                  answered &&
                  routeFeedback?.chosen === opt.key &&
                  routeFeedback?.target !== opt.key,
              }"
              :disabled="answered || loading"
              @click="submitAnswer(opt.idx)"
            >
              <b>{{ opt.label }}</b>
              <span>{{ opt.desc }}</span>
            </button>
          </div>

          <!-- 答题区：选弃牌 -->
          <div v-else class="discard-submit">
            <button
              type="button"
              class="act-btn"
              :disabled="selectedTile === null || answered || loading"
              @click="submitDiscard"
            >
              打出这张
            </button>
            <span v-if="selectedTile === null && !answered" class="muted">先点击上方手牌选择要打出的牌</span>
          </div>

          <!-- 反馈 -->
          <div v-if="feedback" class="feedback" :class="isCorrect ? 'feedback--ok' : 'feedback--bad'">
            <p class="feedback-title">
              {{ isCorrect ? '正确！' : '再想一想' }}
              <template v-if="shantenFeedback">
                · 答案：{{ shantenLabel(shantenFeedback.answerExact) }}
                <template v-if="shantenFeedback.answerExact >= 4">（4 向听以上）</template>
              </template>
              <template v-if="discardFeedback">
                ·
                {{
                  discardFeedback.quality === 'best'
                    ? '最佳弃牌'
                    : discardFeedback.quality === 'same_shanten'
                      ? '向听正确但进张较少'
                      : '向听退步'
                }}
              </template>
              <template v-if="routeFeedback">
                · 应瞄准：{{ routeFeedback.targetLabel }}（最快向听 {{ routeFeedback.bestShanten }}，改做：{{ routeFeedback.actionLabel }}）
              </template>
            </p>
            <p class="feedback-msg">
              {{ shantenFeedback?.message || discardFeedback?.message || routeFeedback?.message }}
            </p>

            <!-- 向听拆解：具体面子 / 搭子 / 将牌 / 未用牌 -->
            <div v-if="shantenFeedback" class="breakdown">
              <div class="breakdown-chip">
                <span class="breakdown-num">{{ shantenFeedback.melds }}</span>
                <span>组面子</span>
              </div>
              <div class="breakdown-chip">
                <span class="breakdown-num">{{ shantenFeedback.taatsu }}</span>
                <span>组搭子</span>
              </div>
              <div class="breakdown-chip">
                <span class="breakdown-num">{{ shantenFeedback.pair }}</span>
                <span>对将牌</span>
              </div>
              <div class="formula">
                向听 = 8 − 2×{{ shantenFeedback.melds }} − {{ shantenFeedback.taatsu }} −
                {{ shantenFeedback.pair }} = {{ shantenFeedback.answerExact }}
              </div>
            </div>

            <div v-if="shantenFeedback" class="decomp">
              <div class="decomp-row">
                <span class="decomp-label">面子</span>
                <div class="decomp-groups">
                  <span v-if="!shantenFeedback.meldGroups.length" class="muted">无完整面子</span>
                  <span
                    v-for="(g, gi) in shantenFeedback.meldGroups"
                    :key="`meld-${gi}`"
                    class="block-group block-group--meld"
                  >
                    <TileFace
                      v-for="(t, ti) in g.tiles"
                      :key="ti"
                      :index="t.index"
                      :suit="t.suit"
                      :rank="t.rank"
                      size="xs"
                    />
                    <span class="block-kind">{{ g.kind }}</span>
                  </span>
                </div>
              </div>

              <div class="decomp-row">
                <span class="decomp-label">搭子</span>
                <div class="decomp-groups">
                  <span v-if="!shantenFeedback.taatsuGroups.length" class="muted">无搭子</span>
                  <span
                    v-for="(g, gi) in shantenFeedback.taatsuGroups"
                    :key="`taatsu-${gi}`"
                    class="block-group block-group--taatsu"
                  >
                    <TileFace
                      v-for="(t, ti) in g.tiles"
                      :key="ti"
                      :index="t.index"
                      :suit="t.suit"
                      :rank="t.rank"
                      size="xs"
                    />
                    <span class="block-kind">{{ g.kind }}</span>
                  </span>
                </div>
              </div>

              <div class="decomp-row">
                <span class="decomp-label">将牌</span>
                <div class="decomp-groups">
                  <span v-if="!shantenFeedback.pairGroup" class="muted">
                    无将牌（还差一对作将，p = 0）
                  </span>
                  <span v-else class="block-group block-group--pair">
                    <TileFace
                      v-for="(t, ti) in shantenFeedback.pairGroup"
                      :key="ti"
                      :index="t.index"
                      :suit="t.suit"
                      :rank="t.rank"
                      size="xs"
                    />
                    <span class="block-kind">作将</span>
                  </span>
                </div>
              </div>

              <div v-if="shantenFeedback.leftovers.length" class="decomp-row">
                <span class="decomp-label">未用牌</span>
                <div class="decomp-groups">
                  <TileFace
                    v-for="(t, ti) in shantenFeedback.leftovers"
                    :key="`left-${ti}`"
                    :index="t.index"
                    :suit="t.suit"
                    :rank="t.rank"
                    size="xs"
                  />
                  <span class="muted">按浮牌处理，不参与公式</span>
                </div>
              </div>

              <div v-if="shantenFeedback.shapeNotes.length" class="shape-notes">
                <span class="shape-notes-title">复合形取舍</span>
                <p v-for="(note, ni) in shantenFeedback.shapeNotes" :key="`note-${ni}`">
                  {{ note }}
                </p>
              </div>

              <p class="decomp-note">
                怎么算：① 每个完整面子（顺子 / 刻子）使向听减 2；② 每个搭子（两面 / 嵌张 / 边张 / 对子搭）减
                1；③ 有将牌再减 1。引擎枚举所有拆法，取向听最小的拆解（同分优先面子更多），代入公式 8 −
                2×面子 − 搭子 − 将。
              </p>
            </div>

            <!-- 弃牌候选表 -->
            <div v-if="discardFeedback" class="candidates">
              <div v-if="discardFeedback.shapeNotes.length" class="shape-notes">
                <span class="shape-notes-title">手上的复合形（别拆中间张）</span>
                <p v-for="(n, ni) in discardFeedback.shapeNotes" :key="`dshape-${ni}`">{{ n }}</p>
              </div>
              <div class="candidate-head-row">
                <span>最优弃牌</span>
                <span class="best-chips">
                  <span
                    v-for="b in discardFeedback.bestDiscards"
                    :key="b.index"
                    class="wait-chip"
                  >
                    <TileFace :index="b.index" :suit="b.suit" :rank="b.rank" size="xs" />
                    {{ b.label }}
                  </span>
                </span>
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
                          <TileFace
                            :index="c.tile.index"
                            :suit="c.tile.suit"
                            :rank="c.tile.rank"
                            size="xs"
                          />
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

            <!-- 做牌路线评估表 -->
            <div v-if="routeFeedback" class="candidates">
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
                      <td>
                        {{ o.available ? `${o.distance} 向听` : '不成立' }}
                      </td>
                      <td class="num">{{ o.available ? `${o.arrivePct}%` : '—' }}</td>
                      <td class="num">{{ o.available ? `${o.naturalPct}%` : '—' }}</td>
                      <td class="num">{{ o.available ? o.edge.toFixed(1) : '—' }}</td>
                      <td>
                        <span v-if="o.route === routeFeedback.target" class="tag tag--gold">
                          应瞄准
                        </span>
                        <span v-if="o.route === routeFeedback.action" class="tag">改做</span>
                        <span v-if="o.route === routeFeedback.chosen" class="tag tag--green">
                          你选的
                        </span>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
              <p class="route-note">
                判定规则：目标牌型 = 不慢于最快向听里番值最高的路线；但「瞄准」不等于「锁死」——
                只有自对弈实测的承诺溢价为正（清一色专用 3 向听以内）才值得为它放弃碰牌与速度，
                七对在任何向听锁死都是亏的，顺其自然反而有更高的出现率。
              </p>
            </div>

            <div class="feedback-actions">
              <button type="button" class="act-btn" :disabled="loading" @click="loadQuestion">
                下一题
              </button>
            </div>
          </div>
        </template>
      </section>

      <aside class="side">
        <section class="side-card">
          <h3>新手三步数向听</h3>
          <ol class="steps">
            <li>
              <b>数面子</b>：手里的顺子、刻子（碰 / 杠也算）各算 1 组，记为 m。
            </li>
            <li>
              <b>数搭子</b>：还差 1 张成面子的两张牌（两面、嵌张、边张、对子搭），记为 t；
              面子 + 搭子最多凑 4 组。
            </li>
            <li>
              <b>数将牌</b>：有一对可作将就记 p = 1，没有记 0。
            </li>
          </ol>
          <div class="formula formula--card">向听 = 8 − 2×m − t − p</div>
          <ul class="tips">
            <li><b>0 向听</b> = 已经听牌（下叫）；<b>1 向听</b> = 再进一张有效牌就能听牌。</li>
            <li>先数完整面子，再看搭子；不要先纠结打哪张，结构看清了答案自然出来。</li>
            <li>有 4 对以上时再考虑七对路线（练习里先只出标准型题目）。</li>
          </ul>
        </section>

        <section v-if="kind === 'route'" class="side-card">
          <h3>做牌三步法</h3>
          <ol class="steps">
            <li><b>看结构</b>：对子多 → 七对 / 大对子；同花色多 → 清一色；散牌 → 平胡速攻。</li>
            <li><b>算差距</b>：目标牌型的专用向听不能比最快向听慢，否则先放弃（本练习按此判定目标）。</li>
            <li><b>算承诺成本</b>：20 万局自对弈实测——为大牌锁死牌型（不碰、不拆形）本身要付分，
              只有实测溢价为正才值得改做。</li>
          </ol>
          <ul class="tips">
            <li><b>七对</b>：起手 ≥5 对就把七对当目标，但<b>不要为它拒绝碰牌</b>：实测锁死七对每局亏
              4~14 分，而顺其自然本就有 25%（1 向听）的出现率；已 6 对听牌时才是真的做七对。</li>
            <li><b>大对子</b>：承诺做牌基本持平（-0.5 ~ +2 分/局）；碰牌顺就做，别为它硬拆两面。</li>
            <li><b>清一色</b>：唯一实测值得改做的路线，但要专用 ≤3 向听（同花色 ≥10 张）才有正溢价，
              4 向听以上强做每局亏 2~8 分。</li>
            <li><b>捉鸡</b>：能早下叫保听 > 有豆 / ≥5 番点胡 > 无豆平胡单靠自摸。</li>
          </ul>
        </section>

        <section v-else class="side-card">
          <h3>快速下叫口诀</h3>
          <ul class="tips">
            <li><b>向听优先</b>：先保证打完后向听最小，再比进张。</li>
            <li><b>同向听比进张</b>：有效牌剩余张数越多，下叫和和牌概率越高（两面约 8 张，嵌张 / 边张 / 双碰 4 张）。</li>
            <li><b>小口诀</b>：先打孤张和边张，留住中张与两面；对子多了看七对，碰牌多了看大对子。</li>
            <li><b>无豆提醒</b>：捉鸡无通行证时平胡只能自摸，能杠就杠，或做 ≥5 番牌型（大对子 / 单钓 / 七对）。</li>
          </ul>
        </section>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.drill {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.drill-head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 14px;
  flex-wrap: wrap;
}

.eyebrow {
  margin: 0;
  font-size: 11.5px;
  letter-spacing: 0.14em;
  color: var(--gold);
}

.drill-title {
  margin: 4px 0;
  font-size: 22px;
}

.drill-sub {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--ink-dim);
}

.mode-tabs {
  display: inline-flex;
  padding: 3px;
  border-radius: 12px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  gap: 3px;
}

.mode-tab {
  padding: 8px 14px;
  border-radius: 9px;
  border: 0;
  background: transparent;
  color: var(--ink-dim);
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
}

.mode-tab--active {
  background: linear-gradient(180deg, #f0d28c, #c99b47);
  color: #2c1d04;
}

.error {
  margin: 0;
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger);
  font-size: 13px;
}

.drill-layout {
  display: grid;
  grid-template-columns: minmax(0, 1.7fr) minmax(280px, 1fr);
  gap: 14px;
  align-items: start;
}

.problem-card,
.side-card {
  border-radius: 16px;
  padding: 15px 17px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.problem-card {
  background: radial-gradient(ellipse at 50% 0%, #e3efe5, #fbf8ef 72%);
  border-color: var(--felt-border);
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.problem-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.problem-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
}

.pill {
  font-size: 12px;
  padding: 4px 10px;
  border-radius: 999px;
  background: rgba(255, 252, 244, 0.72);
  border: 1px solid var(--card-border);
  color: var(--ink-dim);
}

.pill b {
  color: var(--ink);
}

.pill--gold {
  color: var(--gold);
  border-color: var(--gold-border);
}

.btn-ghost {
  padding: 7px 14px;
  border-radius: 10px;
  border: 1px solid var(--card-border);
  background: var(--card);
  color: var(--ink);
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}

.btn-ghost:disabled {
  opacity: 0.6;
  cursor: default;
}

.prompt {
  margin: 0;
  font-size: 13.5px;
  color: var(--ink);
  line-height: 1.6;
}

.hand {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  justify-content: center;
  padding: 8px 0 2px;
}

.tile-btn {
  padding: 0;
  border: 0;
  background: none;
  border-radius: 8px;
  cursor: pointer;
  transition: transform 0.1s ease;
}

.tile-btn--disabled {
  cursor: default;
  opacity: 0.9;
}

.hand--pickable .tile-btn:hover {
  transform: translateY(-4px);
}

.tile-btn--selected {
  transform: translateY(-7px);
  outline: 2px solid var(--gold);
  outline-offset: 2px;
}

.options {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 8px;
}

.route-options {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
}

.route-btn {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  padding: 12px 8px;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card);
  color: var(--ink-dim);
  cursor: pointer;
  text-align: center;
}

.route-btn b {
  color: var(--ink);
  font-size: 14px;
}

.route-btn span {
  font-size: 11px;
  line-height: 1.35;
}

.route-btn:hover:not(:disabled) {
  border-color: var(--gold);
}

.route-btn:disabled {
  cursor: default;
}

.route-btn--correct {
  border-color: var(--ok-border);
  background: var(--ok-bg);
}

.route-btn--wrong {
  border-color: var(--danger-border);
  background: var(--danger-bg);
}

.route-note {
  margin: 0;
  font-size: 11.5px;
  line-height: 1.55;
  color: var(--ink-dim);
}

.option-btn {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 3px;
  padding: 10px 8px;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card);
  color: var(--ink-dim);
  cursor: pointer;
  text-align: center;
}

.option-btn b {
  color: var(--ink);
  font-size: 13px;
}

.option-btn span {
  font-size: 11px;
  line-height: 1.4;
}

.option-btn:hover:not(:disabled) {
  border-color: var(--gold);
}

.option-btn:disabled {
  cursor: default;
}

.option-btn--correct {
  border-color: var(--ok-border);
  background: var(--ok-bg);
}

.option-btn--wrong {
  border-color: var(--danger-border);
  background: var(--danger-bg);
}

.discard-submit {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  flex-wrap: wrap;
}

.act-btn {
  padding: 9px 20px;
  border-radius: 12px;
  border: 1px solid var(--gold-border);
  background: linear-gradient(180deg, #f1d494, #cb9c4a);
  color: #2c1d04;
  font-size: 14px;
  font-weight: 700;
  cursor: pointer;
}

.act-btn:disabled {
  opacity: 0.5;
  cursor: default;
}

.muted {
  color: var(--ink-dim);
  font-size: 12px;
}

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

.breakdown {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.breakdown-chip {
  display: flex;
  align-items: baseline;
  gap: 5px;
  padding: 5px 10px;
  border-radius: 10px;
  background: var(--line);
  font-size: 12px;
  color: var(--ink-dim);
}

.breakdown-num {
  font-size: 17px;
  font-weight: 800;
  color: var(--gold);
}

.formula {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--ink);
}

.decomp {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  border-radius: 12px;
  background: rgba(0, 0, 0, 0.22);
  border: 1px solid var(--card-border);
}

.decomp-row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
}

.decomp-label {
  flex: none;
  width: 48px;
  padding-top: 4px;
  font-size: 11.5px;
  font-weight: 700;
  color: var(--gold);
  letter-spacing: 0.04em;
}

.decomp-groups {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
  font-size: 12px;
}

.block-group {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 3px 7px 3px 3px;
  border-radius: 9px;
  background: rgba(255, 255, 255, 0.05);
  border: 1px solid var(--card-border);
}

.block-group--meld {
  border-color: rgba(87, 214, 141, 0.32);
}

.block-group--taatsu {
  border-color: rgba(226, 189, 114, 0.36);
}

.block-group--pair {
  border-color: rgba(140, 180, 255, 0.36);
}

.block-kind {
  font-size: 11px;
  font-weight: 700;
  color: var(--ink-dim);
  padding: 0 3px;
}

.decomp-note {
  margin: 2px 0 0;
  font-size: 11.5px;
  line-height: 1.65;
  color: var(--ink-dim);
}

.shape-notes {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 9px 12px;
  border-radius: 10px;
  background: rgba(226, 189, 114, 0.08);
  border: 1px solid rgba(226, 189, 114, 0.28);
}

.shape-notes-title {
  font-size: 11.5px;
  font-weight: 700;
  color: var(--gold);
  letter-spacing: 0.04em;
}

.shape-notes p {
  margin: 0;
  font-size: 12px;
  line-height: 1.65;
  color: var(--ink);
}

.formula--card {
  padding: 9px 12px;
  border-radius: 10px;
  background: var(--gold-bg);
  color: var(--gold);
  text-align: center;
  font-size: 14px;
  letter-spacing: 0.02em;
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

.tag {
  font-size: 11px;
  font-weight: 700;
  padding: 2px 6px;
  border-radius: 6px;
  margin-right: 4px;
}

.tag--gold {
  background: var(--gold-bg);
  color: var(--gold);
}

.tag--green {
  background: var(--ok-bg);
  color: var(--ok);
}

.feedback-actions {
  display: flex;
  justify-content: flex-end;
}

.side {
  display: flex;
  flex-direction: column;
  gap: 12px;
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
  margin-bottom: 10px;
}

.steps b,
.tips b {
  color: var(--ink);
}

.tips {
  margin-top: 9px;
}

@media (max-width: 1000px) {
  .drill-layout {
    grid-template-columns: minmax(0, 1fr);
  }
  .options,
  .route-options {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 720px) {
  .drill {
    gap: 10px;
  }
  .drill-head {
    align-items: stretch;
    gap: 8px;
  }
  .drill-title {
    font-size: 19px;
  }
  .mode-tabs {
    display: flex;
    width: 100%;
    overflow-x: auto;
    -webkit-overflow-scrolling: touch;
  }
  .mode-tab {
    flex: 0 0 auto;
    min-height: 40px;
    padding: 9px 12px;
    white-space: nowrap;
  }
  .problem-card,
  .side-card {
    padding: 12px;
    border-radius: 14px;
  }
  .options,
  .route-options {
    gap: 6px;
  }
  .option-btn,
  .route-btn {
    min-height: 48px;
    padding: 10px 6px;
  }
  .route-btn b {
    font-size: 13px;
  }
  .btn-ghost {
    min-height: 40px;
  }
  .act-btn {
    min-height: 44px;
    padding: 10px 18px;
  }
  .table-wrap {
    -webkit-overflow-scrolling: touch;
  }
  .feedback {
    padding: 10px 12px;
  }
}
</style>
