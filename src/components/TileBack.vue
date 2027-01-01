<script setup lang="ts">
withDefaults(defineProps<{ size?: 'xs' | 's' | 'm' | 'l' }>(), { size: 's' })
</script>

<template>
  <span class="tile-back" :class="`tile-back--${size}`" aria-hidden="true">
    <span class="tile-face"></span>
    <span class="tile-edge tile-edge--top"></span>
    <span class="tile-edge tile-edge--bottom"></span>
    <span class="tile-edge tile-edge--left"></span>
    <span class="tile-edge tile-edge--right"></span>
  </span>
</template>

<style scoped>
/* 真正的 3D 牌块：背面 + 四个厚度面，旋转后能看到牌身立体厚度 */
.tile-back {
  position: relative;
  display: inline-block;
  flex: none;
  aspect-ratio: 60 / 84;
  line-height: 0;
  border-radius: 4px;
  transform-style: preserve-3d;
}

.tile-back--xs {
  width: var(--tile-xs, 18px);
  --depth: 5px;
}
.tile-back--s {
  width: var(--tile-s, 26px);
  --depth: 7px;
}
.tile-back--m {
  width: var(--tile-m, 38px);
  --depth: 9px;
}
.tile-back--l {
  width: var(--tile-l, 54px);
  --depth: 11px;
}

.tile-face,
.tile-edge {
  position: absolute;
  border-radius: 3px;
}

.tile-face {
  inset: 0;
  border-radius: 4px;
  background: linear-gradient(155deg, #528f76 0%, #37705a 44%, #265040 100%);
  box-shadow:
    inset 0 1px 0 rgba(255, 255, 255, 0.36),
    inset 0 -1px 0 rgba(0, 0, 0, 0.24);
}

.tile-face::after {
  content: '';
  position: absolute;
  inset: 3px;
  border-radius: 2px;
  border: 1px solid rgba(255, 255, 255, 0.22);
  background:
    radial-gradient(circle at 50% 42%, rgba(255, 255, 255, 0.14) 0 14%, transparent 16%),
    repeating-linear-gradient(45deg, rgba(255, 255, 255, 0.07) 0 2px, transparent 2px 5px);
}

.tile-edge {
  background: #2c5a47;
}

/* 牌身厚度向后延伸（-z），随牌块旋转会自然露出 */
.tile-edge--top {
  left: 1px;
  right: 1px;
  top: 0;
  height: var(--depth, 5px);
  transform-origin: top center;
  transform: rotateX(-90deg);
  background: linear-gradient(180deg, #7ab39a, #5a987e);
}

.tile-edge--bottom {
  left: 1px;
  right: 1px;
  bottom: 0;
  height: var(--depth, 5px);
  transform-origin: bottom center;
  transform: rotateX(90deg);
  background: linear-gradient(0deg, #1b3a2e, #234a3a);
}

.tile-edge--left {
  top: 1px;
  bottom: 1px;
  left: 0;
  width: var(--depth, 5px);
  transform-origin: left center;
  transform: rotateY(90deg);
  background: linear-gradient(270deg, #3d7a63, #2a5645);
}

.tile-edge--right {
  top: 1px;
  bottom: 1px;
  right: 0;
  width: var(--depth, 5px);
  transform-origin: right center;
  transform: rotateY(-90deg);
  background: linear-gradient(90deg, #234a3a, #1b3a2e);
}
</style>
