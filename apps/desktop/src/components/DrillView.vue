<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  answerDrill,
  nextDrill,
  type DrillFeedbackView,
  type DrillKindKey,
  type DrillQuestionView,
} from '../api'
import {
  CIRCLED,
  DRILL_KINDS,
  DRILL_META,
  ROUTE_OPTIONS,
  SHANTEN_OPTIONS,
} from './drill/meta'
import DrillPurposeCard from './drill/DrillPurposeCard.vue'
import DrillReviewCard from './drill/DrillReviewCard.vue'
import DrillOptionPanel from './drill/DrillOptionPanel.vue'
import DrillFeedbackPanel from './drill/DrillFeedbackPanel.vue'
import DrillSideNotes from './drill/DrillSideNotes.vue'
import TileFace from './TileFace.vue'
import {
  MASTERY_PCT,
  MASTERY_WINDOW,
  useDrillProgress,
  type WrongItem,
} from '../composables/useDrillProgress'

const props = withDefaults(defineProps<{ initialKind?: DrillKindKey }>(), {
  initialKind: 'shanten',
})

const kind = ref<DrillKindKey>(props.initialKind)
const question = ref<DrillQuestionView | null>(null)
const feedback = ref<DrillFeedbackView | null>(null)
const selectedTile = ref<number | null>(null)
const waitsSelected = ref<number[]>([])
const lastAnswer = ref<number | null>(null)
const loading = ref(false)
const error = ref<string | null>(null)
const guideOpen = ref(false)
const problemEl = ref<HTMLElement | null>(null)

const currentSeed = ref<number | null>(null)
const reviewing = ref(false)
const reviewQueue = ref<WrongItem[]>([])
const reviewTotal = ref(0)
const reviewCorrect = ref(0)
const reviewSummary = ref('')

const progress = useDrillProgress(DRILL_KINDS)
const { stats, dueCount, wrongTotal, recentAcc, isMastered } = progress

const masteryWindow = MASTERY_WINDOW
const masteryPct = MASTERY_PCT

function randomSeed(): number {
  return Math.floor(Math.random() * 0x7fffffff) + 1
}

const currentStats = computed(() => stats[kind.value])
const currentMeta = computed(() => DRILL_META.find((d) => d.key === kind.value) ?? DRILL_META[0])
const currentIndex = computed(() => Math.max(0, DRILL_META.findIndex((d) => d.key === kind.value)))
const currentRecentAcc = computed(() => recentAcc(kind.value))
const currentMastered = computed(() => isMastered(kind.value))
const recommendedKey = computed<DrillKindKey | null>(() => {
  const next = DRILL_META.find((m) => !isMastered(m.key))
  return next ? next.key : null
})
const suggestPrevMeta = computed(() => {
  if (currentMastered.value) return null
  return DRILL_META.slice(0, currentIndex.value).find((m) => !isMastered(m.key)) ?? null
})
const suggestPrevIndex = computed(() => {
  const meta = suggestPrevMeta.value
  return meta ? DRILL_META.findIndex((d) => d.key === meta.key) : -1
})

const accuracy = computed(() =>
  currentStats.value.total === 0
    ? 0
    : Math.round((currentStats.value.correct / currentStats.value.total) * 100),
)
const answered = computed(() => feedback.value !== null)
const reviewProgress = computed(() => reviewTotal.value - reviewQueue.value.length + 1)

async function fetchQuestion(qkind: DrillKindKey, seed?: number) {
  if (loading.value) return
  loading.value = true
  error.value = null
  feedback.value = null
  selectedTile.value = null
  waitsSelected.value = []
  lastAnswer.value = null
  try {
    currentSeed.value = seed ?? randomSeed()
    question.value = await nextDrill(qkind, currentSeed.value)
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

/** 新题加载完成后把题目滚回视野顶部，避免还要手动往上滑 */
function scrollToProblem() {
  requestAnimationFrame(() => problemEl.value?.scrollIntoView({ behavior: 'smooth', block: 'start' }))
}

/** 普通练习入口：退出错题复习，按当前题型随机出新题 */
async function loadQuestion(scroll = false) {
  reviewing.value = false
  reviewQueue.value = []
  reviewSummary.value = ''
  await fetchQuestion(kind.value)
  if (scroll) scrollToProblem()
}

function switchKind(k: DrillKindKey) {
  if (kind.value === k && !reviewing.value) return
  kind.value = k
  void loadQuestion(true)
}

/** 带 seed 重新出错的同一道题（错题复习保证原题复现） */
async function loadReviewItem(item: WrongItem, scroll = false) {
  kind.value = item.kind
  await fetchQuestion(item.kind, item.seed)
  if (scroll) scrollToProblem()
}

function startReview() {
  progress.refreshClock()
  const due = progress.dueReviews()
  if (!due.length) return
  reviewSummary.value = ''
  reviewing.value = true
  reviewQueue.value = due
  reviewTotal.value = due.length
  reviewCorrect.value = 0
  void loadReviewItem(due[0], true)
}

/** 复习队列走完：出新题并保留本轮复习总结 */
async function finishReview(summary: string) {
  reviewing.value = false
  reviewQueue.value = []
  await fetchQuestion(kind.value)
  reviewSummary.value = summary
  scrollToProblem()
}

/** 作答后「下一题」：复习模式推进队列，普通模式出新题 */
function nextQuestion() {
  if (reviewing.value && reviewQueue.value.length) {
    reviewQueue.value = reviewQueue.value.slice(1)
    if (reviewQueue.value.length) {
      void loadReviewItem(reviewQueue.value[0], true)
    } else {
      void finishReview(
        `本轮错题复习结束：答对 ${reviewCorrect.value} / ${reviewTotal.value} 题，未通过的题已重新排期。`,
      )
    }
    return
  }
  void loadQuestion(true)
}

/** 换一题 / 跳过：复习模式跳过当前题（保留原排期），普通模式直接出新题 */
function skipQuestion() {
  if (reviewing.value) {
    reviewQueue.value = reviewQueue.value.slice(1)
    if (reviewQueue.value.length) {
      void loadReviewItem(reviewQueue.value[0], true)
    } else {
      void finishReview(`本轮错题复习结束：答对 ${reviewCorrect.value} / ${reviewTotal.value} 题。`)
    }
    return
  }
  void loadQuestion(true)
}

function isFeedbackCorrect(fb: DrillFeedbackView): boolean {
  return !!(
    fb.shanten?.correct ||
    fb.discard?.correct ||
    fb.route?.correct ||
    fb.ukeire?.correct ||
    fb.waits?.correct ||
    fb.fan?.correct ||
    fb.read?.correct
  )
}

async function submitAnswer(answer: number) {
  if (loading.value || feedback.value) return
  loading.value = true
  error.value = null
  lastAnswer.value = answer
  try {
    const fb = await answerDrill(answer)
    feedback.value = fb
    const correct = isFeedbackCorrect(fb)
    if (correct && reviewing.value) reviewCorrect.value += 1
    const reviewItem = reviewing.value && reviewQueue.value.length ? reviewQueue.value[0] : null
    progress.recordAnswer(kind.value, correct, currentSeed.value, reviewItem)
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

/** 选弃牌：点一张就作答，不再要求二次确认 */
function pickDiscard(index: number) {
  if (answered.value || loading.value) return
  selectedTile.value = index
  void submitAnswer(index)
}

function moveSelection(delta: number) {
  const tiles = question.value?.tiles ?? []
  if (!tiles.length) return
  const pos = tiles.findIndex((t) => t.index === selectedTile.value)
  const next =
    pos === -1 ? (delta > 0 ? 0 : tiles.length - 1) : (pos + delta + tiles.length) % tiles.length
  selectedTile.value = tiles[next].index
}

function submitDiscard() {
  if (selectedTile.value === null) return
  void submitAnswer(selectedTile.value)
}

function toggleWaitTile(index: number) {
  if (answered.value || loading.value) return
  const pos = waitsSelected.value.indexOf(index)
  if (pos === -1) waitsSelected.value.push(index)
  else waitsSelected.value.splice(pos, 1)
}

function submitWaits() {
  if (!waitsSelected.value.length) return
  const mask = waitsSelected.value.reduce((acc, i) => acc | (1 << i), 0)
  void submitAnswer(mask >>> 0)
}

// 桌面端键盘流：数字键选项、左右键选牌、Enter 确认、N 换题
function optionCount(): number {
  if (answered.value) return 0
  switch (kind.value) {
    case 'discard':
    case 'waits':
      return 0
    case 'route':
      return ROUTE_OPTIONS.length
    case 'read':
      return question.value?.opponents.length ?? 0
    case 'ukeire':
    case 'fan':
      return question.value?.options.length ?? 0
    default:
      return SHANTEN_OPTIONS.length
  }
}

function submitOption(i: number) {
  const q = question.value
  if (!q) return
  switch (kind.value) {
    case 'route':
      void submitAnswer(ROUTE_OPTIONS[i].idx)
      break
    case 'ukeire':
    case 'fan':
      if (q.options[i] !== undefined) void submitAnswer(q.options[i])
      break
    case 'read':
      void submitAnswer(i)
      break
    default:
      void submitAnswer(SHANTEN_OPTIONS[i].bucket)
  }
}

function onKeydown(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey || e.altKey) return
  const t = e.target as HTMLElement | null
  if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return
  if (!question.value) return

  const n = optionCount()
  if (n && /^[1-9]$/.test(e.key)) {
    const i = Number(e.key) - 1
    if (i < n) {
      e.preventDefault()
      submitOption(i)
    }
    return
  }
  if (e.key === 'n' || e.key === 'N') {
    e.preventDefault()
    skipQuestion()
    return
  }
  if (e.key === 'Enter') {
    e.preventDefault()
    if (answered.value) nextQuestion()
    else if (kind.value === 'discard' && selectedTile.value !== null) submitDiscard()
    else if (kind.value === 'waits' && waitsSelected.value.length) submitWaits()
    return
  }
  if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && kind.value === 'discard') {
    e.preventDefault()
    moveSelection(e.key === 'ArrowLeft' ? -1 : 1)
  }
}

onMounted(() => {
  progress.refreshClock()
  void loadQuestion()
  window.addEventListener('keydown', onKeydown)
})
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))
</script>

<template>
  <div class="drill">
    <header class="drill-head">
      <div>
        <p class="eyebrow">专项练习 · 成长路径</p>
        <h2 class="drill-title">按成长路径练：向听 → 进张 → 切牌 → 听口 → 路线 → 算番 → 读牌</h2>
        <p class="drill-sub">
          建议按 ①→⑦ 的顺序练：先看懂手牌结构，再算清进张，然后练切牌与听口，接着学做牌取舍与算番门槛，最后读对手。
          每个专项都像向听公式一样给出可照算的步骤（右侧方法栏 / 「方法指导」），每题都有引擎拆解，并标注题型。
        </p>
      </div>
      <div class="mode-tabs">
        <button
          v-for="(m, mi) in DRILL_META"
          :key="m.key"
          type="button"
          class="mode-tab"
          :class="{ 'mode-tab--active': kind === m.key }"
          :title="m.goal"
          @click="switchKind(m.key)"
        >
          {{ CIRCLED[mi] }} {{ m.tab }}
          <span v-if="isMastered(m.key)" class="tab-badge tab-badge--ok" title="近 10 题正确率 ≥ 90%">✓</span>
          <span v-else-if="m.key === recommendedKey" class="tab-badge" title="按成长路径建议下一步练这个">推荐</span>
        </button>
      </div>
    </header>

    <!-- 当前训练的目的与意义 -->
    <DrillPurposeCard
      class="drill-purpose"
      :meta="currentMeta"
      :index="currentIndex"
      :total="DRILL_META.length"
      :mastered="currentMastered"
      :recent-acc="currentRecentAcc"
      :recent-count="currentStats.recent.length"
      :suggest-meta="suggestPrevMeta"
      :suggest-index="suggestPrevIndex"
      :window="masteryWindow"
      :pct="masteryPct"
    />

    <!-- 错题复习（间隔重复 1 / 3 / 7 天） -->
    <DrillReviewCard
      class="drill-review"
      :reviewing="reviewing"
      :wrong-total="wrongTotal"
      :due-count="dueCount"
      :review-progress="reviewProgress"
      :review-total="reviewTotal"
      :review-correct="reviewCorrect"
      :tab-name="currentMeta.tab"
      :loading="loading"
      :summary="reviewSummary"
      @start="startReview"
      @skip="skipQuestion"
    />

    <p v-if="error" class="error">出错了：{{ error }}</p>

    <div class="drill-layout">
      <section ref="problemEl" class="problem-card">
        <div class="problem-head">
          <div class="problem-meta">
            <span class="pill">已练 <b>{{ currentStats.total }}</b> 题</span>
            <span class="pill">正确率 <b>{{ accuracy }}%</b></span>
            <span class="pill pill--gold">连对 <b>{{ currentStats.streak }}</b></span>
            <span class="pill">最佳连对 <b>{{ currentStats.bestStreak }}</b></span>
          </div>
          <div class="problem-actions">
            <button type="button" class="btn-ghost guide-btn" @click="guideOpen = true">
              方法指导
            </button>
            <button type="button" class="btn-ghost" :disabled="loading" title="快捷键 N" @click="skipQuestion">
              {{ reviewing ? '跳过' : question ? '换一题' : '加载中…' }} <kbd class="kbd">N</kbd>
            </button>
          </div>
        </div>

        <template v-if="question">
          <p v-if="question.pattern" class="question-pattern">
            <span class="tag tag--gold">题型 · {{ question.pattern }}</span>
          </p>
          <p class="prompt">
            <template v-if="kind === 'shanten'">
              下面这手 13 张牌是几向听？（0 向听 = 已经听牌）
            </template>
            <template v-else-if="kind === 'route'">
              下面这手 13 张牌最适合瞄准哪个牌型？（看对子、同花色与专用向听是否拖慢速度）
            </template>
            <template v-else-if="kind === 'ukeire'">
              下面这手 14 张牌，打掉
              <b>{{ question.discard?.label ?? '' }}</b>
              后，还剩多少张有效牌（摸到就能从 1 向听降到听牌的牌）？
            </template>
            <template v-else-if="kind === 'waits'">
              下面这手 13 张牌已经下叫（听牌），请选出<b>全部</b>能和牌的牌（可多选）。
            </template>
            <template v-else-if="kind === 'fan'">
              下面这手牌已经和牌：和牌张
              <b>{{ question.winTile?.label ?? '' }}</b>
              ，口径为
              <b>{{ question.selfDraw ? '自摸' : '点胡' }} · {{ question.hasPass ? '有豆（通行证）' : '无豆' }}</b>
              。这一手共几番？
            </template>
            <template v-else-if="kind === 'read'">
              中盘（牌墙剩 {{ question.wallRemaining }} 张，已打 {{ question.discardsTotal }} 张），
              下面这手 14 张是你的手牌。只根据三家对手的<b>牌河与副露</b>推测：谁的手牌最接近听牌？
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
              @click="pickDiscard(t.index)"
            >
              <TileFace :index="t.index" :suit="t.suit" :rank="t.rank" size="l" />
            </button>
          </div>

          <DrillOptionPanel
            :kind="kind"
            :question="question"
            :feedback="feedback"
            :answered="answered"
            :loading="loading"
            :selected-tile="selectedTile"
            :last-answer="lastAnswer"
            :waits-selected="waitsSelected"
            @submit="submitAnswer"
            @toggle-wait="toggleWaitTile"
          />

          <DrillFeedbackPanel
            v-if="feedback"
            :feedback="feedback"
            :question="question"
            :loading="loading"
            @next="nextQuestion"
          />
        </template>
      </section>

      <DrillSideNotes class="drill-guide" :kind="kind" />
    </div>

    <!-- 手机底部操作坞：答题确认 / 下一题永远在拇指区 -->
    <div
      class="drill-dock"
      :class="{ 'drill-dock--show': answered || kind === 'discard' || kind === 'waits' }"
    >
      <button
        v-if="answered"
        type="button"
        class="act-btn dock-btn"
        :disabled="loading"
        @click="nextQuestion"
      >
        下一题 →
      </button>
      <template v-else-if="kind === 'waits'">
        <button
          v-if="waitsSelected.length"
          type="button"
          class="act-btn dock-btn"
          :disabled="loading"
          @click="submitWaits"
        >
          确认和牌张（{{ waitsSelected.length }} 张）
        </button>
        <span v-else class="dock-hint">点选所有能和牌的牌（可多选）</span>
      </template>
      <template v-else>
        <span class="dock-hint">
          {{ loading ? '提交中…' : '点击上方手牌即可作答（点一次直接出牌）' }}
        </span>
      </template>
    </div>

    <!-- 方法指导就近呼出：手机 / 平板不用往下翻侧栏 -->
    <div v-if="guideOpen" class="guide-modal" @click.self="guideOpen = false">
      <div class="guide-sheet" role="dialog" aria-label="方法指导">
        <header class="guide-head">
          <b>{{ currentMeta.tab }} · 方法指导</b>
          <button type="button" class="btn-ghost" @click="guideOpen = false">收起</button>
        </header>
        <DrillSideNotes :kind="kind" expanded />
      </div>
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

.tab-badge {
  margin-left: 5px;
  padding: 1px 5px;
  border-radius: 6px;
  background: var(--card-border);
  color: var(--ink-dim);
  font-size: 10.5px;
  font-weight: 600;
}

.tab-badge--ok {
  background: var(--ok-bg);
  color: var(--ok-border);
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

.problem-card {
  border-radius: 16px;
  padding: 15px 17px;
  background: radial-gradient(ellipse at 50% 0%, #e3efe5, #fbf8ef 72%);
  border: 1px solid var(--felt-border);
  display: flex;
  flex-direction: column;
  gap: 12px;
  scroll-margin-top: 10px;
}

.problem-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.problem-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.guide-btn {
  display: none;
}

.guide-modal {
  display: none;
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

.prompt {
  margin: 0;
  font-size: 13.5px;
  color: var(--ink);
  line-height: 1.6;
}

.question-pattern {
  margin: 0 0 6px;
}

.hand {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  justify-content: center;
  padding: 8px 0 2px;
}

.drill-dock {
  display: none;
}

@media (max-width: 1000px) {
  .drill-layout {
    grid-template-columns: minmax(0, 1fr);
  }
  /* 平板 / 手机：方法指导改为就近呼出，不再占题目下方长文 */
  .drill-guide {
    display: none;
  }
  .guide-btn {
    display: inline-flex;
    align-items: center;
  }
  .guide-modal {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    background: rgba(38, 32, 20, 0.42);
    backdrop-filter: blur(3px);
    -webkit-backdrop-filter: blur(3px);
  }
  .guide-sheet {
    width: 100%;
    max-width: 620px;
    max-height: 82vh;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 12px 12px calc(20px + var(--safe-bottom));
    border-radius: 18px 18px 0 0;
    background: var(--bg-1);
    border-top: 1px solid var(--gold-border);
    box-shadow: 0 -12px 34px rgba(60, 45, 15, 0.28);
  }
  .guide-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
    font-size: 14px;
  }
}

@media (min-width: 1001px) {
  /* 14 张牌一行排开，选弃牌时能整体比较 */
  .hand {
    --tile-l: 46px;
    gap: 4px;
  }
}

@media (max-width: 720px) {
  .drill {
    gap: 10px;
    padding-bottom: 92px;
  }
  /* 先做题：题目置顶，训练说明 / 错题复习放后面 */
  .drill-head {
    order: 0;
  }
  .drill-layout {
    order: 1;
  }
  .drill-purpose {
    order: 2;
  }
  .drill-review {
    order: 3;
  }
  .drill-head {
    align-items: stretch;
    gap: 6px;
  }
  .drill-head .eyebrow,
  .drill-sub {
    display: none;
  }
  .drill-title {
    margin: 2px 0 8px;
    font-size: 16px;
  }
  .drill-dock--show {
    position: fixed;
    left: 0;
    right: 0;
    bottom: calc(52px + var(--safe-bottom));
    z-index: 35;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 10px 14px;
    background: rgba(253, 250, 242, 0.97);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border-top: 1px solid var(--card-border);
  }
  .dock-btn {
    flex: 1;
    max-width: 420px;
    min-height: 46px;
    font-size: 15px;
  }
  .dock-hint {
    font-size: 12.5px;
    color: var(--ink-dim);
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
  .problem-card {
    padding: 12px;
    border-radius: 14px;
  }
}
</style>
