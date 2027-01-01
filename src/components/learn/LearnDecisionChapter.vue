<script setup lang="ts">
import { computed, ref } from 'vue'
import TileFace from '../common/TileFace.vue'
import type {
  DrillKindKey,
  PriorityRuleView,
  RoleGuideView,
  ShapeCaseView,
  ShapeGroupView,
  ShapeGuideView,
} from '../../api'

const props = defineProps<{
  priorityRules: PriorityRuleView[]
  roleGuides: RoleGuideView[]
  shapeCase: ShapeCaseView
  shapeGroups: ShapeGroupView[]
  mastered: boolean
}>()

const emit = defineEmits<{ (e: 'practice', kind: DrillKindKey): void }>()

/** 图鉴两种看法：常见优先（学的时候先见世面）/ 留牌优先级优先（实战取舍时查） */
const shapeSort = ref<'occurrence' | 'priority'>('occurrence')

const sortedShapeGroups = computed<ShapeGroupView[]>(() => {
  const groups = [...props.shapeGroups]
  const head = (g: ShapeGroupView) => g.items[0]
  const pct = (g: ShapeGroupView) => head(g)?.occurrencePct ?? -1
  if (shapeSort.value === 'occurrence') {
    // 出现概率只按结构给（同结构各点位同概率），组内已由父层按优先级+进张排好
    return groups.sort((a, b) => pct(b) - pct(a))
  }
  return groups.sort((a, b) => a.priority - b.priority || pct(b) - pct(a))
})

/** 一组形状的策略角色（取组内最好的那条） */
function roleOf(group: ShapeGroupView): ShapeGuideView | null {
  if (!group.items.length) return null
  return group.items.reduce((best, s) => (s.priority < best.priority ? s : best))
}

/** 同家族的有效进张枚数是否随点位分档（分档才值得标名次，否则只是同一句话重复 N 遍） */
function ukeSpread(group: ShapeGroupView): number {
  const vals = group.items.map((s) => s.ukeTiles)
  return Math.max(...vals) - Math.min(...vals)
}

/** 角色 → 全局 tag 配色：定海=金、主力=绿、潜力=中性、替补=红（拆） */
function roleTag(priority: number): string {
  if (priority === 1) return 'tag--gold'
  if (priority === 2) return 'tag--green'
  if (priority === 4) return 'tag--pass'
  return 'tag--flex'
}

/** 一组形状的起手出现概率文案；无实测数据就返回 null，不编数。 */
function occurrenceLabel(items: ShapeGuideView[]): string | null {
  const vals = items.map((s) => s.occurrencePct).filter((v): v is number => v != null)
  if (!vals.length) return null
  const lo = Math.min(...vals)
  const hi = Math.max(...vals)
  return lo === hi ? `起手出现约 ${hi.toFixed(2)}%` : `起手出现约 ${lo.toFixed(2)}~${hi.toFixed(2)}%`
}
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
          <p class="play-meaning">{{ r.playMeaning }}</p>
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
    <h3 class="block-title">复合形四角色：图鉴上每个徽标的实战含义</h3>
    <p class="block-note">
      图鉴和图例里每个复合形都带一枚徽标（定海 / 主力 / 潜力 / 替补）。徽标不是名字好听，
      它决定这组牌<b>现在值几块</b>、<b>什么时候该拆</b>。四个角色按留牌优先级从高到低：
      定海形 → 主力形 → 潜力形 → 替补形；牌理是「先数块数满没满 → 再比块贡献 → 同贡献比进张 → 再同进张比点位」。
    </p>
    <div class="role-list">
      <article
        v-for="g in roleGuides"
        :key="g.role"
        class="role-card"
        :class="`role-card--${g.priority}`"
      >
        <div class="role-head">
          <span class="tag shape-role" :class="roleTag(g.priority)">{{ g.name }}</span>
          <span class="priority-rank">#{{ g.priority }}</span>
          <span class="role-cue">{{ g.cue }}</span>
        </div>
        <p class="role-measure muted">{{ g.measure }}</p>
        <p class="role-line"><b>实战含义</b>：{{ g.meaning }}</p>
        <p class="role-line"><b>怎么动它</b>：{{ g.whenToBreak }}</p>
        <p class="role-line role-line--pitfall"><b>常见错</b>：{{ g.pitfall }}</p>
        <div class="role-anchors">
          <span class="muted">代表牌型</span>
          <div v-for="(a, ai) in g.anchors" :key="ai" class="role-anchor-row">
            <TileFace
              v-for="(t, ti) in a"
              :key="ti"
              :index="t.index"
              :suit="t.suit"
              :rank="t.rank"
              size="xs"
            />
          </div>
        </div>
      </article>
    </div>
  </section>

  <section class="block">
    <h3 class="block-title">复合形策略图鉴：同花色多张牌怎么拆</h3>
    <div class="shape-sorter">
      <span class="muted">排序</span>
      <button
        type="button"
        class="sorter-btn"
        :class="{ 'sorter-btn--on': shapeSort === 'occurrence' }"
        @click="shapeSort = 'occurrence'"
      >
        按起手出现概率
      </button>
      <button
        type="button"
        class="sorter-btn"
        :class="{ 'sorter-btn--on': shapeSort === 'priority' }"
        @click="shapeSort = 'priority'"
      >
        按留牌优先级
      </button>
    </div>
    <p class="block-note">
      复合形 = 同一花色 3~5 张牌有多种搭子/面子拆法。以下全部形状由引擎按拆法枚举自动生成，不是死记牌例。
      <b>概率按结构给</b>：只取决于要几张、其中几张重复，与具体点位无关（200 万手实测，同结构各点位极差 ≤0.1pt，
      <code>calibration shape</code>）；<b>进张按点位给</b>：同一结构摆在边上和摆在中张差很多。
      同家族里进张档位完全相同的点位（如 二三四四 / 三四五五 / 四四五六 …）已折叠成一条代表，
      牌列在卡片末尾，不必逐个背。
    </p>
    <p class="block-note">
      卡片上的「进张 N 枚」是把 1~9 每一张都试一遍、只数真能让这组牌变强的（块数变多或保留块质量变高）：
      精确枚举、不是抽样，也比“理论剩 X 张”更严——账面等着的牌里，摸进来只是多一个死搭子的不计。
      同张数才可比：3 张 → 双嵌形 28.2 枚 &gt; 跳张/镜像两面 25.0 枚 &gt; 对子挂邻张 18.0 枚；
      4 张 → 四连形 24.0 枚 &gt; 对子+搭子 16.3 枚 &gt; 中膨形 14.9 枚 &gt; 刻子挂邻张 14.0 枚 &gt; 双对子 12.3 枚。
      点位比家族更要命：三四五六 有 28 枚进张、且 28 枚全都能一步多出成品面子；
      一二三四 只有 20 枚、0 枚能一步成面子。
    </p>
    <p class="block-note">
      推荐标识按「现在值几块 → 还能长出多少」定档（<code>shape_role</code>，阈值来自上面的实测档位）：
      <b>定海形</b>＝已含成品面子还多带一块（贡献 ≥3 单位），拆掉直接向听倒退；
      <b>主力形</b>＝一次拆出两块且进张 ≥16 枚，是主要弹性来源；
      <b>潜力形</b>＝只占一块但进张 ≥20 枚，块数没满时是最好的开新块料；
      <b>替补形</b>＝一块或窄进张（边张点位、双对子等），搭子过剩时先拆它。
    </p>
    <p class="block-note">
      「谁真的更容易胡」看整手实测（<code>calibration uke</code>，40 万组同种子配对，
      对照组是同样张数的随机万门牌 + 同一批填充牌）：
      四连形是唯一既涨受入（+4.24 枚）又降向听（−0.52 步）的家族；双嵌形涨 2.51 枚但向听不降
      （3 张本来就只占一块，价值全在后面的升级空间）；含成品面子的形状向听降得最多
      （面子+挂张 −0.77 步、五连形 −0.66 步），可整手受入反而低于随机散牌（30.3 / 36.1 枚 vs 42.4 枚）——
      因为「面子+搭子」4 块预算已经用满，多出来的进张换不来向听。
      所以取舍顺序是：<b>先数块数满没满</b>（没满就按 定海 &gt; 主力 &gt; 潜力 补块、从 替补 拆起），
      <b>再比块贡献</b>（units 大的留），<b>同贡献比进张</b>（枚数大的留），<b>再同进张比点位</b>（靠中张的留）。
    </p>
    <div class="shape-groups">
      <details
        v-for="(group, gi) in sortedShapeGroups"
        :key="group.family"
        class="shape-group"
        :open="gi < 2"
      >
        <summary class="shape-group-head">
          <b>{{ group.name }}</b>
          <span class="tag shape-role" :class="roleTag(roleOf(group)?.priority ?? 4)">
            {{ group.role }}
          </span>
          <span v-if="occurrenceLabel(group.items)" class="shape-occ">
            {{ occurrenceLabel(group.items) }}
          </span>
          <span v-if="ukeSpread(group) > 0" class="shape-occ">
            进张 {{ Math.min(...group.items.map((s) => s.ukeTiles)) }}~{{
              Math.max(...group.items.map((s) => s.ukeTiles))
            }} 枚 · {{ group.size }} 张里第 {{ group.rankInSize }}/{{ group.sizeCount }}
          </span>
          <span v-else class="shape-occ">进张均 {{ group.ukeAvg.toFixed(1) }} 枚</span>
          <span class="muted">{{ group.items.length }} 档 / {{ group.variants }} 个点位</span>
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
            <div class="shape-body">
              <p class="pattern-summary">
                <span class="tag shape-role" :class="roleTag(s.priority)">{{ s.role }}</span>
                {{ s.note }}
              </p>
              <p class="shape-meta">
                进张 {{ s.ukeTiles }} 枚（{{ s.ukeKinds }} 种）· 一步成面子 {{ s.ukeMeldTiles }} 枚 ·
                块贡献 {{ s.units }} ｜{{ s.roleHint }}
                <span v-if="s.also">｜同档点位 {{ s.also }}</span>
              </p>
            </div>
          </article>
        </div>
      </details>
    </div>
  </section>
</template>
