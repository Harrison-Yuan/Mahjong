<script setup lang="ts">
import { computed } from 'vue'
import type { DrillFeedbackView, DrillKindKey, DrillQuestionView } from '../../api'
import TileFace from '../common/TileFace.vue'
import DrillFeedbackPanel from './DrillFeedbackPanel.vue'
import DrillOptionPanel from './DrillOptionPanel.vue'

const props = defineProps<{
  kind: DrillKindKey
  question: DrillQuestionView | null
  feedback: DrillFeedbackView | null
  selectedTile: number | null
  waitsSelected: number[]
  lastAnswer: number | null
  answered: boolean
  loading: boolean
  total: number
  accuracy: number
  streak: number
  bestStreak: number
  reviewing: boolean
}>()

/** 点一张手牌即作答的题型：选弃牌与防守题 */
const pickable = computed(() => props.kind === 'discard' || props.kind === 'defense')
const defense = computed(() => (props.kind === 'defense' ? props.question?.defense : null))

const emit = defineEmits<{
  (e: 'skip'): void
  (e: 'openGuide'): void
  (e: 'pickDiscard', index: number): void
  (e: 'submit', answer: number): void
  (e: 'toggleWait', index: number): void
  (e: 'next'): void
}>()
</script>

<template>
  <section class="problem-card">
    <div class="problem-head">
      <div class="problem-meta">
        <span class="pill">已练 <b>{{ total }}</b> 题</span>
        <span class="pill">正确率 <b>{{ accuracy }}%</b></span>
        <span class="pill pill--gold">连对 <b>{{ streak }}</b></span>
        <span class="pill">最佳连对 <b>{{ bestStreak }}</b></span>
      </div>
      <div class="problem-actions">
        <button type="button" class="btn-ghost guide-btn" @click="emit('openGuide')">
          方法指导
        </button>
        <button type="button" class="btn-ghost" :disabled="loading" title="快捷键 N" @click="emit('skip')">
          {{ reviewing ? '跳过' : question ? '换一题' : '加载中…' }} <kbd class="kbd">N</kbd>
        </button>
      </div>
    </div>

    <template v-if="question">
      <p v-if="question.pattern" class="question-pattern">
        <span class="tag tag--gold">题型 · {{ question.pattern }}</span>
      </p>
      <p class="prompt">
        <template v-if="kind === 'shanten'">
          下面这手 13 张牌是几向听？（0 向听 = 已经听牌）
        </template>
        <template v-else-if="kind === 'route'">
          下面这手 13 张牌最适合瞄准哪个牌型？（看对子、同花色与专用向听是否拖慢速度）
        </template>
        <template v-else-if="kind === 'ukeire'">
          下面这手 14 张牌，打掉
          <b>{{ question.discard?.label ?? '' }}</b>
          后，还剩多少张有效牌（摸到就能从 1 向听降到听牌的牌）？
        </template>
        <template v-else-if="kind === 'waits'">
          下面这手 13 张牌已经下叫（听牌），请选出<b>全部</b>能和牌的牌（可多选）。
        </template>
        <template v-else-if="kind === 'fan'">
          下面这手牌已经和牌：和牌张
          <b>{{ question.winTile?.label ?? '' }}</b>
          ，口径为
          <b>{{ question.selfDraw ? '自摸' : '点胡' }} · {{ question.hasPass ? '有豆（通行证）' : '无豆' }}</b>
          。这一手共几番？
        </template>
        <template v-else-if="kind === 'read'">
          中盘（牌墙剩 {{ question.wallRemaining }} 张，已打 {{ question.discardsTotal }} 张），
          下面这手 14 张是你的手牌。只根据三家对手的<b>牌河与副露</b>推测：谁的手牌最接近听牌？
        </template>
        <template v-else-if="kind === 'defense'">
          下面这手 14 张是你的手牌。先看三家对手的<b>副露与牌河</b>，判断谁最像听牌、该防谁。
        </template>
        <template v-else>
          下面这手 14 张牌，打哪一张能最快下叫 / 保持最快向听？（点击手牌选择）
        </template>
      </p>

      <!-- 防守题：牌局阶段 + 三家公开信息 -->
      <div v-if="defense" class="defense">
        <p class="defense-stage" :title="defense.stageFocus">
          <b>{{ defense.stageLabel }}</b>
          <span class="defense-wall">（牌墙剩 {{ defense.wallRemaining }} 张）</span>
          <span v-if="defense.stageFocus" class="defense-focus">{{ defense.stageFocus }}</span>
        </p>
        <div class="defense-opps">
          <div
            v-for="o in defense.opponents"
            :key="o.seat"
            class="defense-opp"
            :class="{ 'defense-opp--ting': o.declaredTing }"
          >
            <div class="defense-opp-head">
              <b>{{ o.name }}</b>
              <span class="tag" :title="`座位权重：点炮给${o.name}的代价倍数`">
                {{ o.name }} ×{{ o.pressure.toFixed(2) }}
              </span>
              <span class="tag tag--gold">听牌分 {{ o.tenpaiScore }} · {{ o.tenpaiLabel }}</span>
              <span v-if="o.declaredTing" class="tag tag--pass">已报听</span>
              <span v-if="o.hasPass" class="tag">有豆</span>
              <span class="muted">暗手 {{ o.handCount }} 张</span>
            </div>
            <div class="defense-opp-row">
              <span class="decomp-label">副露</span>
              <span v-if="!o.melds.length" class="muted">无</span>
              <span v-for="(m, mi) in o.melds" :key="`d-m-${mi}`" class="block-group block-group--meld">
                <TileFace :index="m.tile.index" :suit="m.tile.suit" :rank="m.tile.rank" size="xs" />
                <span class="block-kind">{{ m.label }}</span>
              </span>
            </div>
            <div class="defense-opp-row">
              <span class="decomp-label">牌河</span>
              <span v-if="!o.discards.length" class="muted">无</span>
              <TileFace
                v-for="(t, ti) in o.discards"
                :key="`d-r-${ti}`"
                :index="t.index"
                :suit="t.suit"
                :rank="t.rank"
                size="xs"
              />
            </div>
          </div>
        </div>
        <p class="defense-ask">这手牌该打哪一张？</p>
      </div>

      <div class="hand" :class="{ 'hand--pickable': pickable && !answered }">
        <button
          v-for="(t, i) in question.tiles"
          :key="`${t.index}-${i}`"
          type="button"
          class="tile-btn"
          :class="{
            'tile-btn--selected': pickable && selectedTile === t.index,
            'tile-btn--disabled': !pickable || answered,
          }"
          :disabled="!pickable || answered || loading"
          @click="emit('pickDiscard', t.index)"
        >
          <TileFace :index="t.index" :suit="t.suit" :rank="t.rank" size="l" />
        </button>
      </div>

      <DrillOptionPanel
        :kind="kind"
        :question="question"
        :feedback="feedback"
        :answered="answered"
        :loading="loading"
        :selected-tile="selectedTile"
        :last-answer="lastAnswer"
        :waits-selected="waitsSelected"
        @submit="emit('submit', $event)"
        @toggle-wait="emit('toggleWait', $event)"
      />

      <DrillFeedbackPanel
        v-if="feedback"
        :feedback="feedback"
        :question="question"
        :last-answer="lastAnswer"
        :loading="loading"
        @next="emit('next')"
      />
    </template>
  </section>
</template>
