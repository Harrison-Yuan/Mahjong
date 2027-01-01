<script setup lang="ts">
import { computed, onMounted } from 'vue'
import type { DrillKindKey } from '../api'
import { useDrillProgress } from '../composables/useDrillProgress'
import { MAX_REPLAYS } from '../composables/useReplayHistory'
import {
  RANK_DRILL_KINDS,
  RANK_DRILL_NAMES,
  RANK_STARS,
  RANKS,
  useRank,
  type RankCriterion,
} from '../composables/useRank'
import {
  METRIC_STATE_LABEL,
  SOURCE_LABEL,
  VARIANT_STANDARDS,
} from '../composables/variantStandards'

const emit = defineEmits<{
  (e: 'goto', kind: DrillKindKey): void
}>()

// 本页独立读一次做题记录（挂载即从 localStorage 取最新），与顶栏 chip 同一套判据
const progress = useDrillProgress(RANK_DRILL_KINDS)
const store = useRank({
  stats: () => progress.stats,
  isMastered: (k) => progress.isMastered(k),
})

const {
  started,
  rankIndex,
  rank,
  peakRank,
  nextRank,
  isTop,
  holding,
  demoteInDays,
  metRatio,
  ladderScore,
  ladderHistory,
  achievedAt,
  season,
  seasonHistory,
  gameStats,
  statsLoading,
  statsError,
} = store

function reload() {
  void store.refresh(true)
}

onMounted(reload)

const metPct = computed(() => Math.round(metRatio.value * 100))
const shortName = computed(() => rank.value.name.split('·')[0].trim())
const nextShort = computed(() => nextRank.value.name.split('·')[0].trim())
const currentStars = computed(() => store.starsOf(rankIndex.value))
const starText = computed(
  () => '★'.repeat(currentStars.value) + '☆'.repeat(RANK_STARS - currentStars.value),
)
const prevRank = computed(() => RANKS[Math.max(0, rankIndex.value - 1)])

function rankNameOf(id: string): string {
  return RANKS.find((r) => r.id === id)?.name ?? id
}

/** 三玩法分标准：行 = 段位，列 = 玩法，格 = 该玩法该级的判据 + 来源 */
const variantStandards = VARIANT_STANDARDS
const plannedVariants = computed(() => variantStandards.filter((v) => !v.playable))
const variantMatrix = computed(() =>
  RANKS.map((def) => ({
    rankId: def.id,
    rankName: def.name,
    cells: variantStandards.map((v) => ({
      kind: v.kind,
      gate: v.levels.find((l) => l.rankId === def.id)?.gate ?? {
        text: '未定：缺判据',
        source: 'unset' as const,
        basis: '',
      },
    })),
  })),
)

/** 天梯走势：最近 8 个点，并把 1000 分基线算进取值范围 */
const trend = computed(() => {
  const hist = ladderHistory.value.slice(-8)
  if (!hist.length) return []
  const scores = hist.map((p) => p.score)
  const lo = Math.min(...scores, 1000)
  const hi = Math.max(...scores, 1000)
  const span = Math.max(1, hi - lo)
  return hist.map((p) => ({ ...p, fill: Math.round(((p.score - lo) / span) * 100) }))
})
const trendDelta = computed(() => {
  const hist = ladderHistory.value.slice(-8)
  return hist.length >= 2 ? hist[hist.length - 1].score - hist[0].score : 0
})

/** 七级天梯：每级自己的判据与当前进度 */
const ladder = computed(() =>
  RANKS.map((def, i) => ({
    def,
    index: i,
    criteria: store.criteriaFor(i),
    achieved: store.isAchieved(i),
    isCurrent: i === rankIndex.value,
  })),
)

function currentText(c: RankCriterion): string {
  if (c.current === null) return '无数据'
  const v = c.current.toFixed(c.decimals)
  return c.unit === '%' ? `${v}%` : `${v} ${c.unit}`
}

function targetText(c: RankCriterion): string {
  const v = c.target.toFixed(c.decimals)
  const mark = c.direction === 'atLeast' ? '≥' : '≤'
  return `${mark} ${c.unit === '%' ? `${v}%` : `${v} ${c.unit}`}`
}

function fmtDate(ts: number | undefined): string {
  if (!ts) return ''
  const d = new Date(ts)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}
</script>

<template>
  <div class="rank">
    <header class="rank-head">
      <div>
        <p class="eyebrow">段位 · 天梯 · 成长判据</p>
        <h2>成长天梯</h2>
      </div>
      <div class="rank-head-side">
        <p class="muted">
          判据全部来自本机做题记录与已保存牌谱：升段一次一级，判据回落先进 3 天保级观察，历史最高段位永久保留。
        </p>
        <button type="button" class="btn-ghost" :disabled="statsLoading" @click="reload">
          {{ statsLoading ? '刷新中…' : '刷新判据' }}
        </button>
      </div>
    </header>

    <p v-if="statsError" class="rank-error">{{ statsError }}</p>

    <!-- ── 当前段位 ── -->
    <section class="rank-current">
      <div class="rank-current-main">
        <span class="medal" :class="`tier--${rank.id}`">{{ shortName }}</span>
        <div class="rank-current-text">
          <h3>{{ rank.name }}</h3>
          <p class="rank-stars" :aria-label="`${currentStars} 星`">{{ starText }}</p>
          <p class="rank-need">{{ rank.need }}</p>
          <p v-if="!started" class="rank-state">还没定级：任一题型做满 10 题即算起步。</p>
          <p v-else-if="!holding" class="rank-state rank-state--warn">
            保级观察中：当前判据已回退，连续 {{ demoteInDays ?? 0 }} 天站不住会降一级到『{{ prevRank.name }}』；
            把下面标叉的判据补回来即解除。
          </p>
          <p v-else-if="isTop" class="rank-state">
            已是最高段：保持全部判据达标即可守住。
          </p>
          <p v-else class="rank-state">
            下一级：{{ nextRank.name }} —— {{ nextRank.need }}
          </p>
        </div>
      </div>

      <div class="rank-current-side">
        <div class="side-row">
          <span class="side-label">{{ isTop ? '『巅峰』判据达成率' : `距『${nextShort}』达成率` }}</span>
          <b class="side-value">{{ metPct }}%</b>
        </div>
        <div class="ratio-bar"><i :style="{ width: `${metPct}%` }" /></div>

        <div class="side-row">
          <span class="side-label">历史最高段位（只升不降）</span>
          <b class="side-value side-value--sm">{{ peakRank.name }}</b>
        </div>
        <div class="side-row">
          <span class="side-label">当前赛季</span>
          <b class="side-value side-value--sm">{{ season }}</b>
        </div>

        <div class="side-row">
          <span class="side-label">天梯分 ＝ 1000 + 场均净分 × 25</span>
          <b class="side-value">{{ ladderScore ?? '—' }}</b>
        </div>
        <div v-if="trend.length" class="trend">
          <span
            v-for="(p, i) in trend"
            :key="`${p.at}-${i}`"
            class="trend-bar"
            :class="{ 'trend-bar--base': p.score === 1000 }"
            :style="{ height: `${8 + p.fill * 0.32}px` }"
            :title="`${fmtDate(p.at)} · ${p.score} 分`"
          />
          <span
            class="trend-delta"
            :class="trendDelta > 0 ? 'pos' : trendDelta < 0 ? 'neg' : ''"
          >近 {{ trend.length }} 次 {{ trendDelta > 0 ? '+' : '' }}{{ trendDelta }}</span>
        </div>
        <p v-else class="muted">还没有牌谱：去「对局演练」打完一局，即有第一条天梯分记录。</p>
      </div>
    </section>

    <!-- ── 对局实测数字 ── -->
    <section v-if="gameStats && gameStats.games > 0" class="rank-metrics">
      <div class="metric">
        <span class="metric-label">牌谱样本</span>
        <b>{{ gameStats.games }} 局</b>
        <span class="metric-sub">本机上限 {{ MAX_REPLAYS }} 局</span>
      </div>
      <div class="metric">
        <span class="metric-label">和牌率</span>
        <b>{{ gameStats.winRatePct.toFixed(1) }}%</b>
        <span class="metric-sub">自摸 {{ gameStats.selfDraws }} · 点胡 {{ gameStats.discardWins }}</span>
      </div>
      <div class="metric">
        <span class="metric-label">放铳率 <em class="metric-ref">仅参考 · 不判级</em></span>
        <b>{{ gameStats.dealInRatePct.toFixed(2) }}%／手</b>
        <span class="metric-sub">
          {{ gameStats.dealIns }} 次／出牌 {{ gameStats.myDiscards }} 手
        </span>
      </div>
      <div class="metric">
        <span class="metric-label">场均净分</span>
        <b :class="gameStats.avgNet >= 0 ? 'pos' : 'neg'">
          {{ gameStats.avgNet >= 0 ? '+' : '' }}{{ gameStats.avgNet.toFixed(2) }}
        </b>
        <span class="metric-sub">
          报听 {{ gameStats.tingRatePct.toFixed(0) }}% · 碰 {{ gameStats.pengs }} · 杠
          {{ gameStats.gangs }}
        </span>
      </div>
    </section>

    <!-- ── 七级天梯 ── -->
    <ol class="ladder">
      <li
        v-for="rung in ladder"
        :key="rung.def.id"
        class="rung"
        :class="{
          'rung--met': rung.achieved,
          'rung--now': rung.isCurrent,
          'rung--lock': !rung.achieved && !rung.isCurrent,
        }"
      >
        <div class="rung-top">
          <span class="rung-tier" :class="`tier--${rung.def.id}`">T{{ rung.index + 1 }}</span>
          <b class="rung-name">{{ rung.def.name }}</b>
          <span v-if="rung.isCurrent" class="rung-stars" :title="`${currentStars}／${RANK_STARS} 星`">
            {{ starText }}
          </span>
          <span v-if="rung.isCurrent" class="tag tag--gold">当前段位</span>
          <span v-if="rung.achieved" class="tag tag--green">
            ✓ {{ fmtDate(achievedAt[rung.def.id]) || '已达成' }}
          </span>
        </div>

        <p class="rung-line"><b>要会什么</b>{{ rung.def.need }}</p>
        <p class="rung-line"><b>为什么卡这里</b>{{ rung.def.why }}</p>
        <p class="rung-line"><b>分位参照</b>{{ rung.def.percentile }}</p>
        <ul class="rung-ability">
          <li v-for="a in rung.def.ability" :key="a">{{ a }}</li>
        </ul>

        <div class="criteria">
          <p v-if="!rung.criteria.length" class="muted">本级没有额外判据。</p>
          <div v-for="(c, ci) in rung.criteria" :key="`${rung.def.id}-${ci}`" class="crit">
            <div class="crit-head">
              <span
                class="crit-mark"
                :class="
                  c.done
                    ? 'crit-mark--ok'
                    : c.insufficient
                      ? 'crit-mark--wait'
                      : 'crit-mark--no'
                "
              >{{ c.done ? '✓' : c.insufficient ? '·' : '✗' }}</span>
              <span class="crit-label">{{ c.label }}</span>
              <span class="crit-value">{{ currentText(c) }}</span>
              <span class="crit-target">{{ targetText(c) }}</span>
            </div>
            <div class="crit-bar">
              <i :class="{ 'crit-bar--sample': c.fillSample }" :style="{ width: `${c.fill}%` }" />
            </div>
            <div class="crit-foot">
              <span class="muted">{{ c.gap }}</span>
              <button
                v-if="c.kind"
                type="button"
                class="crit-goto"
                @click="emit('goto', c.kind)"
              >去练 {{ RANK_DRILL_NAMES[c.kind] }}</button>
            </div>
          </div>
        </div>

        <div v-if="rung.def.drillHint.length" class="rung-hint">
          <span class="muted">该练：</span>
          <button
            v-for="k in rung.def.drillHint"
            :key="`${rung.def.id}-${k}`"
            type="button"
            class="hint-chip"
            @click="emit('goto', k)"
          >{{ RANK_DRILL_NAMES[k] }}</button>
        </div>
      </li>
    </ol>

    <!-- ── 赛季归档 ── -->
    <section v-if="seasonHistory.length" class="rank-seasons">
      <h4>赛季归档</h4>
      <ul>
        <li v-for="s in seasonHistory" :key="s.season">
          <b>{{ s.season }}</b> · 赛季结束段位 {{ rankNameOf(s.bestId) }} · 天梯分
          {{ s.score ?? '—' }}
        </li>
      </ul>
      <p class="muted">换季只归档、不清段位：本机段位是绝对能力判据，不按自然季度掉段。</p>
    </section>

    <!-- ── 判据口径说明 ── -->
    <section class="rank-note">
      <h4>判据口径说明</h4>
      <ul>
        <li>
          训练判据来自本机「专项练习」做题记录，取每类题<b>最近 20 题</b>的正确率（与练习页保留的窗口
          一致）。窗口不满 20 题时只标「样本不足」，既不判通过也不判失败，此时进度条画的是攒样本进度。
        </li>
        <li>
          对局判据来自本机<b>已保存牌谱（上限 {{ MAX_REPLAYS }} 局）</b>，每局由 Rust 引擎重放结算后汇总。
          牌谱不足该级要求的局数时，和牌率／放铳率／场均净分显示「样本不足」而不判你不通过；但
          「攒够局数」本身就是这一级的判据之一。
        </li>
        <li>
          门槛数值锚定引擎实测基线：四家同级<b>专家 Bot 自对弈 12000 局</b> → 和牌率
          <b>23.7～24.6%／家</b>、放铳率 <b>1.15%／手</b>、荒庄 3.26%、场均净分 <b>≈0</b>；纯速度
          Bot 对专家 Bot 净负约 <b>2.6 分／局</b>（t=33.02），所以 1 个水准档 ≈ 2.6 分／局。据此：
          铂金要求和牌率 ≥20%（同级理论均值 25%，四家里低于 20% 就是明显拖后）；钻石要求场均净分
          ≥ −1（允许小负）；巅峰要求场均净分 ≥3 分／局（≈ 高出 1 个水准档）且和牌率 ≥30%。
        </li>
        <li>
          <b>放铳率只作参考、不作判据</b>：防守消融实验（同种子换座 30000 对配对局）里，旧防守口径放铳率
          1.14%／手，完全关掉防守 1.15%／手，几乎不动；而关掉防守反而每局多赢约 0.5 分（t=6.24）。
          捉鸡独胜制、平均 9.1 手就终局、报听仅 0.03 次／局——放铳率主要被运气与样本量支配，分辨不出实力。
          防守能力改由「防守收手／对手推测」两类专项题的正确率衡量（危险度模型分箱实测 0.03% → 6.85%，
          跨度 204 倍）。
        </li>
        <li>
          天梯分 ＝ <b>1000 + 场均净分 × 25</b>（四舍五入），1000 分即「与引擎基线打平」；每次刷新追加
          一条走势，同分值只更新时间，最多保留 30 条。
        </li>
        <li>
          诚实说明：巅峰一级要求 50 局牌谱，本机上限已放开到 {{ MAX_REPLAYS }} 局，局数门槛可达；
          但 50 局的抽样误差仍偏大（单局净分标准差约 20 分，50 局时场均净分的标准误约 ±3 分／局，
          与 3 分／局的门槛同量级），所以巅峰判据只宜当作长期趋势看，要结合和牌率与八类专项掌握一起判断。
        </li>
        <li>
          这些数字衡量的是「本机训练样本里的稳定表现」，不代表真实对手强弱；Bot 牌谱与实战牌谱不完全等价。
        </li>
      </ul>
    </section>

    <!-- ── 三玩法分标准 ── -->
    <section class="rank-variants">
      <h4>三玩法分标准：本机只测得出贵州捉鸡</h4>
      <p class="muted">
        每格是该玩法对应段位的最低判据与来源：
        <span class="src-chip src-chip--measured">{{ SOURCE_LABEL.measured }}</span>
        表示有可复现的引擎测量；
        <span class="src-chip src-chip--public">{{ SOURCE_LABEL.public }}</span>
        表示只有公开规则口径、不是本机阈值；
        <span class="src-chip src-chip--unset">{{ SOURCE_LABEL.unset }}</span>
        表示引擎不可玩、本机给不出阈值。捉鸡判据是累计制：拿到某一级要它下面所有级别同时达标。
      </p>
      <div class="variant-matrix-wrap">
        <table class="variant-matrix">
          <thead>
            <tr>
              <th>段位</th>
              <th v-for="v in variantStandards" :key="v.kind">
                {{ v.shortName }}
                <small>{{ v.playable ? '可玩 · 有实测' : '未接入 · 无实测' }}</small>
              </th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in variantMatrix" :key="row.rankId">
              <th>{{ row.rankName }}</th>
              <td v-for="cell in row.cells" :key="cell.kind">
                <span
                  class="src-chip"
                  :class="`src-chip--${cell.gate.source}`"
                  :title="cell.gate.basis"
                >{{ SOURCE_LABEL[cell.gate.source] }}</span>
                <p>{{ cell.gate.text }}</p>
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <div class="variant-cards">
        <article v-for="v in plannedVariants" :key="v.kind" class="variant-detail">
          <h5>{{ v.name }} <span class="variant-status">{{ v.status }}</span></h5>
          <p class="variant-engine">{{ v.engineNote }}</p>
          <h6>指标口径对照</h6>
          <ul>
            <li v-for="m in v.metrics" :key="m.label">
              <b>{{ m.label }}（{{ METRIC_STATE_LABEL[m.state] }}）</b>{{ m.note }}
            </li>
          </ul>
          <h6>为什么本机测不出</h6>
          <ul>
            <li v-for="w in v.whyUnmeasurable" :key="w">{{ w }}</li>
          </ul>
          <h6>接入前要先补的模块</h6>
          <ul>
            <li v-for="m in v.missingModules" :key="m">{{ m }}</li>
          </ul>
          <template v-if="v.references.length">
            <h6>参照来源</h6>
            <ul>
              <li v-for="r in v.references" :key="r.label">
                <span class="src-chip" :class="`src-chip--${r.source}`">
                  {{ SOURCE_LABEL[r.source] }}
                </span>
                <b>{{ r.label }}</b>：{{ r.detail }}
                <a v-if="r.url" :href="r.url" target="_blank" rel="noreferrer">来源</a>
              </li>
            </ul>
          </template>
        </article>
      </div>
      <p class="muted">
        结论：川麻 / 国标在引擎可玩之前不显示任何编出来的数字；它们要补齐的模块与口径差异都列在上面。
      </p>
    </section>
  </div>
</template>

<style scoped>
.rank {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.rank-head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.rank-head h2 {
  margin: 2px 0 0;
  font-size: 22px;
}

.eyebrow {
  margin: 0;
  font-size: 11.5px;
  letter-spacing: 0.08em;
  color: var(--gold);
  font-weight: 700;
}

.rank-head-side {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}

.rank-head-side .muted {
  max-width: 320px;
}

.rank-error {
  margin: 0;
  padding: 8px 12px;
  border-radius: 10px;
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger);
  font-size: 12.5px;
}

.pos {
  color: #1f7a45;
}

.neg {
  color: #a32626;
}

/* ---------- 当前段位大卡 ---------- */
.rank-current {
  display: grid;
  grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr);
  gap: 14px;
  padding: 16px;
  border-radius: 18px;
  border: 1px solid var(--gold-border);
  background: linear-gradient(150deg, #fbf3e1 0%, var(--card) 60%);
  box-shadow: var(--shadow-soft);
}

.rank-current-main {
  display: flex;
  align-items: flex-start;
  gap: 14px;
  min-width: 0;
}

.medal {
  flex: none;
  min-width: 60px;
  padding: 12px 10px;
  border-radius: 14px;
  text-align: center;
  font-size: 16px;
  font-weight: 800;
  letter-spacing: 0.04em;
  border: 1px solid rgba(120, 90, 40, 0.18);
}

.rank-current-text {
  min-width: 0;
}

.rank-current-text h3 {
  margin: 0;
  font-size: 21px;
}

.rank-need {
  margin: 6px 0 0;
  font-size: 13.5px;
  font-weight: 600;
}

.rank-stars,
.rung-stars {
  margin: 4px 0 0;
  font-size: 13px;
  letter-spacing: 2px;
  color: #b8892f;
}

.rung-stars {
  margin: 0;
  font-size: 12px;
}

.rank-state {
  margin: 8px 0 0;
  font-size: 12.5px;
  color: var(--ink-dim);
  line-height: 1.6;
}

.rank-state--warn {
  color: var(--danger);
}

.rank-current-side {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-left: 14px;
  border-left: 1px dashed var(--card-border);
  min-width: 0;
}

.side-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
}

.side-label {
  font-size: 11.5px;
  color: var(--ink-dim);
}

.side-value {
  font-size: 18px;
  font-variant-numeric: tabular-nums;
}

.side-value--sm {
  font-size: 12.5px;
  font-weight: 700;
  text-align: right;
}

.ratio-bar {
  height: 7px;
  border-radius: 99px;
  background: var(--card-soft);
  overflow: hidden;
}

.ratio-bar i {
  display: block;
  height: 100%;
  border-radius: 99px;
  background: linear-gradient(90deg, #e3bb6a, #9a6d24);
}

.trend {
  display: flex;
  align-items: flex-end;
  gap: 4px;
  min-height: 42px;
  margin-top: 2px;
}

.trend-bar {
  flex: 0 1 14px;
  min-width: 6px;
  max-width: 16px;
  border-radius: 3px 3px 0 0;
  background: linear-gradient(180deg, #d8b271, #9d7029);
}

.trend-bar--base {
  background: var(--card-border);
}

.trend-delta {
  margin-left: 6px;
  font-size: 11.5px;
  color: var(--ink-dim);
  font-variant-numeric: tabular-nums;
}

/* ---------- 对局实测 ---------- */
.rank-metrics {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
}

.metric {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 11px 13px;
  border-radius: 14px;
  background: var(--card);
  border: 1px solid var(--card-border);
  min-width: 0;
}

.metric-label {
  font-size: 11.5px;
  color: var(--ink-dim);
}

.metric-ref {
  margin-left: 4px;
  padding: 1px 5px;
  border-radius: 6px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  font-style: normal;
  font-size: 10px;
  color: var(--ink-faint);
}

.metric b {
  font-size: 18px;
  font-variant-numeric: tabular-nums;
}

.metric-sub {
  font-size: 11px;
  color: var(--ink-faint);
}

/* ---------- 天梯列表 ---------- */
.ladder {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.rung {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 14px;
  border-radius: 16px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.rung--now {
  border-color: var(--gold-border);
  box-shadow: var(--shadow-soft);
}

.rung--met {
  background: linear-gradient(160deg, #f6f2e4, var(--card) 70%);
}

.rung--lock {
  background: var(--card-soft);
}

.rung-top {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.rung-tier {
  flex: none;
  padding: 3px 7px;
  border-radius: 7px;
  font-size: 11px;
  font-weight: 800;
  letter-spacing: 0.04em;
}

.tier--novice {
  background: #ece5d5;
  color: #6b6353;
}

.tier--bronze {
  background: #f2ddc8;
  color: #8a5326;
}

.tier--silver {
  background: #e6eaee;
  color: #5a6b78;
}

.tier--gold {
  background: linear-gradient(160deg, #f2d795, #c89d4c);
  color: #2a1c05;
}

.tier--platinum {
  background: #dfe9e8;
  color: #35655f;
}

.tier--diamond {
  background: #e2ebf6;
  color: #345f8c;
}

.tier--apex {
  background: linear-gradient(160deg, #f6e2b0, #b8763f);
  color: #3a1d05;
}

.rung-name {
  font-size: 16px;
}

.rung-line {
  margin: 0;
  font-size: 12.8px;
  line-height: 1.7;
  color: var(--ink-dim);
}

.rung-line b {
  display: inline-block;
  margin-right: 7px;
  color: var(--gold);
  font-size: 11.5px;
  font-weight: 700;
}

.rung-ability {
  margin: 0;
  padding: 0 0 0 18px;
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-size: 12.5px;
}

.criteria {
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 10px 12px;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.5);
  border: 1px solid var(--line);
}

.crit {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.crit-head {
  display: flex;
  align-items: baseline;
  gap: 6px;
  flex-wrap: wrap;
  font-size: 12.5px;
}

.crit-mark {
  flex: none;
  width: 15px;
  text-align: center;
  font-weight: 800;
}

.crit-mark--ok {
  color: var(--ok);
}

.crit-mark--wait {
  color: var(--ink-faint);
}

.crit-mark--no {
  color: var(--danger);
}

.crit-value {
  margin-left: auto;
  font-variant-numeric: tabular-nums;
}

.crit-target {
  font-variant-numeric: tabular-nums;
  color: var(--ink-faint);
  font-size: 11.5px;
}

.crit-bar {
  height: 6px;
  border-radius: 99px;
  background: var(--card-soft);
  overflow: hidden;
}

.crit-bar i {
  display: block;
  height: 100%;
  border-radius: 99px;
  background: linear-gradient(90deg, #6faa86, #25794f);
}

.crit-bar--sample {
  opacity: 0.8;
}

.crit-bar--sample i {
  background: repeating-linear-gradient(
    45deg,
    #cbb88a,
    #cbb88a 5px,
    #ddd0b0 5px,
    #ddd0b0 10px
  );
}

.crit-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
}

.crit-goto,
.hint-chip {
  padding: 5px 11px;
  border-radius: 9px;
  border: 1px solid var(--gold-border);
  background: var(--gold-bg);
  color: var(--gold);
  font-size: 11.8px;
  font-weight: 700;
  cursor: pointer;
}

.rung-hint {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}

/* ---------- 赛季归档 ---------- */
.rank-seasons {
  padding: 12px 16px;
  border-radius: 16px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.rank-seasons h4 {
  margin: 0 0 6px;
  font-size: 14px;
  color: var(--gold);
}

.rank-seasons ul {
  margin: 0 0 6px;
  padding: 0 0 0 18px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 12.3px;
  color: var(--ink-dim);
}

.rank-seasons .muted {
  margin: 0;
  font-size: 11.5px;
}

/* ---------- 口径说明 ---------- */
.rank-note {
  padding: 14px 16px;
  border-radius: 16px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
}

.rank-note h4 {
  margin: 0 0 6px;
  font-size: 14px;
  color: var(--gold);
}

.rank-note ul {
  margin: 0;
  padding: 0 0 0 18px;
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12.3px;
  line-height: 1.75;
  color: var(--ink-dim);
}

.rank-note b {
  color: var(--ink);
}

.rank-note--warn {
  color: var(--danger);
}

/* ---------- 三玩法分标准 ---------- */
.rank-variants {
  padding: 14px 16px;
  border-radius: 16px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
}

.rank-variants h4 {
  margin: 0 0 6px;
  font-size: 14px;
  color: var(--gold);
}

.rank-variants .muted {
  margin: 0 0 8px;
  font-size: 11.8px;
  line-height: 1.8;
  color: var(--ink-dim);
}

.variant-matrix-wrap {
  overflow-x: auto;
}

.variant-matrix {
  width: 100%;
  min-width: 760px;
  border-collapse: collapse;
  font-size: 11.8px;
  line-height: 1.65;
}

.variant-matrix th,
.variant-matrix td {
  padding: 7px 8px;
  border-bottom: 1px solid var(--card-border);
  vertical-align: top;
  text-align: left;
}

.variant-matrix thead th {
  color: var(--gold);
  font-size: 12px;
  white-space: nowrap;
}

.variant-matrix thead small {
  display: block;
  font-size: 10.5px;
  font-weight: 400;
  color: var(--ink-faint);
}

.variant-matrix tbody th {
  white-space: nowrap;
  font-size: 11.8px;
}

.variant-matrix td p {
  margin: 4px 0 0;
  color: var(--ink-dim);
}

.src-chip {
  display: inline-block;
  padding: 1px 6px;
  border-radius: 6px;
  border: 1px solid transparent;
  font-size: 10px;
  font-weight: 700;
  white-space: nowrap;
}

.src-chip--measured {
  background: #e3f1e8;
  border-color: #b9dcc7;
  color: #1f7a45;
}

.src-chip--public {
  background: #e7edf6;
  border-color: #bfd0e5;
  color: #345f8c;
}

.src-chip--unset {
  background: var(--card);
  border-color: var(--card-border);
  color: var(--ink-faint);
}

.variant-cards {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
  margin: 10px 0;
}

.variant-detail {
  padding: 12px 13px;
  border-radius: 12px;
  background: var(--card);
  border: 1px solid var(--card-border);
  min-width: 0;
}

.variant-detail h5 {
  margin: 0;
  display: flex;
  align-items: baseline;
  gap: 6px;
  flex-wrap: wrap;
  font-size: 13.5px;
}

.variant-status {
  font-size: 10.5px;
  font-weight: 500;
  color: var(--ink-faint);
}

.variant-engine {
  margin: 6px 0 0;
  font-size: 11.8px;
  line-height: 1.7;
  color: var(--ink-dim);
}

.variant-detail h6 {
  margin: 10px 0 4px;
  font-size: 11.5px;
  color: var(--gold);
}

.variant-detail ul {
  margin: 0;
  padding: 0 0 0 16px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 11.8px;
  line-height: 1.7;
  color: var(--ink-dim);
}

.variant-detail ul b {
  color: var(--ink);
}

.variant-detail a {
  margin-left: 4px;
  color: var(--gold);
}

@media (max-width: 900px) {
  .rank-current {
    grid-template-columns: minmax(0, 1fr);
  }

  .variant-cards {
    grid-template-columns: minmax(0, 1fr);
  }

  .rank-current-side {
    padding-left: 0;
    padding-top: 12px;
    border-left: 0;
    border-top: 1px dashed var(--card-border);
  }

  .rank-metrics {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

/* 手机竖屏：卡片单列、按钮保留触摸高度 */
@media (max-width: 720px) {
  .rank {
    gap: 10px;
  }

  .rank-head-side .muted {
    display: none;
  }

  .rank-current {
    padding: 12px;
    gap: 10px;
  }

  .rank-current-main {
    gap: 10px;
  }

  .medal {
    min-width: 52px;
    padding: 10px 8px;
    font-size: 14px;
  }

  .rank-current-text h3 {
    font-size: 18px;
  }

  .metric b {
    font-size: 16px;
  }

  .rung {
    padding: 12px;
  }

  .crit-goto,
  .hint-chip {
    min-height: 34px;
  }
}
</style>
