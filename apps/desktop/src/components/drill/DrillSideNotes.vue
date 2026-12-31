<script setup lang="ts">
import type { DrillKindKey } from '../../api'

withDefaults(defineProps<{ kind: DrillKindKey; expanded?: boolean }>(), { expanded: false })
</script>

<template>
  <aside class="side" :class="{ 'side--expanded': expanded }">
    <section class="side-card fold">
      <h3>新手三步数向听</h3>
      <input id="fold-side-shanten" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-side-shanten">新手三步数向听</label>
      <div class="fold-body">
        <ol class="steps">
          <li>
            <b>数面子</b>：手里的顺子、刻子（碰 / 杠也算）各算 1 组，记为 m。
          </li>
          <li>
            <b>数搭子</b>：还差 1 张成面子的两张牌（两面、嵌张、边张、对子搭），记为 t；
            面子 + 搭子最多凑 4 组。
          </li>
          <li>
            <b>数将牌</b>：有一对可作将就记 p = 1，没有记 0。
          </li>
        </ol>
        <div class="formula formula--card">向听 = 8 − 2×m − t − p</div>
        <ul class="tips">
          <li><b>0 向听</b> = 已经听牌（下叫）；<b>1 向听</b> = 再进一张有效牌就能听牌。</li>
          <li>先数完整面子，再看搭子；不要先纠结打哪张，结构看清了答案自然出来。</li>
          <li>有 4 对以上时再考虑七对路线（练习里先只出标准型题目）。</li>
        </ul>
      </div>
    </section>

    <section v-if="kind === 'route'" class="side-card fold">
      <h3>做牌三步法</h3>
      <input id="fold-side-route" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-side-route">做牌三步法</label>
      <div class="fold-body">
        <ol class="steps">
          <li><b>看结构</b>：对子多 → 七对 / 大对子；同花色多 → 清一色；散牌 → 平胡速攻。</li>
          <li><b>算差距</b>：目标牌型的专用向听不能比最快向听慢，否则先放弃（本练习按此判定目标）。</li>
          <li>
            <b>算承诺成本</b>：20 万局自对弈实测——为大牌锁死牌型（不碰、不拆形）本身要付分，
            只有实测溢价为正才值得改做。
          </li>
        </ol>
        <ul class="tips">
          <li>
            <b>七对</b>：起手 ≥5 对就把七对当目标，但<b>不要为它拒绝碰牌</b>：专家口径实测锁死七对 1
            向听只是持平、2 向听起每局亏 11~15 分，而顺其自然本就有 14%（1 向听）的出现率；已 6
            对听牌时才是真的做七对。
          </li>
          <li><b>大对子</b>：专家口径下承诺做牌同样亏（-2 ~ -10 分/局）；碰牌顺就顺势做，别为它硬拆两面。</li>
          <li>
            <b>清一色</b>：唯一可能微正的路线，但只有专用 ≤2 向听（同花色 ≥10 张、零滞后）才有 +1.5~2
            分/局，3 向听起转负，4 向听以上强做每局亏 3~10 分。
          </li>
          <li><b>捉鸡</b>：能早下叫保听 &gt; 有豆 / ≥5 番点胡 &gt; 无豆平胡单靠自摸。</li>
        </ul>
      </div>
    </section>

    <section v-else-if="kind === 'read'" class="side-card fold">
      <h3>读牌三步猜手牌</h3>
      <input id="fold-side-read" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-side-read">读牌三步猜手牌</label>
      <div class="fold-body">
        <ol class="steps">
          <li><b>看副露</b>：副露越多、越晚，越接近听牌；碰了两组刻子的通常只差一组面子。</li>
          <li>
            <b>看牌河</b>：中张连打多半在收同花色（清一色）；几乎不打某门、只打边张孤张，说明在留那门的搭子。
          </li>
          <li><b>看熟张与节奏</b>：牌河里已有的牌是现物；中盘后突然改打生张，往往已经听牌。</li>
        </ol>
        <ul class="tips">
          <li><b>已报听</b>是明牌线索：报听家一定听牌，优先防他。</li>
          <li><b>有豆</b>的对手可以无门槛点胡平胡，比没豆的更要防。</li>
          <li>三家都接近时，选<b>副露更多 + 牌河更整齐</b>的那家；暗手张数少（副露多）不代表牌差。</li>
        </ul>
      </div>
    </section>

    <section v-else class="side-card fold">
      <h3>快速下叫口诀</h3>
      <input id="fold-side-discard" class="fold-toggle" type="checkbox" />
      <label class="fold-head" for="fold-side-discard">快速下叫口诀</label>
      <div class="fold-body">
        <ul class="tips">
          <li><b>向听优先</b>：先保证打完后向听最小，再比进张。</li>
          <li>
            <b>同向听比进张</b>：有效牌剩余张数越多，下叫和和牌概率越高（两面约 8 张，嵌张 / 边张 /
            双碰 4 张）。
          </li>
          <li><b>小口诀</b>：先打孤张和边张，留住中张与两面；对子多了看七对，碰牌多了看大对子。</li>
          <li><b>无豆提醒</b>：捉鸡无通行证时平胡只能自摸，能杠就杠，或做 ≥5 番牌型（大对子 / 单钓 / 七对）。</li>
        </ul>
      </div>
    </section>
  </aside>
</template>

<style scoped>
.side {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.side-card {
  border-radius: 16px;
  padding: 15px 17px;
  background: var(--card);
  border: 1px solid var(--card-border);
}

.side-card h3 {
  margin: 0 0 9px;
  font-size: 13.5px;
  color: var(--gold);
  letter-spacing: 0.04em;
}

.steps,
.tips {
  margin: 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--ink-dim);
}

.steps {
  margin-bottom: 10px;
}

.steps b,
.tips b {
  color: var(--ink);
}

.tips {
  margin-top: 9px;
}

.formula {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--ink);
}

.formula--card {
  padding: 9px 12px;
  border-radius: 10px;
  background: var(--gold-bg);
  color: var(--gold);
  text-align: center;
  font-size: 14px;
  letter-spacing: 0.02em;
}

@media (min-width: 1001px) {
  .side {
    position: sticky;
    top: 14px;
    max-height: calc(100vh - 28px);
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
  }
}

@media (max-width: 720px) {
  .side-card {
    padding: 12px;
    border-radius: 14px;
  }
  .side-card h3 {
    display: none;
  }
  .fold-body .tips,
  .fold-body .steps {
    margin-top: 8px;
  }
  /* 在方法指导弹层里：直接展开全文，不再让用户点一次折叠 */
  .side--expanded .side-card h3 {
    display: block;
    margin-bottom: 8px;
  }
  .side--expanded .fold-head,
  .side--expanded .fold-toggle {
    display: none;
  }
  .side--expanded .fold-body {
    display: block;
  }
}
</style>
