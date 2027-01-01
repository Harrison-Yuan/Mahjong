<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { PlayStateView } from '../../api'
import { MahjongTableScene } from '../../three/tableScene'

const props = defineProps<{
  state: PlayStateView
  selectedTile: number | null
  clickableTiles: number[]
  recommendedTiles: number[]
  coachEnabled: boolean
  loading: boolean
}>()

const emit = defineEmits<{
  (e: 'pick', index: number): void
  (e: 'deselect'): void
  (e: 'fallback'): void
  (e: 'zoom', value: number): void
}>()

const host = ref<HTMLDivElement | null>(null)
let scene: MahjongTableScene | null = null
let contextLost = false

function highlightState() {
  return {
    selectedTile: props.selectedTile,
    clickableTiles: props.clickableTiles,
    recommendedTiles: props.recommendedTiles,
    coachEnabled: props.coachEnabled,
    loading: props.loading,
  }
}

onMounted(() => {
  if (!host.value) return
  try {
    scene = new MahjongTableScene(
      host.value,
      (index) => {
        if (!props.loading) emit('pick', index)
      },
      () => {
        if (!props.loading) emit('deselect')
      },
    )
    scene.onZoomChange = (z) => emit('zoom', z)
    scene.updateState(props.state)
    scene.setHighlights(highlightState())
    scene.onContextLost = () => {
      if (contextLost) return
      contextLost = true
      emit('fallback')
    }
  } catch {
    emit('fallback')
  }
})

/** 交回给牌桌上的“复位”标签调用 */
function resetZoom() {
  scene?.setZoom(1)
}

defineExpose({ resetZoom })

watch(
  () => props.state,
  (s) => {
    if (!scene) return
    scene.updateState(s)
    scene.setHighlights(highlightState())
  },
)

watch(
  [
    () => props.selectedTile,
    () => props.clickableTiles,
    () => props.recommendedTiles,
    () => props.coachEnabled,
    () => props.loading,
  ],
  () => scene?.setHighlights(highlightState()),
)

onBeforeUnmount(() => {
  scene?.dispose()
  scene = null
})
</script>

<template>
  <div ref="host" class="table3d-host" aria-hidden="true"></div>
</template>

<style scoped>
.table3d-host {
  position: absolute;
  inset: 0;
  overflow: hidden;
  touch-action: manipulation;
}

.table3d-host :deep(canvas) {
  display: block;
  width: 100%;
  height: 100%;
}
</style>
