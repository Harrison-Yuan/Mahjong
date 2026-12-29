<script setup lang="ts">
import TileFace from './TileFace.vue'
import type { DiscardCandidate, HandAnalysis, ScoreSheet, Wait } from '../api'

defineProps<{
  analysis: HandAnalysis
}>()

function shantenLabel(n: number): string {
  if (n < 0) return '已和牌'
  if (n === 0) return '听牌'
  return `${n} 向听`
}

function mainFanSummary(sheet: ScoreSheet): string {
  const mains = sheet.lines.filter((l) => l.kind === 'main_fan')
  if (mains.length === 0) return '—'
  return mains.map((l) => `${l.label} ${l.value}番`).join(' + ')
}

function additiveSummary(sheet: ScoreSheet): string {
  const adds = sheet.lines.filter((l) => l.kind === 'additive')
  if (adds.length === 0) return ''
  return adds.map((l) => `${l.label} +${l.value}`).join('、')
}

function waitMainFans(w: Wait): ScoreSheet {
  return w.byDiscard
}

function candidateRank(index: number): string {
  return ['首选', '次选', '第三', '第四', '第五'][index] ?? `#${index + 1}`
}

function candidateShantenText(c: DiscardCandidate): string {
  return shantenLabel(c.shantenAfter)
}
</script>

<template>
  <aside class="panel">
    <section class="card hero">
      <div class="hero-row">
        <div>
          <p class="eyebrow">本家手牌分析</p>
          <p class="hero-shanten">
            {{ analysis.winning ? '已和牌' : shantenLabel(analysis.shanten.best) }}
          </p>
          <p class="hero-sub">
            标准型 {{ shantenLabel(analysis.shanten.standard) }}
            <template v-if="analysis.shanten.sevenPairs !== null">
              · 七对 {{ shantenLabel(analysis.shanten.sevenPairs) }}
            </template>
          </p>
        </div>
        <div class="hero-badge" :class="{ 'hero-badge--win': analysis.winning }">
          {{ analysis.structuralTiles }} 张
        </div>
      </div>
      <div v-if="!analysis.winning && analysis.structuralTiles === 13" class="hero-foot">
        <span class="pill">进张 <b>{{ analysis.ukeire.total }}</b> 张</span>
        <span v-if="analysis.tenpai.length" class="pill pill--gold">
          已听牌 · {{ analysis.tenpai.length }} 种
        </span>
      </div>
    </section>

    <section v-if="analysis.tenpai.length" class="card">
      <h3>听牌 / 胡牌类型</h3>
      <div class="wait-list">
        <div v-for="w in analysis.tenpai" :key="w.tile.index" class="wait">
          <TileFace
            :index="w.tile.index"
            :suit="w.tile.suit"
            :rank="w.tile.rank"
            size="s"
          />
          <div class="wait-body">
            <div class="wait-title">
              <span>{{ w.tile.label }}</span>
              <span class="muted">剩 {{ w.remaining }} 张</span>
            </div>
            <div class="wait-fans">
              {{ mainFanSummary(waitMainFans(w)) }}
              <span class="fan-total">{{ w.byDiscard.fanTotal }} 番</span>
            </div>
            <div class="wait-meta">
              <span class="tag" :class="w.byDiscard.canWinByDiscard ? 'tag--ok' : 'tag--warn'">
                {{ w.byDiscard.canWinByDiscard ? '可点胡' : '仅可自摸' }}
              </span>
              <span class="muted">自摸 {{ w.bySelfDraw.fanTotal }} 番</span>
              <span v-if="additiveSummary(w.byDiscard)" class="muted">
                {{ additiveSummary(w.byDiscard) }}
              </span>
            </div>
            <p v-if="w.byDiscard.gateReason" class="gate-reason">{{ w.byDiscard.gateReason }}</p>
          </div>
        </div>
      </div>
    </section>

    <section v-if="analysis.fanPotential.length" class="card">
      <h3>这手牌适合做什么</h3>
      <div class="potential-list">
        <div v-for="p in analysis.fanPotential" :key="p.fanId + p.distance" class="potential">
          <div class="potential-head">
            <span class="potential-name">{{ p.name }}</span>
            <span class="potential-value">{{ p.value }} 番</span>
            <span class="muted">{{ shantenLabel(p.distance) }}</span>
          </div>
          <div class="progress">
            <span :style="{ width: `${Math.round(p.progress * 100)}%` }" />
          </div>
          <p class="potential-note">{{ p.note }}</p>
        </div>
      </div>
    </section>

    <section v-if="analysis.routes.length" class="card">
      <h3>路线</h3>
      <div class="route-list">
        <div v-for="r in analysis.routes" :key="r.name" class="route">
          <div class="route-head">
            <span class="route-name">{{ r.name }}</span>
            <span class="muted">
              {{ shantenLabel(r.shanten) }}
              <template v-if="r.ukeireTotal > 0"> · 进张 {{ r.ukeireTotal }}</template>
              · {{ r.expectedFanMin }}{{ r.expectedFanMax > r.expectedFanMin ? `~${r.expectedFanMax}` : '' }} 番
            </span>
          </div>
          <p class="route-note">{{ r.note }}</p>
        </div>
      </div>
    </section>

    <section v-if="analysis.discardAdvice.length" class="card">
      <h3>打牌建议</h3>
      <div class="candidates">
        <div
          v-for="(c, i) in analysis.discardAdvice"
          :key="c.tile.index"
          class="candidate"
          :class="{ 'candidate--top': i === 0 }"
        >
          <div class="candidate-head">
            <span class="rank-badge" :class="{ 'rank-badge--top': i === 0 }">{{ candidateRank(i) }}</span>
            <TileFace
              :index="c.tile.index"
              :suit="c.tile.suit"
              :rank="c.tile.rank"
              size="s"
            />
            <div class="candidate-metrics">
              <span>{{ candidateShantenText(c) }}</span>
              <span class="muted">进张 {{ c.ukeire.total }}</span>
            </div>
          </div>
          <ul class="reasons">
            <li
              v-for="r in c.reasons"
              :key="r.code"
              :class="{ 'reason--warn': r.code === 'shanten_regress' || r.code === 'chicken_loss' }"
            >
              {{ r.text }}
            </li>
          </ul>
        </div>
      </div>
    </section>

    <section v-else-if="!analysis.winning" class="card muted-card">
      <p>当前为 {{ analysis.structuralTiles }} 张手牌（等待摸牌），摸牌后给出打牌优先级建议。</p>
    </section>

    <section class="card">
      <h3>鸡牌提示</h3>
      <div class="chicken">
        <span class="pill">幺鸡 × {{ analysis.chicken.yaojiCount }}</span>
        <span class="pill">乌骨鸡 × {{ analysis.chicken.wugujiCount }}</span>
        <span class="pill pill--gold">潜在鸡分约 {{ analysis.chicken.potentialFan }} 番</span>
      </div>
      <ul class="chicken-notes">
        <li v-for="(note, i) in analysis.chicken.notes" :key="i">{{ note }}</li>
      </ul>
    </section>
  </aside>
</template>

<style scoped>
.panel {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
}

.card {
  border-radius: 16px;
  padding: 14px 16px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.card h3 {
  margin: 0 0 10px;
  font-size: 13.5px;
  font-weight: 700;
  letter-spacing: 0.05em;
  color: var(--gold);
}

.hero {
  background: linear-gradient(150deg, #f8eed8, var(--card));
  border-color: var(--gold-border);
}

.hero-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.eyebrow {
  margin: 0;
  font-size: 11.5px;
  letter-spacing: 0.12em;
  color: var(--ink-dim);
}

.hero-shanten {
  margin: 4px 0 2px;
  font-size: 26px;
  font-weight: 800;
  color: var(--ink);
  letter-spacing: 0.02em;
}

.hero-sub {
  margin: 0;
  font-size: 12px;
  color: var(--ink-dim);
}

.hero-badge {
  flex: none;
  padding: 5px 11px;
  border-radius: 999px;
  font-size: 12px;
  font-weight: 700;
  color: #2c1d04;
  background: linear-gradient(180deg, #f0d28c, #c99b47);
}

.hero-badge--win {
  background: linear-gradient(180deg, #cbe8d4, #92cba9);
  color: #123a24;
}

.hero-foot {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
  margin-top: 10px;
}

.pill {
  font-size: 12px;
  padding: 4px 10px;
  border-radius: 999px;
  background: var(--card-soft);
  border: 1px solid var(--card-border);
  color: var(--ink-dim);
}

.pill b {
  color: var(--ink);
  margin: 0 2px;
}

.pill--gold {
  color: var(--gold);
  border-color: var(--gold-border);
}

.muted {
  color: var(--ink-dim);
  font-size: 12px;
}

.wait-list,
.potential-list,
.route-list,
.candidates {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.wait {
  display: flex;
  gap: 10px;
  padding: 9px 10px;
  border-radius: 12px;
  background: var(--card-soft);
}

.wait-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.wait-title {
  display: flex;
  align-items: baseline;
  gap: 8px;
  font-size: 13.5px;
  font-weight: 700;
}

.wait-fans {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
  color: var(--ink);
  flex-wrap: wrap;
}

.fan-total {
  color: var(--gold);
  font-weight: 700;
}

.wait-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
}

.tag {
  font-size: 11.5px;
  padding: 2px 7px;
  border-radius: 6px;
  font-weight: 700;
}

.tag--ok {
  background: var(--ok-bg);
  color: var(--ok);
}

.tag--warn {
  background: var(--warn-bg);
  color: var(--warn);
}

.gate-reason {
  margin: 2px 0 0;
  font-size: 11.5px;
  color: var(--warn);
  line-height: 1.5;
}

.potential {
  padding: 9px 10px;
  border-radius: 12px;
  background: var(--card-soft);
}

.potential-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
}

.potential-name {
  font-size: 13.5px;
  font-weight: 700;
}

.potential-value {
  font-size: 12px;
  color: var(--gold);
  font-weight: 700;
}

.progress {
  margin: 7px 0 6px;
  height: 5px;
  border-radius: 999px;
  background: var(--line);
  overflow: hidden;
}

.progress span {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: linear-gradient(90deg, #c08c3c, #e0b96e);
}

.potential-note,
.route-note {
  margin: 0;
  font-size: 11.5px;
  line-height: 1.55;
  color: var(--ink-dim);
}

.route {
  padding: 8px 10px;
  border-radius: 12px;
  background: var(--card-soft);
}

.route-head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 6px;
  margin-bottom: 3px;
}

.route-name {
  font-size: 13px;
  font-weight: 700;
}

.candidate {
  padding: 10px 11px;
  border-radius: 12px;
  background: var(--card-soft);
  border: 1px solid transparent;
}

.candidate--top {
  border-color: var(--gold-border);
  background: var(--gold-bg);
}

.candidate-head {
  display: flex;
  align-items: center;
  gap: 10px;
}

.rank-badge {
  flex: none;
  font-size: 11px;
  font-weight: 700;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--line);
  color: var(--ink-dim);
}

.rank-badge--top {
  background: linear-gradient(180deg, #f0d28c, #c99b47);
  color: #2c1d04;
}

.candidate-metrics {
  display: flex;
  flex-direction: column;
  gap: 1px;
  font-size: 12.5px;
  font-weight: 600;
}

.reasons {
  margin: 8px 0 0;
  padding-left: 16px;
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--ink-dim);
}

.reasons li::marker {
  color: var(--gold-dim);
}

.reason--warn {
  color: var(--warn);
}

.muted-card p {
  margin: 0;
  font-size: 12.5px;
}

.chicken {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
  margin-bottom: 9px;
}

.chicken-notes {
  margin: 0;
  padding-left: 16px;
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--ink-dim);
}

@media (max-width: 720px) {
  .panel {
    gap: 8px;
  }
  .card {
    padding: 12px;
    border-radius: 14px;
  }
  .hero-shanten {
    font-size: 22px;
  }
  .wait,
  .potential,
  .route,
  .candidate {
    padding: 8px 9px;
  }
  .candidate-head {
    flex-wrap: wrap;
    gap: 8px;
  }
  .candidate-metrics {
    flex-direction: row;
    gap: 8px;
  }
}
</style>
