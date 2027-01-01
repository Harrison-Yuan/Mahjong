<script setup lang="ts">
import { computed } from 'vue'
import TileFace from '../common/TileFace.vue'
import type { CoachAdviceView, MemoryItemView, TableReadView } from '../../api'
import {
  barWidth,
  dangerClass,
  memoryKindName,
  suitLabel,
  tenpaiClass,
  topWaitTiles,
} from './playHelpers'

const props = defineProps<{
  coach: CoachAdviceView | null
  tableRead: TableReadView | null
  coachTab: 'coach' | 'read' | 'memory'
  coachSheet: boolean
  memoryItems: MemoryItemView[]
  memorySummary: string
  selectedTile: number | null
  clickableTiles: Set<number>
}>()

const emit = defineEmits<{
  (e: 'update:coachTab', value: 'coach' | 'read' | 'memory'): void
  (e: 'closeSheet'): void
  (e: 'playTile', index: number): void
}>()

/** 读牌按危险度从高到低排：单列堆叠时最需要防的排最前 */
const readsSorted = computed(() =>
  [...(props.tableRead?.opponents ?? [])].sort((a, b) => b.tenpaiScore - a.tenpaiScore),
)

const stageLabel = computed(() => props.tableRead?.stageLabel ?? '')
const stageFocus = computed(() => props.tableRead?.stageFocus ?? '')
/** 折叠头是手机上唯一可见的读牌标题，阶段直接写在里面 */
const readFoldHead = computed(
  () =>
    `读牌：谁在听牌 · 该防哪色（${stageLabel.value ? `${stageLabel.value} · ` : ''}巡目进度 ${
      props.tableRead?.stage ?? 0
    }%）`,
)

/** 座位权重文案：下家 1.15 / 对家 1.0 / 上家 0.9 */
function pressureTitle(pressure: number): string {
  return `座位权重 ×${pressure.toFixed(2)}：放铳给这家的代价系数（下家紧接着摸你下一张，权重最高）`
}
</script>

<template>
  <div v-if="coachSheet" class="sheet-backdrop" @click="emit('closeSheet')"></div>
  <aside class="cockpit-side" :class="{ 'cockpit-side--open': coachSheet }">
    <div class="sheet-head">
      <div class="sheet-tabs">
        <button
          type="button"
          class="sheet-tab"
          :class="{ 'sheet-tab--active': coachTab === 'coach' }"
          @click="emit('update:coachTab', 'coach')"
        >
          教练建议
        </button>
        <button
          type="button"
          class="sheet-tab"
          :class="{ 'sheet-tab--active': coachTab === 'read' }"
          @click="emit('update:coachTab', 'read')"
        >
          读牌
        </button>
        <button
          type="button"
          class="sheet-tab"
          :class="{ 'sheet-tab--active': coachTab === 'memory' }"
          @click="emit('update:coachTab', 'memory')"
        >
          关键记忆
        </button>
      </div>
      <button type="button" class="sheet-close" @click="emit('closeSheet')">完成</button>
    </div>

    <section v-if="coach" class="coach pane" :class="{ 'pane--active': coachTab === 'coach' }">
      <header class="coach-head">
        <div>
          <p class="eyebrow">实时教练 · 为什么这么打</p>
          <h2 class="coach-headline">{{ coach.headline }}</h2>
        </div>
        <div class="coach-metrics">
          <span class="coach-metric">
            <span>打后</span>
            <b>{{ coach.shantenAfter <= 0 ? '听牌' : `${coach.shantenAfter} 向听` }}</b>
          </span>
          <span class="coach-metric">
            <span>有效牌</span>
            <b>{{ coach.ukeireTotal }} 张</b>
          </span>
          <span class="coach-metric coach-metric--gold">
            <span>和牌概率参考</span>
            <b>{{ coach.winChancePct }}% · {{ coach.winChanceLabel }}</b>
          </span>
        </div>
      </header>

      <div v-if="coach.tenpaiWaits.length" class="coach-waits">
        <span class="muted">听牌：</span>
        <span v-for="w in coach.tenpaiWaits" :key="w.tile.index" class="coach-wait">
          <TileFace :index="w.tile.index" :suit="w.tile.suit" :rank="w.tile.rank" size="xs" />
          {{ w.tile.label }} × {{ w.remaining }}
        </span>
      </div>

      <ul class="coach-reasons">
        <li v-for="(r, i) in coach.reasons" :key="i">{{ r }}</li>
      </ul>

      <div class="coach-hints">
        <p v-if="coach.routeHint"><b>路线</b>{{ coach.routeHint }}</p>
        <p v-if="coach.gateHint"><b>门槛</b>{{ coach.gateHint }}</p>
        <p v-if="coach.chickenHint"><b>鸡牌</b>{{ coach.chickenHint }}</p>
        <p v-if="coach.defenseHint" class="coach-defense">
          <b>防守</b>{{ coach.defenseHint }}
        </p>
      </div>

      <div v-if="coach.shapeNotes.length" class="coach-shapes">
        <span class="coach-shapes-title">手上的复合形（别拆中间张）</span>
        <p v-for="(n, ni) in coach.shapeNotes" :key="`shape-${ni}`">{{ n }}</p>
      </div>

      <div
        v-if="
          coach.moves.length ||
          coach.effectiveDraws.length ||
          coach.improvementDraws.length ||
          coach.routeChances.length
        "
        class="fold"
      >
        <input id="fold-coach" class="fold-toggle" type="checkbox" />
        <label class="fold-head" for="fold-coach">为什么这么打 · 逐张进张 / 危险对比</label>
        <div class="fold-body">
          <div v-if="coach.moves.length" class="coach-moves">
            <p class="coach-moves-hint">点任意一行即可直接打出这张牌</p>
            <table class="coach-table">
              <thead>
                <tr>
                  <th>可打</th>
                  <th>打后</th>
                  <th>有效牌</th>
                  <th>和牌概率参考</th>
                  <th>危险度</th>
                  <th></th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="m in coach.moves"
                  :key="m.tile.index"
                  :class="{
                    'coach-row--best': m.isBest,
                    'coach-row--chosen': selectedTile === m.tile.index,
                    'coach-row--clickable': clickableTiles.has(m.tile.index),
                  }"
                  @click="emit('playTile', m.tile.index)"
                >
                  <td>
                    <span class="coach-tile">
                      <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
                      {{ m.tile.label }}
                    </span>
                  </td>
                  <td>{{ m.shantenAfter <= 0 ? '听牌' : `${m.shantenAfter} 向听` }}</td>
                  <td>{{ m.ukeireTotal }} 张</td>
                  <td>{{ m.winChancePct }}%</td>
                  <td>
                    <span class="danger-chip" :class="dangerClass(m.dangerScore)">
                      {{ m.dangerScore }} · {{ m.dangerLabel }}
                    </span>
                    <span
                      class="danger-deal-in muted"
                      :title="`约束采样：打这张牌约 ${m.dealInPct}% 被任意一家和牌`"
                    >
                      约 {{ m.dealInPct }}% 被和
                    </span>
                  </td>
                  <td><span v-if="m.isBest" class="coach-tag">推荐</span></td>
                </tr>
              </tbody>
            </table>
          </div>

          <div v-if="coach.effectiveDraws.length" class="draws">
            <h3 class="sub-title">应该等什么进张（按还能摸到的概率排序）</h3>
            <table class="coach-table">
              <thead>
                <tr>
                  <th>进张</th>
                  <th>牌墙剩</th>
                  <th>下张摸到</th>
                  <th>本局能等到</th>
                  <th>等什么 / 为什么</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="d in coach.effectiveDraws" :key="d.tile.index">
                  <td>
                    <span class="coach-tile">
                      <TileFace :index="d.tile.index" :suit="d.tile.suit" :rank="d.tile.rank" size="xs" />
                      {{ d.tile.label }}
                      <span v-if="d.isWin" class="coach-tag">和牌张</span>
                    </span>
                  </td>
                  <td>{{ d.remaining }} 张</td>
                  <td>{{ d.hitPct }}%</td>
                  <td>
                    <span class="arrive-bar">
                      <span class="arrive-fill" :style="{ width: d.arrivePct + '%' }" />
                    </span>
                    {{ d.arrivePct }}%
                  </td>
                  <td class="muted">{{ d.why }}</td>
                </tr>
              </tbody>
            </table>
          </div>

          <div v-if="coach.improvementDraws.length" class="draws improvement-draws">
            <h3 class="sub-title">改良牌：摸到不降向听，但能把牌型改顺（一层前瞻）</h3>
            <table class="coach-table">
              <thead>
                <tr>
                  <th>改良牌</th>
                  <th>牌墙剩</th>
                  <th>下张摸到</th>
                  <th>本局能等到</th>
                  <th>摸到后</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="d in coach.improvementDraws" :key="d.tile.index">
                  <td>
                    <span class="coach-tile">
                      <TileFace :index="d.tile.index" :suit="d.tile.suit" :rank="d.tile.rank" size="xs" />
                      {{ d.tile.label }}
                    </span>
                  </td>
                  <td>{{ d.remaining }} 张</td>
                  <td>{{ d.hitPct }}%</td>
                  <td>
                    <span class="arrive-bar">
                      <span class="arrive-fill" :style="{ width: d.arrivePct + '%' }" />
                    </span>
                    {{ d.arrivePct }}%
                  </td>
                  <td class="muted">{{ d.why }}</td>
                </tr>
              </tbody>
            </table>
          </div>

          <div v-if="coach.routeChances.length" class="routes">
            <h3 class="sub-title">做牌概率与推断逻辑</h3>
            <ul class="route-list">
              <li v-for="r in coach.routeChances" :key="r.routeId">
                <b>{{ r.label }}</b>
                <span class="read-conf">承诺 {{ r.arrivePct }}%</span>
                <span class="muted"
                  >（{{ r.fan }} 番，还差 {{ r.distance }} 步；顺其自然 {{ r.naturalPct }}%，溢价
                  {{ r.edge >= 0 ? '+' : '' }}{{ r.edge.toFixed(1) }} 分/局）</span
                >
                <p class="route-basis muted">{{ r.basis }}</p>
              </li>
            </ul>
          </div>

          <p class="coach-basis">{{ coach.winChanceBasis }}</p>
        </div>
      </div>
    </section>

    <section
      v-if="coach?.memory.length || tableRead?.memory.length"
      class="memory fold pane"
      :class="{ 'pane--active': coachTab === 'memory' }"
    >
      <input id="fold-memory" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-memory">本局关键记忆：安全牌 · 雷区 · 报听（{{ memoryItems.length }} 条）</label>
      <header class="reads-head">
        <div>
          <p class="eyebrow">记这几条就够 · 负担最低、最影响胜率</p>
          <h2 class="reads-title">本局关键记忆清单</h2>
        </div>
        <span class="muted">{{ memorySummary }}</span>
      </header>
      <div class="fold-body">
        <div class="memory-grid">
          <article v-for="(m, mi) in memoryItems" :key="`${m.kind}-${mi}`" class="memory-card">
            <div class="memory-head">
              <span class="memory-badge" :class="`memory-badge--${m.kind}`">{{ memoryKindName(m.kind) }}</span>
              <b>{{ m.title }}</b>
            </div>
            <p class="memory-detail">{{ m.detail }}</p>
            <div v-if="m.tiles.length" class="memory-tiles">
              <span class="muted">安全牌：</span>
              <TileFace
                v-for="t in m.tiles"
                :key="t.index"
                :index="t.index"
                :suit="t.suit"
                :rank="t.rank"
                size="xs"
              />
            </div>
          </article>
        </div>
        <p class="read-legend muted">
          推断逻辑：记「谁已报听 / 接近听牌」→ 打它牌河出现过的牌（熟张）；记「哪一色它几乎没打过」→ 那色生张别送；
          记「全场现物」→ 三家都打过的牌绝对安全。其余牌河细节交给教练，不需要背。
        </p>
      </div>
    </section>

    <section
      v-if="tableRead && tableRead.opponents.length"
      class="reads fold pane"
      :class="{ 'pane--active': coachTab === 'read' }"
    >
      <input id="fold-reads" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-reads">{{ readFoldHead }}</label>
      <header class="reads-head">
        <div>
          <p class="eyebrow">牌桌读牌 · 依据公开牌面推断</p>
          <h2 class="reads-title">对手可能在做什么</h2>
        </div>
        <div class="stage-meter" :title="`巡目进度 ${tableRead.stage}%，越高风险越需要防`">
          <span v-if="stageLabel" class="stage-badge" :title="stageFocus">{{ stageLabel }}</span>
          <span class="stage-label muted">巡目进度 {{ tableRead.stage }}%</span>
          <span class="stage-track"><span class="stage-fill" :style="{ width: barWidth(tableRead.stage) }"></span></span>
        </div>
      </header>
      <p v-if="stageFocus" class="stage-focus muted">{{ stageLabel }}重点：{{ stageFocus }}</p>
      <div class="fold-body">
        <div class="reads-grid">
          <article
            v-for="r in readsSorted"
            :key="r.seat"
            class="read-card"
            :class="{ 'read-card--alert': r.tenpaiScore >= 80 }"
          >
            <div class="read-top">
              <b class="read-name">{{ r.name }}</b>
              <span class="danger-chip" :class="tenpaiClass(r.tenpaiScore)">
                {{ r.tenpaiLabel }} {{ r.tenpaiScore }}
              </span>
            </div>
            <span class="read-bar">
              <span
                class="read-bar-fill"
                :class="tenpaiClass(r.tenpaiScore)"
                :style="{ width: barWidth(r.tenpaiScore) }"
              ></span>
            </span>
            <div class="read-tags">
              <span v-if="r.declaredTing" class="tag tag--gold">报听</span>
              <span v-if="r.hasPass" class="tag tag--green">有豆可点胡</span>
              <span v-if="r.meldCount" class="tag">副露 {{ r.meldCount }} 组</span>
              <span class="tag">{{ suitLabel(r) }}</span>
              <span class="tag tag--weight" :title="pressureTitle(r.pressure)">
                权重 ×{{ r.pressure.toFixed(2) }}
              </span>
            </div>
            <ul v-if="r.routes.length" class="read-routes">
              <li v-for="rt in r.routes" :key="rt.routeId">
                <span class="read-route-name">{{ rt.label }}</span>
                <span class="read-conf">{{ rt.confidence }}%</span>
                <span class="read-evidence muted">{{ rt.evidence }}</span>
              </li>
            </ul>
            <div v-if="r.samplesUsed > 0" class="read-waits">
              <span class="read-waits-title muted">
                高危和牌张 · 采样 {{ r.samplesUsed }} 手
                {{ r.declaredTing ? '（已报听按 100% 计）' : `（按听牌概率 ${r.tenpaiScore}% 折算）` }}
              </span>
              <span class="read-waits-list">
                <span
                  v-for="w in topWaitTiles(r.dealInPct)"
                  :key="w.index"
                  class="read-wait-chip"
                  :title="`已听牌时条件概率 ${r.conditionalPct[w.index] ?? 0}%`"
                >
                  {{ w.label }} {{ w.pct }}%
                </span>
                <span v-if="!topWaitTiles(r.dealInPct).length" class="muted">暂无高危张</span>
              </span>
            </div>
            <p v-if="r.notes[0]" class="read-note muted">{{ r.notes[0] }}</p>
          </article>
        </div>
        <p class="read-legend muted">
          推断只看牌河与副露：某花色几乎不打 = 可能在收集；碰杠越多 = 听牌越近；打过的牌（熟张）相对安全。
        </p>
      </div>
    </section>
  </aside>
</template>
