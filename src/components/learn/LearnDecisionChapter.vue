<script setup lang="ts">
import TileFace from '../common/TileFace.vue'
import type {
  DrillKindKey,
  PriorityRuleView,
  ShapeCaseView,
  ShapeGuideView,
} from '../../api'

defineProps<{
  priorityRules: PriorityRuleView[]
  shapeCase: ShapeCaseView
  shapeGroups: Array<{ family: string; name: string; items: ShapeGuideView[] }>
  mastered: boolean
}>()

const emit = defineEmits<{ (e: 'practice', kind: DrillKindKey): void }>()
</script>

<template>
  <section class="block">
    <h3 class="block-title">留牌优先级：从最该留到最该打</h3>
    <p class="block-note">
      决策顺序：先数手上有几组块（面子 + 搭子 + 对子），块数够了就按下面的质量从低到高拆；块数不够时优先补搭子、留复合形。
    </p>
    <div class="priority-list">
      <article
        v-for="r in priorityRules"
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
    <h3 class="block-title">实战案例：{{ shapeCase.title }}</h3>
    <div class="case-card">
      <p class="pattern-summary">{{ shapeCase.scenario }}</p>
      <div class="example-row">
        <TileFace
          v-for="(t, ti) in shapeCase.hand"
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
          v-for="b in shapeCase.bestDiscards"
          :key="b.index"
          class="wait-chip"
        >
          <TileFace :index="b.index" :suit="b.suit" :rank="b.rank" size="xs" />
          {{ b.label }}
        </span>
        <span class="muted">→ 打后 {{ shapeCase.bestShanten === 0 ? '直接听牌' : `${shapeCase.bestShanten} 向听` }}</span>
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
              v-for="c in shapeCase.candidates"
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
      <p class="takeaway">{{ shapeCase.takeaway }}</p>
      <div class="case-actions">
        <button type="button" class="practice-btn" @click="emit('practice', 'discard')">
          去「专项练习 → 快速下叫」练同类题
        </button>
        <span v-if="mastered" class="tag tag--green">已掌握</span>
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
