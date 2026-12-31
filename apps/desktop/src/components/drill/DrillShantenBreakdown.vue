<script setup lang="ts">
import type { ShantenFeedbackView } from '../../api'
import TileFace from '../TileFace.vue'

defineProps<{ fb: ShantenFeedbackView }>()
</script>

<template>
  <!-- 向听拆解：具体面子 / 搭子 / 将牌 / 未用牌 -->
  <div class="breakdown">
    <div class="breakdown-chip">
      <span class="breakdown-num">{{ fb.melds }}</span>
      <span>组面子</span>
    </div>
    <div class="breakdown-chip">
      <span class="breakdown-num">{{ fb.taatsu }}</span>
      <span>组搭子</span>
    </div>
    <div class="breakdown-chip">
      <span class="breakdown-num">{{ fb.pair }}</span>
      <span>对将牌</span>
    </div>
    <div class="formula">
      向听 = 8 − 2×{{ fb.melds }} − {{ fb.taatsu }} − {{ fb.pair }} = {{ fb.answerExact }}
    </div>
  </div>

  <div class="fold">
    <input id="fold-decomp" class="fold-toggle" type="checkbox" />
    <label class="fold-head" for="fold-decomp">这手牌怎么拆出来的（面子 · 搭子 · 将）</label>
    <div class="fold-body">
    <div class="decomp">
      <div class="decomp-row">
        <span class="decomp-label">面子</span>
        <div class="decomp-groups">
          <span v-if="!fb.meldGroups.length" class="muted">无完整面子</span>
          <span
            v-for="(g, gi) in fb.meldGroups"
            :key="`meld-${gi}`"
            class="block-group block-group--meld"
          >
            <TileFace
              v-for="(t, ti) in g.tiles"
              :key="ti"
              :index="t.index"
              :suit="t.suit"
              :rank="t.rank"
              size="xs"
            />
            <span class="block-kind">{{ g.kind }}</span>
          </span>
        </div>
      </div>

      <div class="decomp-row">
        <span class="decomp-label">搭子</span>
        <div class="decomp-groups">
          <span v-if="!fb.taatsuGroups.length" class="muted">无搭子</span>
          <span
            v-for="(g, gi) in fb.taatsuGroups"
            :key="`taatsu-${gi}`"
            class="block-group block-group--taatsu"
          >
            <TileFace
              v-for="(t, ti) in g.tiles"
              :key="ti"
              :index="t.index"
              :suit="t.suit"
              :rank="t.rank"
              size="xs"
            />
            <span class="block-kind">{{ g.kind }}</span>
          </span>
        </div>
      </div>

      <div class="decomp-row">
        <span class="decomp-label">将牌</span>
        <div class="decomp-groups">
          <span v-if="!fb.pairGroup" class="muted">无将牌（还差一对作将，p = 0）</span>
          <span v-else class="block-group block-group--pair">
            <TileFace
              v-for="(t, ti) in fb.pairGroup"
              :key="ti"
              :index="t.index"
              :suit="t.suit"
              :rank="t.rank"
              size="xs"
            />
            <span class="block-kind">作将</span>
          </span>
        </div>
      </div>

      <div v-if="fb.leftovers.length" class="decomp-row">
        <span class="decomp-label">未用牌</span>
        <div class="decomp-groups">
          <TileFace
            v-for="(t, ti) in fb.leftovers"
            :key="`left-${ti}`"
            :index="t.index"
            :suit="t.suit"
            :rank="t.rank"
            size="xs"
          />
          <span class="muted">按浮牌处理，不参与公式</span>
        </div>
      </div>

      <div v-if="fb.shapeNotes.length" class="shape-notes">
        <span class="shape-notes-title">复合形取舍</span>
        <p v-for="(note, ni) in fb.shapeNotes" :key="`note-${ni}`">{{ note }}</p>
      </div>

      <p class="decomp-note">
        怎么算：① 每个完整面子（顺子 / 刻子）使向听减 2；② 每个搭子（两面 / 嵌张 / 边张 / 对子搭）减
        1；③ 有将牌再减 1。引擎枚举所有拆法，取向听最小的拆解（同分优先面子更多），代入公式 8 −
        2×面子 − 搭子 − 将。
      </p>
    </div>
    </div>
  </div>
</template>

<style scoped>
.breakdown {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.breakdown-chip {
  display: flex;
  align-items: baseline;
  gap: 5px;
  padding: 5px 10px;
  border-radius: 10px;
  background: var(--line);
  font-size: 12px;
  color: var(--ink-dim);
}

.breakdown-num {
  font-size: 17px;
  font-weight: 800;
  color: var(--gold);
}

.formula {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--ink);
}

.decomp {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  border-radius: 12px;
  background: rgba(0, 0, 0, 0.22);
  border: 1px solid var(--card-border);
}

.decomp-row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
}

.decomp-note {
  margin: 2px 0 0;
  font-size: 11.5px;
  line-height: 1.65;
  color: var(--ink-dim);
}

.shape-notes {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 9px 12px;
  border-radius: 10px;
  background: rgba(226, 189, 114, 0.08);
  border: 1px solid rgba(226, 189, 114, 0.28);
}

.shape-notes-title {
  font-size: 11.5px;
  font-weight: 700;
  color: var(--gold);
  letter-spacing: 0.04em;
}

.shape-notes p {
  margin: 0;
  font-size: 12px;
  line-height: 1.65;
  color: var(--ink);
}
</style>
