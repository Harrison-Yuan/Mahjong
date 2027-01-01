<script setup lang="ts">
import TileFace from '../common/TileFace.vue'
import type { TermView } from '../../api'

defineProps<{
  essentialTerms: TermView[]
  termGroups: Array<{ category: string; terms: TermView[] }>
  termCount: number
}>()
</script>

<template>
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
      <span class="muted">共 {{ termCount }} 条 · 按分类查阅</span>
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
