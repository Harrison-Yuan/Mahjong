<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  answerDrill,
  drillProfile,
  nextDrill,
  type DrillFeedbackView,
  type DrillKindKey,
  type DrillQuestionView,
  type StrengthProfileView,
} from '../api'
import {
  CIRCLED,
  DRILL_KINDS,
  SHANTEN_OPTIONS,
  buildDrillMeta,
  buildRouteOptions,
} from '../components/drill/meta'
import DrillPurposeCard from '../components/drill/DrillPurposeCard.vue'
import DrillReviewCard from '../components/drill/DrillReviewCard.vue'
import DrillOptionPanel from '../components/drill/DrillOptionPanel.vue'
import DrillProblemCard from '../components/drill/DrillProblemCard.vue'
import DrillSideNotes from '../components/drill/DrillSideNotes.vue'
import {
  MASTERY_PCT,
  MASTERY_WINDOW,
  useDrillProgress,
  type WrongItem,
} from '../composables/useDrillProgress'
import { drillLevel } from '../composables/useRank'
import {
  ensureRulesets,
  selectedRulesetDetail,
  selectedRulesetId,
} from '../composables/useRuleset'

const props = withDefaults(defineProps<{ initialKind?: DrillKindKey }>(), {
  initialKind: 'shanten',
})

const emit = defineEmits<{ (e: 'goto', mode: 'rank'): void }>()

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
/** 当前题目绑定的规则预设（判分 / 错题复习都按它复现原题） */
const questionRuleset = ref<string | null>(null)
const reviewing = ref(false)
const reviewQueue = ref<WrongItem[]>([])
const reviewTotal = ref(0)
const reviewCorrect = ref(0)
const reviewSummary = ref('')

const progress = useDrillProgress(DRILL_KINDS)
const { stats, dueCount, wrongTotal, recentAcc, isMastered } = progress

const masteryWindow = MASTERY_WINDOW
const masteryPct = MASTERY_PCT

/**
 * 出题强度：跟着已达成段位走（1..7）。
 * 复习走错题本里登记的档位，保证复现的是原题而不是同 seed 换难度后的另一副牌。
 */
const level = ref<number>(drillLevel.value)
/** 当前这道题实际用的强度档（recordAnswer 要按它入错题本） */
const questionLevel = ref<number>(drillLevel.value)
const profile = ref<StrengthProfileView | null>(null)

async function loadProfile(at: number) {
  try {
    profile.value = await drillProfile(at)
  } catch {
    profile.value = null
  }
}

function randomSeed(): number {
  return Math.floor(Math.random() * 0x7fffffff) + 1
}

/** 题型说明 / 路线选项都按当前规则预设生成（番值、门槛、鸡豆参数来自预设） */
const drillMetaList = computed(() => buildDrillMeta(selectedRulesetDetail.value))
const routeOptions = computed(() => buildRouteOptions(selectedRulesetDetail.value))

const currentStats = computed(() => stats[kind.value])
const currentMeta = computed(
  () => drillMetaList.value.find((d) => d.key === kind.value) ?? drillMetaList.value[0],
)
const currentIndex = computed(() =>
  Math.max(0, drillMetaList.value.findIndex((d) => d.key === kind.value)),
)
const currentRecentAcc = computed(() => recentAcc(kind.value))
const currentMastered = computed(() => isMastered(kind.value))
const recommendedKey = computed<DrillKindKey | null>(() => {
  const next = drillMetaList.value.find((m) => !isMastered(m.key))
  return next ? next.key : null
})
const suggestPrevMeta = computed(() => {
  if (currentMastered.value) return null
  return drillMetaList.value.slice(0, currentIndex.value).find((m) => !isMastered(m.key)) ?? null
})
const suggestPrevIndex = computed(() => {
  const meta = suggestPrevMeta.value
  return meta ? drillMetaList.value.findIndex((d) => d.key === meta.key) : -1
})

const accuracy = computed(() =>
  currentStats.value.total === 0
    ? 0
    : Math.round((currentStats.value.correct / currentStats.value.total) * 100),
)
const answered = computed(() => feedback.value !== null)
const reviewProgress = computed(() => reviewTotal.value - reviewQueue.value.length + 1)

async function fetchQuestion(
  qkind: DrillKindKey,
  seed?: number,
  at?: number,
  ruleset?: string | null,
) {
  if (loading.value) return
  loading.value = true
  error.value = null
  feedback.value = null
  selectedTile.value = null
  waitsSelected.value = []
  lastAnswer.value = null
  const useLevel = at ?? drillLevel.value
  try {
    await ensureRulesets().catch(() => {})
    const useRuleset = ruleset === undefined ? selectedRulesetId.value || null : ruleset
    currentSeed.value = seed ?? randomSeed()
    questionLevel.value = useLevel
    questionRuleset.value = useRuleset
    question.value = await nextDrill(qkind, currentSeed.value, useLevel, useRuleset)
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

/** 带 seed 重新出错的同一道题（错题复习保证原题复现，连强度档一起复原） */
async function loadReviewItem(item: WrongItem, scroll = false) {
  kind.value = item.kind
  // 旧错题没有 ruleset 字段：传 null 让引擎回落默认预设（即登记时的口径）
  await fetchQuestion(item.kind, item.seed, item.level ?? 4, item.ruleset ?? null)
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
    fb.read?.correct ||
    fb.defense?.correct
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
    progress.recordAnswer(
      kind.value,
      correct,
      currentSeed.value,
      reviewItem,
      questionLevel.value,
      questionRuleset.value,
    )
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

/** 点一张手牌即作答的题型：选弃牌与防守题共用同一套交互 */
function isTilePickKind(k: DrillKindKey): boolean {
  return k === 'discard' || k === 'defense'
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
    case 'defense':
    case 'waits':
      return 0
    case 'route':
      return routeOptions.value.length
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
      void submitAnswer(routeOptions.value[i].idx)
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
    else if (isTilePickKind(kind.value) && selectedTile.value !== null) submitDiscard()
    else if (kind.value === 'waits' && waitsSelected.value.length) submitWaits()
    return
  }
  if (isTilePickKind(kind.value) && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
    e.preventDefault()
    moveSelection(e.key === 'ArrowLeft' ? -1 : 1)
  }
}

onMounted(() => {
  progress.refreshClock()
  level.value = drillLevel.value
  void loadProfile(drillLevel.value)
  void loadQuestion()
  window.addEventListener('keydown', onKeydown)
})
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))

/** 段位变了（顶栏 chip 与这里要同步）：更新档位说明，下一题起就按新档出 */
watch(drillLevel, (next) => {
  if (next === level.value) return
  level.value = next
  void loadProfile(next)
})

/** 顶栏切换规则预设：未作答的题立即按新规则重出，已作答的保留反馈等下一题 */
watch(selectedRulesetId, (next, prev) => {
  if (!next || next === prev || reviewing.value) return
  if (!feedback.value) void loadQuestion()
})
</script>

<template>
  <div class="drill">
    <header class="drill-head">
      <div>
        <p class="eyebrow">专项练习 · 成长路径</p>
        <h2 class="drill-title">
          按成长路径练：向听 → 进张 → 切牌 → 听口 → 路线 → 算番 → 读牌 → 防守
        </h2>
        <p class="drill-sub">
          建议按 ①→⑧ 的顺序练：先看懂手牌结构，再算清进张，然后练切牌与听口，接着学做牌取舍与算番门槛，再读对手，最后练防守与收手。
          每个专项都像向听公式一样给出可照算的步骤（右侧方法栏 / 「方法指导」），每题都有引擎拆解，并标注题型。
        </p>
      </div>
      <div class="mode-tabs">
        <button
          v-for="(m, mi) in drillMetaList"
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

    <!-- 段位联动：这一档到底多出什么、先不碰什么，文案由引擎给出 -->
    <section class="level-bar" aria-label="当前出题强度">
      <div class="level-bar-head">
        <span class="level-chip">难度 第 {{ level }} 档</span>
        <b>{{ profile?.label || '按段位调节难度' }}</b>
        <button type="button" class="btn-ghost level-link" @click="emit('goto', 'rank')">
          看天梯 →
        </button>
      </div>
      <p v-if="profile" class="level-focus">多出这类题：{{ profile.focus }}</p>
      <p v-if="profile" class="level-skip">先不碰：{{ profile.skip }}</p>
      <p v-else class="level-skip">出题强度跟随你的段位（见习 → 巅峰 共 7 档），段位升了下一题就换档。</p>
    </section>

    <!-- 当前训练的目的与意义 -->
    <DrillPurposeCard
      class="drill-purpose"
      :meta="currentMeta"
      :index="currentIndex"
      :total="drillMetaList.length"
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
      <div ref="problemEl">
        <DrillProblemCard
          :kind="kind"
          :question="question"
          :feedback="feedback"
          :selected-tile="selectedTile"
          :waits-selected="waitsSelected"
          :last-answer="lastAnswer"
          :answered="answered"
          :loading="loading"
          :total="currentStats.total"
          :accuracy="accuracy"
          :streak="currentStats.streak"
          :best-streak="currentStats.bestStreak"
          :reviewing="reviewing"
          @skip="skipQuestion"
          @open-guide="guideOpen = true"
          @pick-discard="pickDiscard"
          @submit="submitAnswer"
          @toggle-wait="toggleWaitTile"
          @next="nextQuestion"
        />
      </div>

      <DrillSideNotes class="drill-guide" :kind="kind" />
    </div>

    <!-- 手机底部操作坞：答题确认 / 下一题永远在拇指区 -->
    <div
      class="drill-dock"
      :class="{ 'drill-dock--show': answered || isTilePickKind(kind) || kind === 'waits' }"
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

<style scoped src="../styles/drill/view.css"></style>
