<script setup lang="ts">
import type { VariantInfoView } from '../../api'

defineProps<{
  variant: VariantInfoView
}>()
</script>

<template>
  <section class="variant-card">
    <header class="variant-head">
      <div>
        <p class="eyebrow">当前玩法 · {{ variant.status }}</p>
        <h3 class="variant-name">{{ variant.name }}</h3>
        <p class="variant-tile">{{ variant.tileSet }}</p>
      </div>
      <div class="variant-stance">
        <span class="variant-stance-label">教学策略主线</span>
        <p>{{ variant.stance }}</p>
      </div>
    </header>
    <div class="fold">
      <input id="fold-variant" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-variant">规则关键点 · 教学重点 · 专属策略</label>
      <div class="fold-body">
        <div class="variant-grid">
          <div>
            <h4>规则关键点</h4>
            <ul class="planning-points">
              <li v-for="(r, i) in variant.keyRules" :key="i">{{ r }}</li>
            </ul>
          </div>
          <div>
            <h4>当前教学重点</h4>
            <ul class="planning-points">
              <li v-for="(f, i) in variant.teachingFocus" :key="i">{{ f }}</li>
            </ul>
          </div>
        </div>
        <details class="variant-more">
          <summary>玩法专属策略 · 防守提示 · 后续玩法路线图</summary>
          <div class="variant-grid variant-grid--three">
            <div>
              <h4>玩法专属策略</h4>
              <ul class="planning-points">
                <li v-for="(n, i) in variant.variantNotes" :key="i">{{ n }}</li>
              </ul>
            </div>
            <div>
              <h4>防守与控损</h4>
              <ul class="planning-points">
                <li v-for="(n, i) in variant.defenseNotes" :key="i">{{ n }}</li>
              </ul>
            </div>
            <div>
              <h4>后续玩法（教学策略已预留）</h4>
              <div v-for="r in variant.roadmap" :key="r.kind" class="roadmap-item">
                <div class="roadmap-head">
                  <b>{{ r.name }}</b>
                  <span class="roadmap-status">{{ r.status }}</span>
                </div>
                <p>{{ r.stance }}</p>
                <ul class="planning-points">
                  <li v-for="(f, i) in r.focus" :key="i">{{ f }}</li>
                </ul>
              </div>
            </div>
          </div>
        </details>
      </div>
    </div>
  </section>
</template>
