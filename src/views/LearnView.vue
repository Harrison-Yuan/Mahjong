<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  getCurriculum,
  type CurriculumView,
  type DrillKindKey,
  type ShapeGroupView,
  type TermView,
} from '../api'
import { useDrillProgress } from '../composables/useDrillProgress'
import { DRILL_KINDS } from '../components/drill/meta'
import LearnAdvancedChapter from '../components/learn/LearnAdvancedChapter.vue'
import LearnBasicsChapter from '../components/learn/LearnBasicsChapter.vue'
import LearnDecisionChapter from '../components/learn/LearnDecisionChapter.vue'
import LearnPatternsChapter from '../components/learn/LearnPatternsChapter.vue'
import LearnTenpaiChapter from '../components/learn/LearnTenpaiChapter.vue'
import LearnTermsChapter from '../components/learn/LearnTermsChapter.vue'
import LearnVariantCard from '../components/learn/LearnVariantCard.vue'
import {
  ensureRulesets,
  selectedRuleset,
  selectedRulesetDetail,
  selectedRulesetId,
} from '../composables/useRuleset'
import '../styles/learn/view-1.css'
import '../styles/learn/view-2.css'
import '../styles/learn/view-3.css'

type Chapter = 'terms' | 'basics' | 'patterns' | 'tenpai' | 'decision' | 'advanced'

const emit = defineEmits<{ (e: 'practice', kind?: DrillKindKey): void }>()

/** 章节标题里提到的规则要素随所选预设变化（没有通行证 / 鸡牌时不再列出来） */
const chapters = computed<Array<{ key: Chapter; title: string; subtitle: string }>>(() => {
  const d = selectedRulesetDetail.value
  const extras: string[] = []
  if (d?.requiresPassForRon || d?.gangGrantsPass) extras.push('通行证')
  if (d?.hasChicken) extras.push('鸡牌')
  const advancedSub = ['四条路线', ...extras, '胡过与防守'].join(' · ')
  return [
    { key: 'terms', title: '① 入门术语', subtitle: '12 个必学核心词 + 完整术语词典' },
    { key: 'basics', title: '② 打牌地基', subtitle: '五搭子 · 先定将 · 好形与愚形' },
    { key: 'patterns', title: '③ 胡牌牌型与番值', subtitle: '哪些牌最容易和、番值与门槛' },
    { key: 'tenpai', title: '④ 听口与下叫', subtitle: '听牌形状 + 10 万局实测数据' },
    { key: 'decision', title: '⑤ 切牌决策', subtitle: '留牌优先级 · 实战案例 · 复合形' },
    { key: 'advanced', title: '⑥ 做牌路线与高阶攻防', subtitle: advancedSub },
  ]
})

const curriculum = ref<CurriculumView | null>(null)
const chapter = ref<Chapter>('terms')
const loading = ref(false)
const error = ref<string | null>(null)

const progress = useDrillProgress(DRILL_KINDS)

/** 入门必学核心术语（其余术语收进折叠词典，避免第一章信息过载） */
const ESSENTIAL_TERM_IDS = new Set([
  'shunzi',
  'kezi',
  'jiang',
  'dazi',
  'guzhang',
  'fulu',
  'xiangting',
  'jinzhang',
  'tingpai',
  'zimo',
  'dianhu',
  'tongxingzheng',
])

const essentialTerms = computed<TermView[]>(() =>
  (curriculum.value?.terms ?? []).filter((t) => ESSENTIAL_TERM_IDS.has(t.id)),
)

const TERM_CATEGORY_ORDER = ['牌组基础', '向听与听牌', '对局与结算', '捉鸡特色', '防守黑话', '牌桌行话']

const termGroups = computed<Array<{ category: string; terms: TermView[] }>>(() => {
  const map = new Map<string, TermView[]>()
  for (const t of curriculum.value?.terms ?? []) {
    if (!map.has(t.category)) map.set(t.category, [])
    map.get(t.category)!.push(t)
  }
  const order = (cat: string) => {
    const i = TERM_CATEGORY_ORDER.indexOf(cat)
    return i === -1 ? TERM_CATEGORY_ORDER.length : i
  }
  return Array.from(map.entries())
    .map(([category, terms]) => ({ category, terms }))
    .sort((a, b) => order(a.category) - order(b.category))
})

// 分组结构见 api/learn.ts 的 ShapeGroupView：除了按家族聚合，还带上「同张数内谁进张更多」的名次
const shapeGroups = computed<ShapeGroupView[]>(() => {
  const map = new Map<string, ShapeGroupView>()
  for (const s of curriculum.value?.shapes ?? []) {
    if (!map.has(s.family)) {
      map.set(s.family, {
        family: s.family,
        name: s.familyName,
        items: [],
        ukeAvg: 0,
        priority: 9,
        role: s.role,
        variants: 0,
        size: s.ranks.length,
        rankInSize: 0,
        sizeCount: 0,
      })
    }
    map.get(s.family)!.items.push(s)
  }
  const groups = Array.from(map.values())
  for (const g of groups) {
    // 组内：出现概率降序 → 留牌优先级升序 → 有效进张降序（与引擎 catalog 同口径）
    g.items.sort(
      (a, b) =>
        (b.occurrencePct ?? -1) - (a.occurrencePct ?? -1) ||
        a.priority - b.priority ||
        b.ukeTiles - a.ukeTiles
    )
    g.ukeAvg = g.items.reduce((sum, s) => sum + s.ukeTiles, 0) / g.items.length
    g.variants = g.items.reduce((sum, s) => sum + s.variantCount, 0)
    g.priority = Math.min(...g.items.map((s) => s.priority))
    g.role = g.items.reduce((best, s) => (s.priority < best.priority ? s : best)).role
  }
  // 同张数之间才可比（5 张的形状当然比 3 张的进张多，跨档排名没有意义）
  for (const g of groups) {
    const peers = groups.filter((p) => p.size === g.size).sort((a, b) => b.ukeAvg - a.ukeAvg)
    g.rankInSize = peers.indexOf(g) + 1
    g.sizeCount = peers.length
  }
  // 组间：引擎图鉴已按实测出现概率降序，这里保持同口径（无实测数据的组垫底）
  const top = (g: ShapeGroupView) => Math.max(...g.items.map((s) => s.occurrencePct ?? -1), -1)
  return groups.sort((a, b) => top(b) - top(a))
})

async function load() {
  if (loading.value) return
  loading.value = true
  error.value = null
  try {
    await ensureRulesets().catch(() => {})
    curriculum.value = await getCurriculum(selectedRulesetId.value || null)
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

/** 顶栏切换规则预设后，整章教学内容按新预设计算（番值 / 门槛 / 策略文案同步） */
watch(selectedRulesetId, (next, prev) => {
  if (next && next !== prev) void load()
})

/* ---------- 桌面端：顺序阅读工作流 ---------- */
const contentEl = ref<HTMLElement | null>(null)
const chapterIndex = computed(() => chapters.value.findIndex((c) => c.key === chapter.value))
const prevChapter = computed(() => chapters.value[chapterIndex.value - 1] ?? null)
const nextChapter = computed(() => chapters.value[chapterIndex.value + 1] ?? null)

/** 切章后把正文滚到眼前，不必从上往下重新找 */
function scrollToContent() {
  requestAnimationFrame(() =>
    contentEl.value?.scrollIntoView({ behavior: 'smooth', block: 'start' }),
  )
}

function openChapter(k: Chapter) {
  if (chapter.value !== k) chapter.value = k
  scrollToContent()
}

function goChapter(delta: number) {
  const i = chapterIndex.value + delta
  if (i < 0 || i >= chapters.value.length) return
  chapter.value = chapters.value[i].key
  scrollToContent()
}

function onKeydown(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey || e.altKey) return
  const t = e.target as HTMLElement | null
  if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return
  if (e.key === 'ArrowLeft') {
    e.preventDefault()
    goChapter(-1)
  } else if (e.key === 'ArrowRight') {
    e.preventDefault()
    goChapter(1)
  }
}

onMounted(() => {
  void load()
  window.addEventListener('keydown', onKeydown)
})
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))
</script>

<template>
  <div class="learn">
    <section class="intro">
      <div>
        <p class="eyebrow">系统教学 · 由浅入深</p>
        <h2 class="intro-title">从术语到顶尖打法的成长路线</h2>
        <p class="intro-sub">
          核心术语 → 打牌地基 → 牌型番值 → 听口与下叫 → 切牌决策 → 做牌路线与高阶攻防。
        </p>
        <p v-if="curriculum" class="intro-rule">
          当前规则预设：<b>{{ curriculum.rulesetName }}</b>
          <span v-if="selectedRuleset"> · {{ selectedRuleset.summary }}</span>
        </p>
      </div>
      <nav class="chapter-tabs" aria-label="教学章节">
        <button
          v-for="c in chapters"
          :key="c.key"
          type="button"
          class="chapter-tab"
          :class="{ 'chapter-tab--active': chapter === c.key }"
          @click="openChapter(c.key)"
        >
          <b>{{ c.title }}</b>
          <span>{{ c.subtitle }}</span>
        </button>
      </nav>
    </section>

    <p v-if="error" class="error">加载失败：{{ error }}</p>

    <template v-if="curriculum">
      <LearnVariantCard :variant="curriculum.variant" />

      <div ref="contentEl" class="chapter-top" aria-hidden="true"></div>

      <LearnTermsChapter
        v-if="chapter === 'terms'"
        :essential-terms="essentialTerms"
        :term-groups="termGroups"
        :term-count="curriculum.terms.length"
      />
      <LearnBasicsChapter
        v-else-if="chapter === 'basics'"
        :basics="curriculum.basics"
        :mastered="progress.isMastered('ukeire')"
        @practice="emit('practice', $event)"
      />
      <LearnPatternsChapter
        v-else-if="chapter === 'patterns'"
        :stats="curriculum.stats"
        :patterns="curriculum.patterns"
        :mastered="progress.isMastered('fan')"
        @practice="emit('practice', $event)"
      />
      <LearnTenpaiChapter
        v-else-if="chapter === 'tenpai'"
        :wait-shapes="curriculum.waitShapes"
        :strategy="curriculum.tenpaiStrategy"
        :mastered="progress.isMastered('waits')"
        @practice="emit('practice', $event)"
      />
      <LearnDecisionChapter
        v-else-if="chapter === 'decision'"
        :priority-rules="curriculum.priorityRules"
        :role-guides="curriculum.roleGuides"
        :shape-case="curriculum.shapeCase"
        :shape-groups="shapeGroups"
        :mastered="progress.isMastered('discard')"
        @practice="emit('practice', $event)"
      />
      <LearnAdvancedChapter
        v-else-if="chapter === 'advanced'"
        :planning-lessons="curriculum.planningLessons"
        :strategies="curriculum.strategies"
        :mastered="progress.isMastered('route')"
        @practice="emit('practice', $event)"
      />

      <nav class="chapter-nav" aria-label="章节翻页">
        <button
          type="button"
          class="nav-btn"
          :disabled="!prevChapter"
          title="快捷键 ←"
          @click="goChapter(-1)"
        >
          <span class="nav-arrow">←</span>
          <span class="nav-text">
            <b>{{ prevChapter ? prevChapter.title : '已是第一章' }}</b>
            <span v-if="prevChapter" class="nav-sub">{{ prevChapter.subtitle }}</span>
          </span>
        </button>
        <span class="nav-progress">
          <b>{{ chapterIndex + 1 }} / {{ chapters.length }}</b>
          <span class="nav-track">
            <span class="nav-fill" :style="{ width: `${((chapterIndex + 1) / chapters.length) * 100}%` }" />
          </span>
        </span>
        <button
          type="button"
          class="nav-btn nav-btn--next"
          :disabled="!nextChapter"
          title="快捷键 →"
          @click="goChapter(1)"
        >
          <span class="nav-text">
            <b>{{ nextChapter ? nextChapter.title : '已学完全部章节' }}</b>
            <span v-if="nextChapter" class="nav-sub">{{ nextChapter.subtitle }}</span>
          </span>
          <span class="nav-arrow">→</span>
        </button>
      </nav>
    </template>

    <p v-else-if="loading" class="muted">正在准备教学内容…</p>
  </div>
</template>

