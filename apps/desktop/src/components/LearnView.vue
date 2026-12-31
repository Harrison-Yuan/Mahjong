<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import TileFace from './TileFace.vue'
import {
  getCurriculum,
  type CurriculumView,
  type DrillKindKey,
  type ShapeGuideView,
  type TermView,
} from '../api'
import { useDrillProgress } from '../composables/useDrillProgress'
import { DRILL_KINDS } from './drill/meta'

type Chapter = 'terms' | 'basics' | 'patterns' | 'tenpai' | 'decision' | 'advanced'

const emit = defineEmits<{ (e: 'practice', kind?: DrillKindKey): void }>()

const CHAPTERS: Array<{ key: Chapter; title: string; subtitle: string }> = [
  { key: 'terms', title: '① 入门术语', subtitle: '12 个必学核心词 + 完整术语词典' },
  { key: 'basics', title: '② 打牌地基', subtitle: '五搭子 · 先定将 · 好形与愚形' },
  { key: 'patterns', title: '③ 胡牌牌型与番值', subtitle: '哪些牌最容易和、番值与门槛' },
  { key: 'tenpai', title: '④ 听口与下叫', subtitle: '听牌形状 + 10 万局实测数据' },
  { key: 'decision', title: '⑤ 切牌决策', subtitle: '留牌优先级 · 实战案例 · 复合形' },
  { key: 'advanced', title: '⑥ 做牌路线与高阶攻防', subtitle: '四条路线 · 通行证/鸡牌 · 胡过与防守' },
]

const curriculum = ref<CurriculumView | null>(null)
const chapter = ref<Chapter>('terms')
const loading = ref(false)
const error = ref<string | null>(null)

const progress = useDrillProgress(DRILL_KINDS)
function mastered(kind: DrillKindKey): boolean {
  return progress.isMastered(kind)
}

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

const shapeGroups = computed<Array<{ family: string; name: string; items: ShapeGuideView[] }>>(() => {
  const map = new Map<string, { family: string; name: string; items: ShapeGuideView[] }>()
  for (const s of curriculum.value?.shapes ?? []) {
    if (!map.has(s.family)) map.set(s.family, { family: s.family, name: s.familyName, items: [] })
    map.get(s.family)!.items.push(s)
  }
  return Array.from(map.values())
})

const shantenLabels = ['0 向听（已听）', '1 向听', '2 向听', '3 向听', '4+ 向听']

function stars(n: number): string {
  return '★'.repeat(Math.max(1, Math.min(5, n))) + '☆'.repeat(Math.max(0, 5 - n))
}

function maxShantenPct(): number {
  return Math.max(1, ...(curriculum.value?.stats.startShantenPct ?? [1]))
}

async function load() {
  if (loading.value) return
  loading.value = true
  error.value = null
  try {
    curriculum.value = await getCurriculum()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

/* ---------- 桌面端：顺序阅读工作流 ---------- */
const contentEl = ref<HTMLElement | null>(null)
const chapterIndex = computed(() => CHAPTERS.findIndex((c) => c.key === chapter.value))
const prevChapter = computed(() => CHAPTERS[chapterIndex.value - 1] ?? null)
const nextChapter = computed(() => CHAPTERS[chapterIndex.value + 1] ?? null)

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
  if (i < 0 || i >= CHAPTERS.length) return
  chapter.value = CHAPTERS[i].key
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
  <div class="learn" ref="learnEl">
    <section class="intro">
      <div>
        <p class="eyebrow">系统教学 · 由浅入深</p>
        <h2 class="intro-title">从术语到顶尖打法的成长路线</h2>
        <p class="intro-sub">
          核心术语 → 打牌地基 → 牌型番值 → 听口与下叫 → 切牌决策 → 做牌路线与高阶攻防。
        </p>
      </div>
      <nav class="chapter-tabs" aria-label="教学章节">
        <button
          v-for="c in CHAPTERS"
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
      <section class="variant-card">
        <header class="variant-head">
          <div>
            <p class="eyebrow">当前玩法 · {{ curriculum.variant.status }}</p>
            <h3 class="variant-name">{{ curriculum.variant.name }}</h3>
            <p class="variant-tile">{{ curriculum.variant.tileSet }}</p>
          </div>
          <div class="variant-stance">
            <span class="variant-stance-label">教学策略主线</span>
            <p>{{ curriculum.variant.stance }}</p>
          </div>
        </header>
        <div class="fold">
          <input id="fold-variant" class="fold-toggle" type="checkbox" />
          <label class="fold-head" for="fold-variant">规则关键点 · 教学重点 · 专属策略</label>
          <div class="fold-body">
        <div class="variant-grid">
          <div>
            <h4>规则关键点</h4>
            <ul class="planning-points">
              <li v-for="(r, i) in curriculum.variant.keyRules" :key="i">{{ r }}</li>
            </ul>
          </div>
          <div>
            <h4>当前教学重点</h4>
            <ul class="planning-points">
              <li v-for="(f, i) in curriculum.variant.teachingFocus" :key="i">{{ f }}</li>
            </ul>
          </div>
        </div>
        <details class="variant-more">
          <summary>玩法专属策略 · 防守提示 · 后续玩法路线图</summary>
          <div class="variant-grid variant-grid--three">
            <div>
              <h4>玩法专属策略</h4>
              <ul class="planning-points">
                <li v-for="(n, i) in curriculum.variant.variantNotes" :key="i">{{ n }}</li>
              </ul>
            </div>
            <div>
              <h4>防守与控损</h4>
              <ul class="planning-points">
                <li v-for="(n, i) in curriculum.variant.defenseNotes" :key="i">{{ n }}</li>
              </ul>
            </div>
            <div>
              <h4>后续玩法（教学策略已预留）</h4>
              <div v-for="r in curriculum.variant.roadmap" :key="r.kind" class="roadmap-item">
                <div class="roadmap-head">
                  <b>{{ r.name }}</b>
                  <span class="roadmap-status">{{ r.status }}</span>
                </div>
                <p>{{ r.stance }}</p>
                <ul class="planning-points">
                  <li v-for="(f, i) in r.focus" :key="i">{{ f }}</li>
                </ul>
              </div>
            </div>
          </div>
        </details>
          </div>
        </div>
      </section>

      <div ref="contentEl" class="chapter-top" aria-hidden="true"></div>

      <!-- 第一章 入门术语 -->
      <template v-if="chapter === 'terms'">
        <section class="block">
          <h3 class="block-title">入门必学 12 词</h3>
          <p class="block-note">
            先记住牌桌上最常用的这 12 个词，后面的课程会反复用到；其余规则术语、行话与防守黑话收在下方词典里，
            遇到不认识的词再展开查即可。
          </p>
          <div class="term-grid">
            <article v-for="t in essentialTerms" :key="t.id" class="term-card">
              <h4>{{ t.name }}</h4>
              <p class="term-def">{{ t.definition }}</p>
              <div v-if="t.example.length" class="term-example">
                <TileFace
                  v-for="(tile, i) in t.example"
                  :key="i"
                  :index="tile.index"
                  :suit="tile.suit"
                  :rank="tile.rank"
                  size="xs"
                />
                <span class="muted">{{ t.exampleNote }}</span>
              </div>
            </article>
          </div>
        </section>

        <details class="glossary">
          <summary class="glossary-head">
            <b>完整术语词典</b>
            <span class="muted">共 {{ curriculum.terms.length }} 条 · 按分类查阅</span>
          </summary>
          <div class="glossary-body">
            <section v-for="group in termGroups" :key="group.category" class="block">
              <h3 class="block-title">{{ group.category }}</h3>
              <div class="term-grid">
                <article v-for="t in group.terms" :key="t.id" class="term-card">
                  <h4>{{ t.name }}</h4>
                  <p class="term-def">{{ t.definition }}</p>
                  <div v-if="t.example.length" class="term-example">
                    <TileFace
                      v-for="(tile, i) in t.example"
                      :key="i"
                      :index="tile.index"
                      :suit="tile.suit"
                      :rank="tile.rank"
                      size="xs"
                    />
                    <span class="muted">{{ t.exampleNote }}</span>
                  </div>
                </article>
              </div>
            </section>
          </div>
        </details>

      </template>

      <!-- 第二章 打牌地基 -->
      <template v-else-if="chapter === 'basics'">
        <section class="block">
          <h3 class="block-title">打牌地基：先看清结构，再谈路线</h3>
          <p class="block-note">
            无论做什么牌型，底层都是同一套结构判断：五搭子、定将、好形与愚形。这三课是后面所有策略与练习的地基。
          </p>
          <div class="strategy-list">
            <article v-for="s in curriculum.basics" :key="s.id" class="strategy-card">
              <header class="strategy-head">
                <span class="level-badge" :class="`level-badge--${s.level}`">{{ s.levelName }}</span>
                <h4>{{ s.title }}</h4>
              </header>
              <p class="pattern-summary">{{ s.summary }}</p>
              <ul class="strategy-points">
                <li v-for="(p, pi) in s.points" :key="pi">{{ p }}</li>
              </ul>
            </article>
          </div>
        </section>
        <div class="case-actions">
          <button type="button" class="practice-btn" @click="emit('practice', 'ukeire')">
            去「专项练习 → 数进张」验证地基
          </button>
          <span v-if="mastered('ukeire')" class="tag tag--green">已掌握</span>
        </div>
      </template>

      <!-- 第三章 牌型与番值 -->
      <template v-else-if="chapter === 'patterns'">
        <section class="stats-card">
          <div class="stats-row">
            <div class="stat">
              <span class="stat-value">{{ curriculum.stats.winRatePct }}%</span>
              <span class="stat-label">每局有和牌率</span>
            </div>
            <div class="stat">
              <span class="stat-value">{{ curriculum.stats.selfDrawSharePct }}%</span>
              <span class="stat-label">自摸占和牌</span>
            </div>
            <div class="stat">
              <span class="stat-value">{{ curriculum.stats.discardWinSharePct }}%</span>
              <span class="stat-label">点胡占和牌</span>
            </div>
            <div class="stat">
              <span class="stat-value">{{ curriculum.stats.avgTotalFan }}</span>
              <span class="stat-label">平均总番</span>
            </div>
            <div class="stat">
              <span class="stat-value">{{ curriculum.stats.sampleHands }}</span>
              <span class="stat-label">实测局数</span>
            </div>
          </div>
          <div class="start-dist">
            <span class="muted">起手向听分布：</span>
            <div v-for="(pct, i) in curriculum.stats.startShantenPct" :key="i" class="dist-bar">
              <span class="dist-label">{{ shantenLabels[i] }} {{ pct }}%</span>
              <span class="dist-track">
                <span :style="{ width: `${(pct / maxShantenPct()) * 100}%` }" />
              </span>
            </div>
          </div>
          <p class="stats-note">{{ curriculum.stats.methodNote }}</p>
        </section>

        <section class="block">
          <h3 class="block-title">按实战出现频率排序（越高越容易和）</h3>
          <div class="pattern-list">
            <article
              v-for="(p, i) in curriculum.patterns"
              :key="p.fanId"
              class="pattern-card"
              :class="{ 'pattern-card--top': i < 3 }"
            >
              <header class="pattern-head">
                <span class="rank-index">#{{ i + 1 }}</span>
                <h4 class="pattern-name">{{ p.name }}</h4>
                <span class="value-badge">{{ p.value }} 番</span>
                <span class="occurrence-badge" :class="{ 'occurrence-badge--rare': p.occurrencePct < 1 }">
                  {{ p.occurrencePct > 0 ? `实战出现 ${p.occurrencePct}%` : '稀有 · 需主动规划' }}
                </span>
                <span class="stars muted" :title="`成型难度 ${p.difficulty}/5`">{{ stars(p.difficulty) }}</span>
              </header>
              <p class="pattern-summary">{{ p.summary }}</p>
              <div class="example-row">
                <TileFace
                  v-for="(t, ti) in p.example"
                  :key="ti"
                  :index="t.index"
                  :suit="t.suit"
                  :rank="t.rank"
                  size="s"
                />
                <span class="win-tile-label muted">
                  和牌张
                  <TileFace
                    :index="p.exampleWinTile.index"
                    :suit="p.exampleWinTile.suit"
                    :rank="p.exampleWinTile.rank"
                    size="xs"
                  />
                </span>
              </div>
              <p class="pattern-tips">{{ p.tips }}</p>
            </article>
          </div>
        </section>
        <div class="case-actions">
          <button type="button" class="practice-btn" @click="emit('practice', 'fan')">
            去「专项练习 → 算番门槛」检验番型与门槛
          </button>
          <span v-if="mastered('fan')" class="tag tag--green">已掌握</span>
        </div>
      </template>

      <!-- 第四章 听口与下叫 -->
      <template v-else-if="chapter === 'tenpai'">
        <section class="block">
          <h3 class="block-title">听牌形态：先认清听口</h3>
          <p class="block-note">
            下叫后，和牌张剩余枚数越多，对手点炮或自己自摸的机会越大。下面每种形态的听牌张与剩余枚数都由引擎实时计算（示例均为未扣除场上可见牌的初始值）。
          </p>
          <div class="wait-list">
            <article
              v-for="w in curriculum.waitShapes"
              :key="w.id"
              class="wait-card"
              :class="{ 'wait-card--best': w.totalRemaining >= 8 }"
            >
              <header class="pattern-head">
                <h4 class="pattern-name">{{ w.name }}</h4>
                <span class="value-badge">最多可和 {{ w.totalRemaining }} 张</span>
                <span class="muted">{{ w.waits.length }} 种和牌张</span>
              </header>
              <div class="example-row">
                <TileFace
                  v-for="(t, ti) in w.example"
                  :key="ti"
                  :index="t.index"
                  :suit="t.suit"
                  :rank="t.rank"
                  size="s"
                />
              </div>
              <div class="waits-row">
                <div v-for="wt in w.waits" :key="wt.tile.index" class="wait-chip">
                  <TileFace
                    :index="wt.tile.index"
                    :suit="wt.tile.suit"
                    :rank="wt.tile.rank"
                    size="xs"
                  />
                  <span>{{ wt.tile.label }} × {{ wt.remaining }}</span>
                </div>
              </div>
              <p class="pattern-summary">{{ w.description }}</p>
              <p class="pattern-tips">{{ w.tip }}</p>
            </article>
          </div>
        </section>

        <section class="stats-card">
          <p class="tenpai-intro">
            基于 {{ curriculum.tenpaiStrategy.sampleHands }} 局（{{ curriculum.tenpaiStrategy.sampleSeats }} 个座位样本）
            的四人专家口径 Bot 自对弈：以下胜率均为「人均（座位）」口径，用来验证上面的听口直觉，并纠正常见误区。
          </p>
          <div class="conclusion-list">
            <div v-for="(c, i) in curriculum.tenpaiStrategy.conclusions" :key="i" class="conclusion">
              <span class="conclusion-index">{{ i + 1 }}</span>
              <span>{{ c }}</span>
            </div>
          </div>
        </section>

        <details class="tenpai-detail">
          <summary class="glossary-head">
            <b>展开完整统计表</b>
            <span class="muted">起手向听 · 张数 · 种类 · 巡目 · 有豆 · 净分 · 和牌方式 · 高番听牌</span>
          </summary>
          <div class="tenpai-detail-body">
        <section class="block">
          <h3 class="block-title">起手向听：什么时候下叫最划算</h3>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>起手向听</th>
                  <th>样本</th>
                  <th>下叫率</th>
                  <th>和牌率</th>
                  <th>场均净分</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="b in curriculum.tenpaiStrategy.startShanten" :key="b.label">
                  <td>{{ b.label }}</td>
                  <td class="num">{{ b.n }}</td>
                  <td class="num">{{ b.tenpaiRatePct !== null ? `${b.tenpaiRatePct}%` : '—' }}</td>
                  <td class="num">{{ b.winRatePct }}%</td>
                  <td class="num" :class="b.avgNet >= 0 ? 'pos' : 'neg'">
                    {{ b.avgNet > 0 ? `+${b.avgNet}` : b.avgNet }}
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>

        <section class="tenpai-grid">
          <div class="block">
            <h3 class="block-title">听牌张数</h3>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr><th>剩余张数</th><th>和牌率</th><th>场均净分</th></tr>
                </thead>
                <tbody>
                  <tr v-for="b in curriculum.tenpaiStrategy.waitRemaining" :key="b.label">
                    <td>{{ b.label }}</td>
                    <td class="num">{{ b.winRatePct }}%</td>
                    <td class="num" :class="b.avgNet >= 0 ? 'pos' : 'neg'">
                      {{ b.avgNet > 0 ? `+${b.avgNet}` : b.avgNet }}
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
          <div class="block">
            <h3 class="block-title">听牌种类</h3>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr><th>和牌张种类</th><th>和牌率</th><th>场均净分</th></tr>
                </thead>
                <tbody>
                  <tr v-for="b in curriculum.tenpaiStrategy.waitKinds" :key="b.label">
                    <td>{{ b.label }}</td>
                    <td class="num">{{ b.winRatePct }}%</td>
                    <td class="num" :class="b.avgNet >= 0 ? 'pos' : 'neg'">
                      {{ b.avgNet > 0 ? `+${b.avgNet}` : b.avgNet }}
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
        </section>

        <section class="block">
          <h3 class="block-title">下叫巡目：越早下叫，和牌率越高</h3>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr><th>首次下叫时累计弃牌数</th><th>样本</th><th>和牌率</th><th>场均净分</th></tr>
              </thead>
              <tbody>
                <tr v-for="b in curriculum.tenpaiStrategy.tenpaiTurn" :key="b.label">
                  <td>{{ b.label }}</td>
                  <td class="num">{{ b.n }}</td>
                  <td class="num">{{ b.winRatePct }}%</td>
                  <td class="num" :class="b.avgNet >= 0 ? 'pos' : 'neg'">
                    {{ b.avgNet > 0 ? `+${b.avgNet}` : b.avgNet }}
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>

        <section class="block">
          <h3 class="block-title">有豆 vs 无豆：通行证怎么放大收益</h3>
          <div class="compare-grid">
            <div
              v-for="p in curriculum.tenpaiStrategy.passStats"
              :key="p.label"
              class="compare-card"
              :class="{ 'compare-card--good': p.label.includes('有豆（') }"
            >
              <h4>{{ p.label }}</h4>
              <div class="compare-metrics">
                <div><span class="metric-value">{{ p.winRatePct }}%</span><span class="metric-label">和牌率</span></div>
                <div><span class="metric-value">{{ p.pointWinRatePct }}%</span><span class="metric-label">点胡率</span></div>
                <div>
                  <span class="metric-value" :class="p.avgNet >= 0 ? 'pos' : 'neg'">
                    {{ p.avgNet > 0 ? `+${p.avgNet}` : p.avgNet }}
                  </span>
                  <span class="metric-label">场均净分</span>
                </div>
              </div>
              <p class="muted">样本 {{ p.n }} 个首次下叫座位</p>
            </div>
          </div>
        </section>

        <section class="block">
          <h3 class="block-title">净分构成：为什么“下叫本身就是防守”</h3>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>终局状态</th>
                  <th>样本</th>
                  <th>场均净分</th>
                  <th>牌型</th>
                  <th>豆</th>
                  <th>鸡</th>
                  <th>查叫</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="c in curriculum.tenpaiStrategy.categoryNet" :key="c.label">
                  <td>{{ c.label }}</td>
                  <td class="num">{{ c.n }}</td>
                  <td class="num" :class="c.avgNet >= 0 ? 'pos' : 'neg'">
                    {{ c.avgNet > 0 ? `+${c.avgNet}` : c.avgNet }}
                  </td>
                  <td class="num">{{ c.fanNet }}</td>
                  <td class="num">{{ c.gangNet }}</td>
                  <td class="num" :class="c.chickenNet >= 0 ? 'pos' : 'neg'">{{ c.chickenNet }}</td>
                  <td class="num">{{ c.chajiaoNet }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>

        <section class="tenpai-grid">
          <div class="block">
            <h3 class="block-title">和牌方式：自摸更值钱</h3>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr><th>方式</th><th>次数</th><th>场均净分</th></tr>
                </thead>
                <tbody>
                  <tr v-for="w in curriculum.tenpaiStrategy.winMethod" :key="w.label">
                    <td>{{ w.label }}</td>
                    <td class="num">{{ w.n }}</td>
                    <td class="num pos">+{{ w.avgNet }}</td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
          <div class="block">
            <h3 class="block-title">高番听牌：和牌者场均净收益</h3>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr><th>牌型</th><th>和牌次数</th><th>场均净分</th></tr>
                </thead>
                <tbody>
                  <tr v-for="f in curriculum.tenpaiStrategy.fanNet" :key="f.name">
                    <td>{{ f.name }}</td>
                    <td class="num">{{ f.count }}</td>
                    <td class="num pos">+{{ f.avgNet }}</td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
        </section>

            <p class="stats-note">{{ curriculum.tenpaiStrategy.methodNote }}</p>
          </div>
        </details>

        <div class="case-actions">
          <button type="button" class="practice-btn" @click="emit('practice', 'waits')">
            去「专项练习 → 听口识别」检验听口
          </button>
          <span v-if="mastered('waits')" class="tag tag--green">已掌握</span>
        </div>
      </template>

      <!-- 第五章 切牌决策 -->
      <template v-else-if="chapter === 'decision'">
        <section class="block">
          <h3 class="block-title">留牌优先级：从最该留到最该打</h3>
          <p class="block-note">
            决策顺序：先数手上有几组块（面子 + 搭子 + 对子），块数够了就按下面的质量从低到高拆；块数不够时优先补搭子、留复合形。
          </p>
          <div class="priority-list">
            <article
              v-for="r in curriculum.priorityRules"
              :key="r.rank"
              class="priority-card"
              :class="{ 'priority-card--keep': r.rank <= 3, 'priority-card--drop': r.rank >= 7 }"
            >
              <span class="priority-rank">#{{ r.rank }}</span>
              <div class="priority-body">
                <div class="priority-head">
                  <h4>{{ r.name }}</h4>
                  <span class="action-badge" :class="r.rank <= 3 ? 'action-badge--keep' : r.rank >= 6 ? 'action-badge--drop' : ''">
                    {{ r.action }}
                  </span>
                </div>
                <p class="pattern-summary">{{ r.reason }}</p>
                <div v-if="r.example.length" class="term-example">
                  <TileFace
                    v-for="(t, ti) in r.example"
                    :key="ti"
                    :index="t.index"
                    :suit="t.suit"
                    :rank="t.rank"
                    size="xs"
                  />
                  <span class="muted">{{ r.exampleNote }}</span>
                </div>
              </div>
            </article>
          </div>
        </section>

        <section class="block">
          <h3 class="block-title">实战案例：{{ curriculum.shapeCase.title }}</h3>
          <div class="case-card">
            <p class="pattern-summary">{{ curriculum.shapeCase.scenario }}</p>
            <div class="example-row">
              <TileFace
                v-for="(t, ti) in curriculum.shapeCase.hand"
                :key="ti"
                :index="t.index"
                :suit="t.suit"
                :rank="t.rank"
                size="s"
              />
            </div>
            <div class="candidate-head-row">
              <span class="muted">引擎最优弃牌：</span>
              <span
                v-for="b in curriculum.shapeCase.bestDiscards"
                :key="b.index"
                class="wait-chip"
              >
                <TileFace :index="b.index" :suit="b.suit" :rank="b.rank" size="xs" />
                {{ b.label }}
              </span>
              <span class="muted">→ 打后 {{ curriculum.shapeCase.bestShanten === 0 ? '直接听牌' : `${curriculum.shapeCase.bestShanten} 向听` }}</span>
            </div>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr>
                    <th>候选取舍</th>
                    <th>打后向听</th>
                    <th>有效牌剩余</th>
                    <th></th>
                  </tr>
                </thead>
                <tbody>
                  <tr
                    v-for="c in curriculum.shapeCase.candidates"
                    :key="c.tile.index"
                    :class="{ 'row--best': c.isBest }"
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
                    <td>{{ c.shantenAfter === 0 ? '听牌（0 向听）' : `${c.shantenAfter} 向听` }}</td>
                    <td class="num">{{ c.ukeireTotal }} 张</td>
                    <td>
                      <span v-if="c.isBest" class="action-badge action-badge--keep">最优</span>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
            <p class="takeaway">{{ curriculum.shapeCase.takeaway }}</p>
            <div class="case-actions">
              <button type="button" class="practice-btn" @click="emit('practice', 'discard')">
                去「专项练习 → 快速下叫」练同类题
              </button>
              <span v-if="mastered('discard')" class="tag tag--green">已掌握</span>
            </div>
          </div>
        </section>

        <section class="block">
          <h3 class="block-title">复合形策略图鉴：同花色多张牌怎么拆</h3>
          <p class="block-note">
            复合形 = 同一花色 3~5 张牌有多种搭子/面子拆法。原则：先看进张数，再看等张是否靠中张、后续能否升级；括号里的“理论剩”已扣除手里已有的牌。
            以下全部形状由引擎按拆法枚举自动生成，不是死记牌例。
          </p>
          <div class="shape-groups">
            <details
              v-for="(group, gi) in shapeGroups"
              :key="group.family"
              class="shape-group"
              :open="gi < 2"
            >
              <summary class="shape-group-head">
                <b>{{ group.name }}</b>
                <span class="muted">{{ group.items.length }} 种</span>
              </summary>
              <div class="shape-cards">
                <article
                  v-for="(s, si) in group.items"
                  :key="`${group.family}-${si}`"
                  class="shape-card"
                >
                  <div class="shape-tiles">
                    <TileFace
                      v-for="(t, ti) in s.ranks"
                      :key="ti"
                      :index="t.index"
                      :suit="t.suit"
                      :rank="t.rank"
                      size="xs"
                    />
                  </div>
                  <p class="pattern-summary">{{ s.note }}</p>
                </article>
              </div>
            </details>
          </div>
        </section>
      </template>

      <!-- 第六章 做牌路线与高阶攻防 -->
      <template v-else-if="chapter === 'advanced'">
        <section class="block">
          <h3 class="block-title">做牌型：先判断值不值得做，再决定做什么</h3>
          <p class="block-note">
            做牌不是一上来就锁死清一色 / 大牌，而是先看起手结构、算路线差距、算收益与捉鸡门槛；
            大牌路线慢于最快向听就果断放弃。
          </p>
          <div class="priority-list">
            <article
              v-for="(lesson, i) in curriculum.planningLessons"
              :key="lesson.id"
              class="priority-card"
            >
              <span class="priority-rank">#{{ i + 1 }}</span>
              <div class="priority-body">
                <div class="priority-head">
                  <h4>{{ lesson.levelName }} · {{ lesson.title }}</h4>
                </div>
                <p class="pattern-summary">{{ lesson.summary }}</p>
                <ul class="planning-points">
                  <li v-for="(p, pi) in lesson.points" :key="pi">{{ p }}</li>
                </ul>
              </div>
            </article>
          </div>
        </section>

        <section class="block">
          <h3 class="block-title">四条主路线速查</h3>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>路线</th>
                  <th>番值</th>
                  <th>起手条件</th>
                  <th>怎么做</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td>平胡速攻</td>
                  <td class="num">1 番</td>
                  <td>散牌多、2–4 向听</td>
                  <td>默认路线，保持五搭子 + 两面先下叫；无豆只能自摸</td>
                </tr>
                <tr>
                  <td>大对子</td>
                  <td class="num">5 番</td>
                  <td>≥3 对 / 刻，碰牌顺</td>
                  <td>不慢于最快向听时做；5 番正好无豆可点胡</td>
                </tr>
                <tr>
                  <td>七对</td>
                  <td class="num">10 番</td>
                  <td>5 对起顺路看，6 对即听</td>
                  <td>对子自然多时做；5 对别硬追，3 张同牌可奔龙七对</td>
                </tr>
                <tr>
                  <td>清一色</td>
                  <td class="num">10 番</td>
                  <td>同花色 ≤2 向听</td>
                  <td>差距不落后才做；3 向听起转亏，不足 10 张强做会又慢又易放炮</td>
                </tr>
              </tbody>
            </table>
          </div>
          <div class="case-actions" style="margin-top: 10px">
            <button type="button" class="practice-btn" @click="emit('practice', 'route')">
              去做「做牌路线」练习
            </button>
            <span v-if="mastered('route')" class="tag tag--green">已掌握</span>
          </div>
        </section>

        <section class="block">
          <h3 class="block-title">高阶攻防：通行证 · 鸡牌 · 胡过 · 防守</h3>
          <div class="strategy-list">
            <article v-for="s in curriculum.strategies" :key="s.id" class="strategy-card">
              <header class="strategy-head">
                <span class="level-badge" :class="`level-badge--${s.level}`">{{ s.levelName }}</span>
                <h4>{{ s.title }}</h4>
              </header>
              <p class="pattern-summary">{{ s.summary }}</p>
              <ul class="strategy-points">
                <li v-for="(p, pi) in s.points" :key="pi">{{ p }}</li>
              </ul>
            </article>
          </div>
        </section>
      </template>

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
          <b>{{ chapterIndex + 1 }} / {{ CHAPTERS.length }}</b>
          <span class="nav-track">
            <span class="nav-fill" :style="{ width: `${((chapterIndex + 1) / CHAPTERS.length) * 100}%` }" />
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

<style scoped>
.learn {
  display: flex;
  flex-direction: column;
  gap: 14px;
  width: 100%;
}

.eyebrow {
  margin: 0;
  font-size: 11.5px;
  letter-spacing: 0.14em;
  color: var(--gold);
}

.intro {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.intro-title {
  margin: 4px 0;
  font-size: 22px;
}

.intro-sub {
  margin: 0;
  font-size: 13px;
  color: var(--ink-dim);
  line-height: 1.6;
}

.chapter-tabs {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
  gap: 8px;
}

.chapter-tab {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 3px;
  padding: 10px 12px;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card);
  color: var(--ink-dim);
  cursor: pointer;
  text-align: left;
  transition:
    border-color 0.15s ease,
    background 0.15s ease;
}

.chapter-tab b {
  font-size: 13.5px;
  color: var(--ink);
}

.chapter-tab span {
  font-size: 12px;
  line-height: 1.45;
}

.chapter-tab--active {
  border-color: var(--gold);
  background: var(--gold-bg);
}

.chapter-tab--active b {
  color: var(--gold);
}

.chapter-top {
  scroll-margin-top: 10px;
}

/* 章节顺序翻页：读完一章直接跳下一章 */
.chapter-nav {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
  align-items: center;
  gap: 10px;
  padding: 12px 14px;
  border-radius: 16px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.nav-btn {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
  padding: 9px 12px;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card-soft);
  color: var(--ink);
  cursor: pointer;
  transition:
    border-color 0.15s ease,
    background 0.15s ease;
}

.nav-btn--next {
  justify-content: flex-end;
  text-align: right;
}

.nav-btn:disabled {
  opacity: 0.45;
  cursor: default;
}

.nav-btn:hover:not(:disabled) {
  border-color: var(--gold);
  background: var(--gold-bg);
}

.nav-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.nav-text b {
  font-size: 13px;
}

.nav-sub {
  font-size: 11.5px;
  line-height: 1.4;
  color: var(--ink-dim);
}

.nav-arrow {
  flex: none;
  font-size: 17px;
  font-weight: 700;
  color: var(--gold);
}

.nav-progress {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
  color: var(--ink-dim);
}

.nav-progress b {
  color: var(--gold);
  font-size: 13px;
}

.nav-track {
  display: block;
  width: 88px;
  height: 5px;
  border-radius: 999px;
  background: var(--line);
  overflow: hidden;
}

.nav-fill {
  display: block;
  height: 100%;
  background: linear-gradient(90deg, #c99b47, #e6c67c);
}

@media (max-width: 720px) {
  /* 上一章 / 下一章固定在拇指区，读完一段不用滑到底 */
  .chapter-nav {
    position: fixed;
    left: 0;
    right: 0;
    bottom: calc(52px + var(--safe-bottom));
    z-index: 36;
    padding: 8px 10px;
    gap: 8px;
    border-radius: 14px 14px 0 0;
    background: rgba(253, 250, 242, 0.97);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    box-shadow: 0 -4px 16px rgba(92, 74, 40, 0.12);
  }
  .nav-btn {
    min-height: 44px;
    padding: 8px 10px;
  }
  .nav-text b {
    font-size: 12px;
  }
  .nav-sub {
    display: none;
  }
  .nav-track {
    width: 54px;
  }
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

.muted {
  color: var(--ink-dim);
  font-size: 12px;
}

.block {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.block-title {
  margin: 0;
  font-size: 14px;
  color: var(--gold);
  letter-spacing: 0.04em;
}

.block-note {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--ink-dim);
}

.term-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
  gap: 10px;
}

.term-card {
  padding: 12px 14px;
  border-radius: 14px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.term-card h4 {
  margin: 0 0 5px;
  font-size: 14px;
}

.term-def {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--ink-dim);
}

.term-example {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 3px;
  margin-top: 8px;
}

.term-example .muted {
  margin-left: 4px;
}

.stats-card {
  padding: 14px 16px;
  border-radius: 16px;
  background: linear-gradient(150deg, #f8eed8, var(--card));
  border: 1px solid var(--gold-border);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.stats-row {
  display: flex;
  flex-wrap: wrap;
  gap: 18px;
}

.stat {
  display: flex;
  flex-direction: column;
}

.stat-value {
  font-size: 20px;
  font-weight: 800;
  color: var(--gold);
}

.stat-label {
  font-size: 11.5px;
  color: var(--ink-dim);
}

.start-dist {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.dist-bar {
  display: flex;
  align-items: center;
  gap: 8px;
}

.dist-label {
  flex: none;
  width: 136px;
  font-size: 11.5px;
  color: var(--ink-dim);
}

.dist-track {
  flex: 1;
  height: 6px;
  border-radius: 999px;
  background: var(--line);
  overflow: hidden;
}

.dist-track span {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: linear-gradient(90deg, #c08c3c, #e0b96e);
}

.stats-note {
  margin: 0;
  font-size: 12px;
  line-height: 1.55;
  color: var(--ink-dim);
}

.pattern-list,
.wait-list,
.strategy-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.pattern-card,
.wait-card,
.strategy-card {
  padding: 13px 15px;
  border-radius: 14px;
  background: var(--card);
  border: 1px solid var(--card-border);
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.pattern-card--top,
.wait-card--best {
  border-color: var(--gold-border);
  background: var(--gold-bg);
}

.pattern-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.rank-index {
  font-size: 11.5px;
  font-weight: 700;
  color: var(--ink-dim);
}

.pattern-name {
  margin: 0;
  font-size: 15px;
}

.value-badge {
  font-size: 11.5px;
  font-weight: 700;
  color: #2c1d04;
  background: linear-gradient(180deg, #f0d28c, #c99b47);
  padding: 2px 8px;
  border-radius: 999px;
}

.occurrence-badge {
  font-size: 11.5px;
  font-weight: 700;
  color: var(--ok);
  background: var(--ok-bg);
  padding: 2px 8px;
  border-radius: 999px;
}

.occurrence-badge--rare {
  color: var(--warn);
  background: var(--warn-bg);
}

.stars {
  letter-spacing: 1px;
  color: var(--gold-dim);
}

.pattern-summary {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--ink);
}

.pattern-tips {
  margin: 0;
  font-size: 12px;
  line-height: 1.65;
  color: var(--ink-dim);
}

.example-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 3px;
}

.win-tile-label {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  margin-left: 8px;
}

.waits-row {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.wait-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 3px 8px 3px 4px;
  border-radius: 999px;
  background: var(--card-soft);
  font-size: 12px;
  color: var(--ink);
}

.strategy-head {
  display: flex;
  align-items: center;
  gap: 9px;
}

.strategy-head h4 {
  margin: 0;
  font-size: 14.5px;
}

.level-badge {
  flex: none;
  font-size: 11px;
  font-weight: 700;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--line);
  color: var(--ink-dim);
}

.level-badge--1 {
  background: var(--ok-bg);
  color: var(--ok);
}

.level-badge--2 {
  background: var(--info-bg);
  color: var(--info);
}

.level-badge--3 {
  background: var(--gold-bg);
  color: var(--gold);
}

.strategy-points {
  margin: 2px 0 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--ink-dim);
}

.tenpai-intro {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--ink-dim);
}

.conclusion-list {
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.conclusion {
  display: flex;
  gap: 9px;
  align-items: flex-start;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--ink);
}

.conclusion-index {
  flex: none;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  display: grid;
  place-items: center;
  font-size: 11px;
  font-weight: 700;
  color: #2c1d04;
  background: linear-gradient(180deg, #f0d28c, #c99b47);
}

.table-wrap {
  overflow-x: auto;
  border-radius: 12px;
  border: 1px solid var(--card-border);
  background: var(--card);
}

.data-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12.5px;
}

.data-table th,
.data-table td {
  padding: 9px 12px;
  text-align: left;
  border-bottom: 1px solid var(--line);
  white-space: nowrap;
}

.data-table th {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--ink-dim);
  letter-spacing: 0.03em;
}

.data-table tbody tr:last-child td {
  border-bottom: 0;
}

.data-table td.num {
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}

.data-table td.pos {
  color: var(--ok);
  font-weight: 600;
}

.data-table td.neg {
  color: var(--danger);
  font-weight: 600;
}

.tenpai-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
}

.compare-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}

.compare-card {
  padding: 13px 15px;
  border-radius: 14px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.compare-card--good {
  border-color: var(--gold-border);
  background: var(--gold-bg);
}

.compare-card h4 {
  margin: 0 0 10px;
  font-size: 14px;
}

.compare-metrics {
  display: flex;
  flex-wrap: wrap;
  gap: 18px;
  margin-bottom: 8px;
}

.compare-metrics > div {
  display: flex;
  flex-direction: column;
}

.metric-value {
  font-size: 20px;
  font-weight: 800;
  color: var(--gold);
}

.metric-value.pos {
  color: var(--ok);
}

.metric-value.neg {
  color: var(--danger);
}

.metric-label {
  font-size: 11.5px;
  color: var(--ink-dim);
}

.priority-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.priority-card {
  display: flex;
  gap: 12px;
  padding: 12px 14px;
  border-radius: 14px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.priority-card--keep {
  border-color: var(--ok-border);
}

.priority-card--drop {
  border-color: var(--danger-border);
}

.priority-rank {
  flex: none;
  width: 30px;
  font-size: 13px;
  font-weight: 800;
  color: var(--gold);
  padding-top: 2px;
}

.priority-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.priority-head {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.priority-head h4 {
  margin: 0;
  font-size: 14px;
}

.action-badge {
  font-size: 11px;
  font-weight: 700;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--line);
  color: var(--ink-dim);
}

.action-badge--keep {
  background: var(--ok-bg);
  color: var(--ok);
}

.action-badge--drop {
  background: var(--danger-bg);
  color: var(--danger);
}

.case-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px 16px;
  border-radius: 16px;
  background: linear-gradient(150deg, #f8eed8, var(--card));
  border: 1px solid var(--gold-border);
}

.candidate-head-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 7px;
  font-size: 12.5px;
}

.wait-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 8px 2px 3px;
  border-radius: 999px;
  background: var(--card-soft);
  font-size: 12px;
}

.row--best {
  background: var(--ok-bg);
}

.tile-cell {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.variant-card {
  border-radius: 16px;
  padding: 14px 16px;
  background: linear-gradient(150deg, #f8eed8, var(--card));
  border: 1px solid var(--gold-border);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.variant-head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 14px;
  flex-wrap: wrap;
}

.variant-name {
  margin: 3px 0;
  font-size: 19px;
}

.variant-tile {
  margin: 0;
  font-size: 12px;
  color: var(--ink-dim);
}

.variant-stance {
  max-width: 480px;
  padding: 8px 12px;
  border-radius: 12px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
}

.variant-stance-label {
  font-size: 10.5px;
  letter-spacing: 0.1em;
  color: var(--gold);
}

.variant-stance p {
  margin: 3px 0 0;
  font-size: 12.5px;
  line-height: 1.55;
  color: var(--ink);
}

.variant-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.variant-grid--three {
  grid-template-columns: repeat(3, minmax(0, 1fr));
  margin-top: 10px;
}

.variant-grid h4 {
  margin: 0 0 4px;
  font-size: 12.5px;
  color: var(--gold);
}

.variant-more summary {
  cursor: pointer;
  font-size: 12px;
  color: var(--ink-dim);
  user-select: none;
}

.roadmap-item {
  padding: 8px 10px;
  border-radius: 10px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  margin-bottom: 8px;
}

.roadmap-head {
  display: flex;
  align-items: center;
  gap: 7px;
  flex-wrap: wrap;
}

.roadmap-status {
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--gold-bg);
  color: var(--gold);
}

.roadmap-item p {
  margin: 4px 0;
  font-size: 12px;
  line-height: 1.55;
  color: var(--ink-dim);
}

.planning-points {
  margin: 4px 0 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--ink-dim);
}

.takeaway {
  margin: 0;
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--gold-bg);
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--ink);
}

.case-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 10px;
}

.glossary,
.tenpai-detail {
  padding: 10px 12px;
  border-radius: 12px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.glossary-head {
  display: flex;
  align-items: center;
  gap: 8px;
  list-style: none;
  cursor: pointer;
  font-size: 13px;
  color: var(--ink);
}

.glossary-head::after {
  content: '展开 / 收起';
  margin-left: auto;
  font-size: 11.5px;
  color: var(--ink-dim);
}

.glossary-head b {
  font-size: 13.5px;
}

.glossary-body,
.tenpai-detail-body {
  display: flex;
  flex-direction: column;
  gap: 16px;
  margin-top: 12px;
}

.practice-btn {
  padding: 9px 18px;
  border-radius: 12px;
  border: 1px solid var(--gold-border);
  background: linear-gradient(180deg, #f1d494, #cb9c4a);
  color: #2c1d04;
  font-size: 13.5px;
  font-weight: 700;
  cursor: pointer;
}

.shape-groups {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.shape-group {
  padding: 10px 12px;
  border-radius: 12px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.shape-group-head {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--ink);
  cursor: pointer;
}

.shape-group-head b {
  font-size: 13.5px;
}

.shape-cards {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: 10px;
}

.shape-card {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 8px 10px;
  border-radius: 9px;
  background: rgba(255, 255, 255, 0.035);
  border: 1px solid var(--card-border);
}

.shape-tiles {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding-top: 2px;
}

.shape-card .pattern-summary {
  margin: 0;
}

@media (max-width: 900px) {
  .tenpai-grid,
  .compare-grid,
  .variant-grid,
  .variant-grid--three {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (max-width: 900px) {
  .chapter-tabs {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 720px) {
  .learn {
    gap: 10px;
    padding-bottom: 76px;
  }
  /* 手机上玩法说明只保留入口，避免把正文顶到几屏之后 */
  .variant-stance {
    display: none;
  }
  .intro {
    gap: 8px;
  }
  .intro .eyebrow {
    display: none;
  }
  .intro-title {
    margin: 0 0 2px;
    font-size: 16px;
  }
  .intro-sub {
    display: none;
  }

  /* 章节导航：一行横滑，直达目标章 */
  .chapter-tabs {
    display: flex;
    overflow-x: auto;
    -webkit-overflow-scrolling: touch;
    gap: 6px;
    padding-bottom: 2px;
  }
  .chapter-tab {
    flex: 0 0 auto;
    padding: 9px 12px;
  }
  .chapter-tab b {
    font-size: 12.5px;
    white-space: nowrap;
  }
  .chapter-tab span {
    display: none;
  }
  .term-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }
  .term-card,
  .pattern-card,
  .wait-card,
  .strategy-card {
    padding: 11px 12px;
  }
  .stats-card,
  .case-card,
  .variant-card {
    padding: 12px;
    border-radius: 14px;
  }
  .stats-row {
    gap: 12px;
  }
  .dist-label {
    width: 96px;
  }
  .variant-name {
    font-size: 16px;
  }
  .variant-stance {
    max-width: 100%;
  }
  .shape-card {
    flex-wrap: wrap;
  }
  .shape-card .pattern-summary {
    flex-basis: 100%;
  }
  .table-wrap {
    -webkit-overflow-scrolling: touch;
  }
  .practice-btn {
    min-height: 44px;
    padding: 10px 16px;
  }
}
</style>
