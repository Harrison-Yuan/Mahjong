<script setup lang="ts">
import { computed } from 'vue'
import TileFace from '../common/TileFace.vue'
import type { DrillKindKey, TenpaiStrategyView, WaitShapeView } from '../../api'
import { selectedRulesetDetail } from '../../composables/useRuleset'

const props = defineProps<{
  waitShapes: WaitShapeView[]
  strategy: TenpaiStrategyView
  mastered: boolean
}>()

const emit = defineEmits<{ (e: 'practice', kind: DrillKindKey): void }>()

const wt = computed(() => props.strategy.waitTruth)
/** 只有启用了通行证门槛的预设，才展示「有豆 vs 无豆」这组对照 */
const showPassStats = computed(() => selectedRulesetDetail.value?.requiresPassForRon ?? true)

/** 实测 − 理论，带符号两位小数（与 calibration theory 的偏差口径一致） */
function bias(measured: number, theory: number): string {
  const d = measured - theory
  return `${d >= 0 ? '+' : '−'}${Math.abs(d).toFixed(2)}`
}

/** 最常见的一档「账面等 4 张」与多面听「等 8 张」，用来举例说明高估幅度 */
const fourTileRow = computed(() => wt.value.buckets.find((b) => b.label === '等 4 张'))
const eightTileRow = computed(() => wt.value.buckets.find((b) => b.label === '等 8 张'))
</script>

<template>
  <section class="block">
    <h3 class="block-title">听牌形态：先认清听口</h3>
    <p class="block-note">
      下叫后，和牌张剩余枚数越多，对手点炮或自己自摸的机会越大。下面每种形态的听牌张与剩余枚数都由引擎实时计算（示例均为未扣除场上可见牌的初始值）。
      注意这里是<b>账面枚数</b>（4 − 自己手里已有）：对手暗手里扣着的摸不到，墙内真值平均只有账面 ×{{ wt.wallFactor }}，换算见下方「账面 4 张 ≠ 墙里 4 张」。
    </p>
    <div class="wait-list">
      <article
        v-for="w in waitShapes"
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
      基于 {{ strategy.sampleHands }} 局（{{ strategy.sampleSeats }} 个座位样本）
      的四人专家口径 Bot 自对弈：以下胜率均为「人均（座位）」口径，用来验证上面的听口直觉，并纠正常见误区。
    </p>
    <div class="conclusion-list">
      <div v-for="(c, i) in strategy.conclusions" :key="i" class="conclusion">
        <span class="conclusion-index">{{ i + 1 }}</span>
        <span>{{ c }}</span>
      </div>
    </div>
  </section>

  <section class="stats-card wait-truth">
    <h3 class="block-title">账面 4 张 ≠ 墙里 4 张：下叫后的进张就是和牌张</h3>
    <p class="tenpai-intro">
      听牌之后，每一张有效进张都是直接的和牌张——「进张多」就直接等于「自摸机会大」，权重比没听牌时高得多。
      但听口上的「剩余 N 张」是账面枚数（4 − 自己手里已有）：除了自己的 13 张，还有 95 张看不见，
      其中只有 55 张在牌墙里能被摸到（其余 40 张在对手暗手里，摸不到）。
      所以估算自摸率之前，必须先把账面枚数折成墙内枚数——平均 ×{{ wt.wallFactor }}（= 55 ÷ 95）。
      直接拿账面枚数套概率，会高估 20 个百分点以上。
    </p>
    <div class="compare-grid">
      <div class="compare-card">
        <h4>A 天真口径：把账面枚数全当在墙里</h4>
        <div class="compare-metrics">
          <div>
            <span class="metric-value neg">{{ wt.naivePct }}%</span>
            <span class="metric-label">预测自摸率（高估）</span>
          </div>
          <div>
            <span class="metric-value neg">{{ bias(wt.measuredPct, wt.naivePct) }}pt</span>
            <span class="metric-label">实测 − 理论</span>
          </div>
        </div>
        <p class="muted">错在把「我还看得见 4 张」当成「牌墙里还有 4 张」。</p>
      </div>
      <div class="compare-card">
        <h4>B 期望口径：账面枚数 × {{ wt.wallFactor }}</h4>
        <div class="compare-metrics">
          <div>
            <span class="metric-value">{{ wt.expectedPct }}%</span>
            <span class="metric-label">预测自摸率</span>
          </div>
          <div>
            <span class="metric-value">{{ bias(wt.measuredPct, wt.expectedPct) }}pt</span>
            <span class="metric-label">实测 − 理论</span>
          </div>
        </div>
        <p class="muted">不数对手暗手也能算的近似法：误差不到 1pt，够在牌桌上用。</p>
      </div>
      <div class="compare-card">
        <h4>C 墙内真值：这一局牌墙里实际有几张</h4>
        <div class="compare-metrics">
          <div>
            <span class="metric-value">{{ wt.truthPct }}%</span>
            <span class="metric-label">理论自摸率</span>
          </div>
          <div>
            <span class="metric-value">{{ bias(wt.measuredPct, wt.truthPct) }}pt</span>
            <span class="metric-label">实测 − 理论</span>
          </div>
        </div>
        <p class="muted">真值口径应几乎等于实测——偏差接近 0 才说明公式没错。</p>
      </div>
      <div class="compare-card compare-card--good">
        <h4>实测自摸率（{{ wt.sampleHands }} 手听牌）</h4>
        <div class="compare-metrics">
          <div>
            <span class="metric-value pos">{{ wt.measuredPct }}%</span>
            <span class="metric-label">真实自摸率</span>
          </div>
          <div>
            <span class="metric-value">{{ wt.avgFace }} → {{ wt.avgWall }} 张</span>
            <span class="metric-label">平均账面 → 墙内枚数</span>
          </div>
        </div>
        <p class="muted">账面平均 {{ wt.avgFace }} 张，墙里平均只剩 {{ wt.avgWall }} 张（系数 {{ wt.wallFactor }}）。</p>
      </div>
    </div>
    <div class="table-wrap">
      <table class="data-table">
        <thead>
          <tr>
            <th>账面等张（4 − 自己已有）</th>
            <th>样本</th>
            <th>天真（账面全算）</th>
            <th>墙内真值</th>
            <th>实测</th>
            <th>天真高估</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="b in wt.buckets" :key="b.label">
            <td>{{ b.label }}</td>
            <td class="num">{{ b.n }}</td>
            <td class="num">{{ b.naivePct }}%</td>
            <td class="num">{{ b.truthPct }}%</td>
            <td class="num">{{ b.measuredPct }}%</td>
            <td class="num neg">+{{ (b.naivePct - b.measuredPct).toFixed(1) }}pt</td>
          </tr>
        </tbody>
      </table>
    </div>
    <p class="tenpai-intro">
      <template v-if="fourTileRow">
        读法：账面「{{ fourTileRow.label }}」是最常见的一档（{{ fourTileRow.n }} 手）——天真按 {{ fourTileRow.naivePct }}% 算，
        墙内真值只有 {{ fourTileRow.truthPct }}%，实测 {{ fourTileRow.measuredPct }}%，高估
        {{ (fourTileRow.naivePct - fourTileRow.measuredPct).toFixed(1) }}pt。把账面 4 张按 {{ wt.wallFactor }} 折算后，
         真值口径与实测对得上。
        <template v-if="eightTileRow">
          多面听「{{ eightTileRow.label }}」同理：天真 {{ eightTileRow.naivePct }}% → 实测 {{ eightTileRow.measuredPct }}%。
        </template>
      </template>
    </p>
    <p class="stats-note">
      口径：12000 手随机发牌恰好听牌的手牌，硬校验每张「剩余 = 4 − 自己手里已有」。A / B / C 三种口径都在同一个「牌墙 55 张、本家可摸 14 次」的框架下用超几何分布算，只有 C 用的是本局牌墙里实际枚数。
      记住三句话：① 下叫后进张 = 和牌张，权重最高；② 估算自摸率先按账面 ×{{ wt.wallFactor }}；③ 别拿「剩余 4 张」直接说「七成能自摸」。
    </p>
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
              <tr v-for="b in strategy.startShanten" :key="b.label">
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
                <tr v-for="b in strategy.waitRemaining" :key="b.label">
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
                <tr v-for="b in strategy.waitKinds" :key="b.label">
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
              <tr v-for="b in strategy.tenpaiTurn" :key="b.label">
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

      <section v-if="showPassStats" class="block">
        <h3 class="block-title">有豆 vs 无豆：通行证怎么放大收益</h3>
        <div class="compare-grid">
          <div
            v-for="p in strategy.passStats"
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
              <tr v-for="c in strategy.categoryNet" :key="c.label">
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
                <tr v-for="w in strategy.winMethod" :key="w.label">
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
                <tr v-for="f in strategy.fanNet" :key="f.name">
                  <td>{{ f.name }}</td>
                  <td class="num">{{ f.count }}</td>
                  <td class="num pos">+{{ f.avgNet }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </section>

      <p class="stats-note">{{ strategy.methodNote }}</p>
    </div>
  </details>

  <div class="case-actions">
    <button type="button" class="practice-btn" @click="emit('practice', 'waits')">
      去「专项练习 → 听口识别」检验听口
    </button>
    <span v-if="mastered" class="tag tag--green">已掌握</span>
  </div>
</template>
