<script setup lang="ts">
import TileFace from '../common/TileFace.vue'
import type { DrillKindKey, TenpaiStrategyView, WaitShapeView } from '../../api'

defineProps<{
  waitShapes: WaitShapeView[]
  strategy: TenpaiStrategyView
  mastered: boolean
}>()

const emit = defineEmits<{ (e: 'practice', kind: DrillKindKey): void }>()
</script>

<template>
  <section class="block">
    <h3 class="block-title">听牌形态：先认清听口</h3>
    <p class="block-note">
      下叫后，和牌张剩余枚数越多，对手点炮或自己自摸的机会越大。下面每种形态的听牌张与剩余枚数都由引擎实时计算（示例均为未扣除场上可见牌的初始值）。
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

      <section class="block">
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
