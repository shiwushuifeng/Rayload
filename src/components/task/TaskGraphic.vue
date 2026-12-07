<script setup lang="ts">
/** @fileoverview Virtual-scrolling sticky Canvas bitfield progress graphic for download pieces. */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppColorTokens } from '@/composables/useColorScheme'
import {
  buildPiecePalette,
  computeGridMetrics,
  createPieceGridController,
  type PieceGridLayout,
} from '@/composables/usePieceGridRenderer'

const props = withDefaults(
  defineProps<{
    bitfield?: string
    active?: boolean
    maxHeight?: number
    atomWidth?: number
    atomHeight?: number
    atomGutter?: number
    atomRadius?: number
  }>(),
  {
    bitfield: '',
    active: false,
    maxHeight: 220,
    atomWidth: 8,
    atomHeight: 8,
    atomGutter: 2,
    atomRadius: 1.5,
  },
)

const { t } = useI18n()
const colorTokens = useAppColorTokens()

const containerRef = ref<HTMLElement>()
const viewportRef = ref<HTMLElement>()
const canvasRef = ref<HTMLCanvasElement>()
const containerWidth = ref(300)

const layout = computed<PieceGridLayout>(() => ({
  atomWidth: props.atomWidth,
  atomHeight: props.atomHeight,
  atomGutter: props.atomGutter,
  atomRadius: props.atomRadius,
}))
const palette = computed(() => buildPiecePalette(colorTokens.value))

const cellCount = ref(0)
const metrics = computed(() => computeGridMetrics(cellCount.value, containerWidth.value, props.maxHeight, layout.value))

const controller = createPieceGridController({
  getCanvas: () => canvasRef.value,
  getScrollTop: () => viewportRef.value?.scrollTop ?? 0,
  getMetrics: () => metrics.value,
  getLayout: () => layout.value,
  getPalette: () => palette.value,
})

// Seed non-reactive Uint8Array before initial mount so Canvas mounts in a single pass.
const initialSync = controller.syncBitfield(props.bitfield, false)
cellCount.value = initialSync.cellCount

let resizeObserver: ResizeObserver | null = null
let boundViewport: HTMLElement | null = null
let unmounted = false

function updateContainerWidth(): boolean {
  const width = containerRef.value?.clientWidth ?? 0
  if (width > 0 && width !== containerWidth.value) {
    containerWidth.value = width
    return true
  }
  return false
}

function onScroll() {
  if (cellCount.value === 0) return
  controller.drawOnce(false)
}

function unbindScrollListener() {
  if (boundViewport) {
    boundViewport.removeEventListener('scroll', onScroll)
    boundViewport = null
  }
}

function bindScrollListener(el: HTMLElement | undefined) {
  if (boundViewport === el) return
  unbindScrollListener()
  if (el) {
    el.addEventListener('scroll', onScroll, { passive: true })
    boundViewport = el
  }
}

async function applyBitfieldUpdate(nextBitfield: string) {
  const result = controller.syncBitfield(nextBitfield, props.active)
  if (result.lengthChanged) {
    cellCount.value = result.cellCount
    if (result.cellCount === 0) {
      controller.stopLoop(false)
      unbindScrollListener()
      return
    }
    await nextTick()
    if (unmounted) return
    bindScrollListener(viewportRef.value)
    updateContainerWidth()
    if (viewportRef.value && viewportRef.value.scrollTop !== 0) {
      viewportRef.value.scrollTop = 0
    }
    if (props.active) {
      if (controller.isRunning()) {
        controller.drawOnce(true)
      } else {
        controller.startLoop()
      }
    } else {
      controller.drawOnce(true)
    }
    return
  }

  if (!props.active && result.changed && cellCount.value > 0) {
    controller.drawOnce(true)
  }
}

function updatePiece(index: number, level: number): boolean {
  const updated = controller.updatePiece(index, level)
  if (updated && !props.active && cellCount.value > 0) {
    controller.drawOnce(true)
  }
  return updated
}

function syncBitfield(bitfield: string) {
  return applyBitfieldUpdate(bitfield)
}

watch(
  viewportRef,
  (el) => {
    if (!unmounted) bindScrollListener(el)
  },
  { flush: 'post' },
)

watch(
  () => props.bitfield,
  (next) => {
    void applyBitfieldUpdate(next)
  },
)

watch(
  () => props.active,
  (active) => {
    if (active && cellCount.value > 0) {
      controller.startLoop()
    } else {
      controller.stopLoop(true)
    }
  },
)

watch(palette, () => {
  if (cellCount.value > 0) {
    controller.markDirty()
    controller.drawOnce(true)
  }
})

watch(
  () => [props.atomWidth, props.atomHeight, props.atomGutter, props.atomRadius, props.maxHeight],
  async () => {
    if (cellCount.value === 0) return
    await nextTick()
    if (!unmounted) {
      controller.markDirty()
      controller.drawOnce(true)
    }
  },
)

onMounted(() => {
  updateContainerWidth()
  bindScrollListener(viewportRef.value)
  if (containerRef.value && typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(() => {
      if (updateContainerWidth() && cellCount.value > 0) {
        controller.markDirty()
        controller.drawOnce(true)
      }
    })
    resizeObserver.observe(containerRef.value)
  }
  if (cellCount.value > 0) {
    if (props.active) {
      controller.startLoop()
    } else {
      controller.drawOnce(true)
    }
  }
})

onBeforeUnmount(() => {
  unmounted = true
  unbindScrollListener()
  resizeObserver?.disconnect()
  resizeObserver = null
  controller.dispose()
})

defineExpose({
  updatePiece,
  syncBitfield,
})
</script>

<template>
  <div ref="containerRef" class="task-graphic-container">
    <div
      v-if="cellCount > 0"
      ref="viewportRef"
      class="task-graphic-viewport"
      :style="{ height: `${metrics.viewportHeight}px` }"
    >
      <div class="task-graphic-spacer" :style="{ height: `${metrics.totalContentHeight}px` }">
        <canvas ref="canvasRef" class="task-graphic-canvas" />
      </div>
    </div>
    <div v-else class="no-bitfield">{{ t('task.piece-map-empty') }}</div>
  </div>
</template>

<style scoped>
.task-graphic-container {
  width: 100%;
  max-width: 100%;
  min-width: 0;
  padding: 4px 0;
}
.task-graphic-viewport {
  position: relative;
  width: 100%;
  max-width: 100%;
  min-width: 0;
  overflow-y: auto;
  overflow-x: hidden;
  overscroll-behavior: contain;
  -webkit-overflow-scrolling: touch;
}
.task-graphic-spacer {
  position: relative;
  width: 100%;
}
.task-graphic-canvas {
  position: sticky;
  top: 0;
  left: 0;
  display: block;
  max-width: 100%;
}
.no-bitfield {
  color: var(--m3-on-surface-variant);
  font-size: var(--font-size-xs);
  padding: 8px 0;
}
</style>
