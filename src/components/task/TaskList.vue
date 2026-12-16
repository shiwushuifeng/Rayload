<script setup lang="ts">
/** @fileoverview Scrollable task list container with SortableJS drag ordering and Vue list transitions. */
import { ref, computed, watch, nextTick, onMounted, onBeforeUnmount } from 'vue'
import type Sortable from 'sortablejs'
import { useTaskStore } from '@/stores/task'
import { usePreferenceStore } from '@/stores/preference'
import { useReducedMotion } from '@/composables/useReducedMotion'
import { usePlatform } from '@/composables/usePlatform'
import { logger } from '@shared/logger'
import { TASK_STATUS } from '@shared/constants'
import TaskItem from './TaskItem.vue'
import TaskCompactItem from './TaskCompactItem.vue'
import TaskSwipeRow from './TaskSwipeRow.vue'
import type { ComponentPublicInstance } from 'vue'
import type { SortableEvent, SortableOptions } from 'sortablejs'
import type { Aria2Task } from '@shared/types'

const emit = defineEmits<{
  pause: [task: Aria2Task]
  resume: [task: Aria2Task]
  retry: [task: Aria2Task]
  redownload: [task: Aria2Task]
  'finish-sharing': [task: Aria2Task]
  'finish-media': [task: Aria2Task]
  delete: [task: Aria2Task]
  'delete-record': [task: Aria2Task]
  'copy-link': [task: Aria2Task]
  'show-info': [task: Aria2Task]
  folder: [task: Aria2Task]
  checksum: [task: Aria2Task]
  'open-file': [task: Aria2Task]
  'install-apk': [task: Aria2Task]
  'preview-media': [task: Aria2Task]
  'share-file': [task: Aria2Task]
  'select-files': [task: Aria2Task]
  'send-to-local': [task: Aria2Task]
  'remote-details': [task: Aria2Task]
  'remote-checksum': [task: Aria2Task]
  'stop-seeding': [task: Aria2Task]
}>()

const props = withDefaults(defineProps<{ remoteTasks?: Aria2Task[] }>(), { remoteTasks: () => [] })
const taskStore = useTaskStore()
const preferenceStore = usePreferenceStore()
const reduceMotion = useReducedMotion()
const { isAndroid } = usePlatform()

type ListRefTarget = HTMLElement | ComponentPublicInstance | null

const dragOrder = ref<string[] | null>(null)
const taskList = computed(() => {
  if (!dragOrder.value) return taskStore.taskList
  const tasks = new Map(taskStore.taskList.map((task) => [task.gid, task]))
  const ordered: Aria2Task[] = []
  for (const gid of dragOrder.value) {
    const task = tasks.get(gid)
    if (task) ordered.push(task)
    tasks.delete(gid)
  }
  return [...ordered, ...tasks.values()]
})
const listRef = ref<ListRefTarget>(null)
const sorting = ref(false)
const frozenRange = ref<{ start: number; end: number; topPadding: number; bottomPadding: number } | null>(null)
let draggedIds: string[] = []
const containerTransitioning = ref(false)
let lastFloatingRect: DOMRect | null = null
let floatingRectFrame = 0
let sortable: Sortable | null = null
let sortableLoader: Promise<typeof Sortable> | null = null
let sortableMountToken = 0
let isUnmounted = false
const taskCardComponent = computed(() =>
  preferenceStore.config.taskCardMode === 'compact' ? TaskCompactItem : TaskItem,
)
const isCompactCard = computed(() => preferenceStore.config.taskCardMode === 'compact')
const pageTransitionKey = computed(() => taskStore.currentList)
const currentSortField = computed(() => preferenceStore.config.taskSort?.[taskStore.currentList]?.field ?? 'added-at')
const pageSize = computed(() => taskStore.taskPagination.pageSize)
/** How many cards are mounted; grows as the sentinel scrolls into view. */
const renderLimit = ref(pageSize.value)

const VIRTUAL_THRESHOLD = 80
const VIRTUAL_OVERSCAN = 8
const scrollTop = ref(0)
const viewportHeight = ref(800)
const estimatedRowHeight = computed(() => (isCompactCard.value ? 76 : 132))
const isVirtualized = computed(() =>
  sorting.value
    ? frozenRange.value !== null
    : currentSortField.value !== 'manual' && taskList.value.length > VIRTUAL_THRESHOLD,
)
const virtualRange = computed(() => {
  if (sorting.value && frozenRange.value) return frozenRange.value
  const total = taskList.value.length
  if (!isVirtualized.value || total === 0) {
    return { start: 0, end: Math.min(total, renderLimit.value), topPadding: 0, bottomPadding: 0 }
  }
  const rowHeight = estimatedRowHeight.value
  const visibleCount = Math.max(1, Math.ceil((viewportHeight.value || 800) / rowHeight))
  const start = Math.max(0, Math.floor(scrollTop.value / rowHeight) - VIRTUAL_OVERSCAN)
  const end = Math.min(total, start + visibleCount + VIRTUAL_OVERSCAN * 2)
  return {
    start,
    end,
    topPadding: start * rowHeight,
    bottomPadding: Math.max(0, (total - end) * rowHeight),
  }
})
const virtualListStyle = computed(() =>
  isVirtualized.value
    ? {
        paddingTop: `${virtualRange.value.topPadding}px`,
        paddingBottom: `${virtualRange.value.bottomPadding}px`,
      }
    : undefined,
)

/**
 * Remote cards are never paginated: local list changes must not push them out
 * of the rendered window or make them reappear after a deletion.
 */
const localTaskList = computed(() => {
  if (isVirtualized.value) {
    return taskList.value.slice(virtualRange.value.start, virtualRange.value.end)
  }
  return taskList.value.slice(0, renderLimit.value)
})
const visibleTaskList = computed(() => {
  const showRemote = !isVirtualized.value || virtualRange.value.end >= taskList.value.length
  return showRemote ? [...localTaskList.value, ...props.remoteTasks] : localTaskList.value
})
const hasMoreTasks = computed(() => !isVirtualized.value && renderLimit.value < taskList.value.length)
const sentinelRef = ref<HTMLElement | null>(null)
let loadObserver: IntersectionObserver | null = null
let scrollContainer: HTMLElement | null = null
let scrollResizeObserver: ResizeObserver | null = null
let scrollFrame = 0

function resolveScrollContainer(): HTMLElement | null {
  const listEl = resolveListElement()
  if (!listEl) return null
  let current = listEl.parentElement
  while (current && current !== document.body) {
    const overflowY = window.getComputedStyle(current).overflowY
    if (overflowY === 'auto' || overflowY === 'scroll' || current.classList.contains('content')) {
      return current
    }
    current = current.parentElement
  }
  return listEl.parentElement
}

function syncScrollMetrics() {
  scrollFrame = 0
  if (!scrollContainer) return
  const containerRect = scrollContainer.getBoundingClientRect()
  const listEl = resolveListElement()
  const listRect = listEl?.getBoundingClientRect()
  const listOffsetTop = listRect ? listRect.top - containerRect.top + scrollContainer.scrollTop : 0
  const nextTop = Math.max(0, scrollContainer.scrollTop - listOffsetTop)
  if (Math.abs(nextTop - scrollTop.value) >= 8 || nextTop === 0) {
    scrollTop.value = nextTop
  }
  const nextHeight = scrollContainer.clientHeight
  if (nextHeight > 0 && nextHeight !== viewportHeight.value) {
    viewportHeight.value = nextHeight
  }
}

function onContainerScroll() {
  if (scrollFrame !== 0) return
  scrollFrame = requestAnimationFrame(syncScrollMetrics)
}

function detachScrollTracking() {
  scrollContainer?.removeEventListener('scroll', onContainerScroll)
  scrollResizeObserver?.disconnect()
  scrollResizeObserver = null
  scrollContainer = null
  if (scrollFrame !== 0) {
    cancelAnimationFrame(scrollFrame)
    scrollFrame = 0
  }
}

function attachScrollTracking() {
  detachScrollTracking()
  const container = resolveScrollContainer()
  if (!container) return
  scrollContainer = container
  container.addEventListener('scroll', onContainerScroll, { passive: true })
  if (typeof ResizeObserver !== 'undefined') {
    scrollResizeObserver = new ResizeObserver(syncScrollMetrics)
    scrollResizeObserver.observe(container)
  }
  syncScrollMetrics()
}

function loadMoreTasks() {
  if (!hasMoreTasks.value) return
  renderLimit.value = Math.min(taskList.value.length, renderLimit.value + pageSize.value)
}

function disconnectLoadObserver() {
  loadObserver?.disconnect()
  loadObserver = null
}

function observeSentinel() {
  disconnectLoadObserver()
  if (!hasMoreTasks.value || typeof IntersectionObserver === 'undefined') return
  const element = sentinelRef.value
  if (!element) return
  loadObserver = new IntersectionObserver(
    (entries) => {
      if (entries.some((entry) => entry.isIntersecting)) loadMoreTasks()
    },
    { rootMargin: '320px 0px' },
  )
  loadObserver.observe(element)
}

onBeforeUnmount(() => {
  isUnmounted = true
  detachScrollTracking()
  disconnectLoadObserver()
  stopFloatingRectTracking()
  destroySortable()
  lastFloatingRect = null
})

onMounted(() => {
  void nextTick(() => {
    void mountSortable()
    observeSentinel()
    attachScrollTracking()
  })
})

watch([hasMoreTasks, sentinelRef], () => {
  void nextTick(observeSentinel)
})

function trackFloatingRect() {
  const floating = document.querySelector<HTMLElement>('.task-list-item--floating')
  if (floating?.isConnected) {
    lastFloatingRect = floating.getBoundingClientRect()
  }

  if (sorting.value) {
    floatingRectFrame = requestAnimationFrame(trackFloatingRect)
  }
}

function startFloatingRectTracking() {
  stopFloatingRectTracking()
  lastFloatingRect = null
  floatingRectFrame = requestAnimationFrame(trackFloatingRect)
}

function stopFloatingRectTracking() {
  if (!floatingRectFrame) return
  cancelAnimationFrame(floatingRectFrame)
  floatingRectFrame = 0
}

function animateDropSettle(event: SortableEvent | undefined): Promise<void> {
  const item = event?.item
  if (!lastFloatingRect || !item?.isConnected) return Promise.resolve()

  if (reduceMotion.value) {
    lastFloatingRect = null
    return Promise.resolve()
  }

  const targetRect = item.getBoundingClientRect()
  const deltaX = lastFloatingRect.left - targetRect.left
  const deltaY = lastFloatingRect.top - targetRect.top
  lastFloatingRect = null

  if (Math.abs(deltaX) < 1 && Math.abs(deltaY) < 1) return Promise.resolve()

  item.classList.add('task-list-item--settling')
  item.style.setProperty('--task-drop-x', `${deltaX}px`)
  item.style.setProperty('--task-drop-y', `${deltaY}px`)

  return new Promise((resolve) => {
    requestAnimationFrame(() => {
      item.classList.add('task-list-item--settled')
    })

    window.setTimeout(() => {
      item.classList.remove('task-list-item--settling', 'task-list-item--settled')
      item.style.removeProperty('--task-drop-x')
      item.style.removeProperty('--task-drop-y')
      resolve()
    }, 320)
  })
}

watch(pageTransitionKey, () => {
  dragOrder.value = null
  sorting.value = false
  scrollTop.value = 0
  stopFloatingRectTracking()
  renderLimit.value = pageSize.value
  void nextTick(() => {
    observeSentinel()
    attachScrollTracking()
  })
})

watch(pageSize, (size, previous) => {
  renderLimit.value = renderLimit.value === previous ? size : Math.max(renderLimit.value, size)
  void nextTick(observeSentinel)
})

watch(
  () => taskList.value.length,
  (length, previous) => {
    // A poll can briefly publish an empty local snapshot. Never keep the
    // window collapsed when local tasks return, or only remote cards show.
    if (length === 0) return
    if (renderLimit.value < pageSize.value && (previous === 0 || length > previous)) {
      renderLimit.value = Math.min(length, pageSize.value)
    } else if (renderLimit.value > length) {
      renderLimit.value = length
    }
    void nextTick(observeSentinel)
  },
)

watch(
  pageTransitionKey,
  () => {
    if (sorting.value) return
    containerTransitioning.value = true
  },
  { flush: 'sync' },
)

const sortableOptions: SortableOptions = {
  animation: reduceMotion.value ? 0 : 240,
  draggable: '.task-list-item',
  filter: '.task-item-actions, button, a, input, textarea, select, [data-no-drag], .task-list-item--remote',
  handle: isAndroid.value ? '[data-task-drag-handle]' : undefined,
  delay: isAndroid.value ? 260 : 450,
  delayOnTouchOnly: true,
  touchStartThreshold: 4,
  ghostClass: 'task-list-item--ghost',
  chosenClass: 'task-list-item--chosen',
  fallbackClass: 'task-list-item--floating',
  dragClass: 'task-list-item--dragging',
  direction: 'vertical',
  swapThreshold: 0.72,
  invertedSwapThreshold: 0.28,
  invertSwap: false,
  forceFallback: true,
  fallbackOnBody: true,
  fallbackTolerance: 3,
  preventOnFilter: false,
  onStart: () => {
    frozenRange.value = isVirtualized.value ? virtualRange.value : null
    draggedIds = visibleTaskList.value.map((task) => task.gid)
    dragOrder.value = taskStore.taskList.map((task) => task.gid)
    sorting.value = true
    if (!reduceMotion.value) startFloatingRectTracking()
  },
  onUpdate: (event) => {
    if (event.oldIndex === undefined || event.newIndex === undefined || event.oldIndex === event.newIndex) return
    const order = dragOrder.value
    if (!order) return
    const from = order.indexOf(draggedIds[event.oldIndex])
    const to = order.indexOf(draggedIds[event.newIndex])
    if (from < 0 || to < 0) return
    const [moved] = order.splice(from, 1)
    order.splice(to, 0, moved)
  },
  onEnd: async (event) => {
    if (!sorting.value) return
    const gids = (frozenRange.value ? taskList.value : localTaskList.value).map((task) => task.gid)
    frozenRange.value = null
    draggedIds = []
    sorting.value = false
    dragOrder.value = null
    stopFloatingRectTracking()
    try {
      const saved = taskStore.saveVisibleTaskOrder(gids)
      await nextTick()
      await Promise.all([animateDropSettle(event), saved])
    } catch (error) {
      logger.warn('TaskList.saveOrder', error)
    }
  },
}

watch(reduceMotion, (enabled) => {
  const duration = enabled ? 0 : 240
  sortableOptions.animation = duration
  sortable?.option('animation', duration)
})

watch(
  () => taskStore.selectionMode,
  (selecting) => {
    sortable?.option('disabled', selecting)
  },
)

function destroySortable() {
  sortableMountToken++
  sortable?.destroy()
  sortable = null
}

function resolveListElement() {
  const target = listRef.value
  if (target instanceof HTMLElement) return target
  const element = target?.$el
  return element instanceof HTMLElement ? element : null
}

async function loadSortable(): Promise<typeof Sortable> {
  if (!sortableLoader) {
    sortableLoader = import('sortablejs').then((mod) => mod.default)
  }
  return sortableLoader
}

async function mountSortable() {
  destroySortable()
  const token = ++sortableMountToken
  const element = resolveListElement()
  if (!element) return
  try {
    const SortableCtor = await loadSortable()
    if (isUnmounted || token !== sortableMountToken || resolveListElement() !== element) return
    sortable = SortableCtor.create(element, { ...sortableOptions, disabled: taskStore.selectionMode })
  } catch (error) {
    logger.warn('TaskList.loadSortable', error)
  }
}

function handlePageSwapBeforeLeave() {
  containerTransitioning.value = true
  destroySortable()
}

function handlePageSwapAfterEnter() {
  containerTransitioning.value = false
  void nextTick(() => {
    void mountSortable()
    attachScrollTracking()
  })
}

// Long press starts selection. While selecting, a tap toggles the card.
// Ctrl/Cmd-click picks one task and Shift-click a range on desktop.
function handleLongPress(task: Aria2Task) {
  if (task.remote) return
  if (!taskStore.checkedGidSet.has(task.gid)) taskStore.setChecked(task.gid, true)
}

function handleSwipePrimary(task: Aria2Task) {
  if (task.remote) emit('send-to-local', task)
  else if (task.status === TASK_STATUS.PAUSED) emit('resume', task)
  else emit('pause', task)
}

function handleItemClick(event: MouseEvent, task: Aria2Task) {
  if (task.remote) return
  if (taskStore.selectionMode) {
    event.preventDefault()
    event.stopPropagation()
    taskStore.toggleChecked(task.gid)
    return
  }
  const picking = event.ctrlKey || event.metaKey || event.shiftKey
  if (!picking) {
    taskStore.clearChecked()
    return
  }
  event.preventDefault()
  event.stopPropagation()
  if (event.shiftKey) {
    taskStore.checkRange(
      task.gid,
      taskList.value.map((item) => item.gid),
    )
  } else taskStore.toggleChecked(task.gid)
}

function handleKeydown(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null
  if (target?.closest('input, textarea, [contenteditable="true"], .n-modal, .n-drawer')) return
  if (event.key === 'Escape' && taskStore.checkedGids.length) {
    taskStore.clearChecked()
  } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'a') {
    event.preventDefault()
    taskStore.checkAll(taskList.value.map((task) => task.gid))
  }
}

onMounted(() => window.addEventListener('keydown', handleKeydown))
onBeforeUnmount(() => window.removeEventListener('keydown', handleKeydown))

function handleCardBeforeLeave(element: Element) {
  if (containerTransitioning.value) return
  if (!(element instanceof HTMLElement)) return
  const height = Math.ceil(element.getBoundingClientRect().height || element.offsetHeight)
  element.classList.add('task-list-item--collapsing')
  element.style.setProperty('--task-list-card-leave-height', `${height}px`)
}
</script>

<template>
  <div class="task-list" :class="{ 'task-list--compact': isCompactCard }">
    <Transition
      name="task-page-swap"
      mode="out-in"
      appear
      @before-leave="handlePageSwapBeforeLeave"
      @after-enter="handlePageSwapAfterEnter"
      @enter-cancelled="handlePageSwapAfterEnter"
      @leave-cancelled="handlePageSwapAfterEnter"
    >
      <TransitionGroup
        :key="pageTransitionKey"
        ref="listRef"
        tag="div"
        :css="!sorting && !containerTransitioning && !isVirtualized"
        name="task-list-card"
        class="task-list-inner"
        :style="virtualListStyle"
        @before-leave="handleCardBeforeLeave"
      >
        <div
          v-for="item in visibleTaskList"
          :key="item.gid"
          class="task-list-item"
          :class="{
            'task-list-item--checked': taskStore.checkedGidSet.has(item.gid),
            'task-list-item--remote': item.remote,
          }"
        >
          <TaskSwipeRow
            :task="item"
            :selection-mode="taskStore.selectionMode"
            :disabled="taskStore.resubmittingGidSet.has(item.gid)"
            @activate="handleItemClick($event, item)"
            @long-press="handleLongPress"
            @swipe-primary="handleSwipePrimary(item)"
            @swipe-delete="emit('delete', item)"
            @swipe-share="emit('share-file', item)"
          >
            <component
              :is="taskCardComponent"
              :task="item"
              :action-pending="taskStore.resubmittingGidSet.has(item.gid)"
              @pause="emit('pause', item)"
              @resume="emit('resume', item)"
              @retry="emit('retry', item)"
              @redownload="emit('redownload', item)"
              @finish-sharing="emit('finish-sharing', item)"
              @finish-media="emit('finish-media', item)"
              @delete="emit('delete', item)"
              @delete-record="emit('delete-record', item)"
              @copy-link="emit('copy-link', item)"
              @show-info="emit('show-info', item)"
              @folder="emit('folder', item)"
              @checksum="emit('checksum', item)"
              @open-file="emit('open-file', item)"
              @install-apk="emit('install-apk', item)"
              @preview-media="emit('preview-media', item)"
              @share-file="emit('share-file', item)"
              @select-files="emit('select-files', item)"
              @send-to-local="emit('send-to-local', item)"
              @remote-details="emit('remote-details', item)"
              @remote-checksum="emit('remote-checksum', item)"
              @stop-seeding="emit('stop-seeding', item)"
            />
          </TaskSwipeRow>
        </div>
      </TransitionGroup>
    </Transition>
    <div v-if="hasMoreTasks" ref="sentinelRef" class="task-list-sentinel" aria-hidden="true" />
  </div>
</template>

<style scoped>
.task-list {
  --task-list-bottom-safety: 96px;
  width: 100%;
  max-width: 1120px;
  margin-inline: auto;
  padding: 16px var(--content-gutter);
  min-height: 100%;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
}
/*
 * Floating speed-ball safety area — only when cards are present.
 * A ::after pseudo-element participates in flex layout, reliably
 * letting the final card scroll above the floating widgets without
 * forcing short lists to show a scrollbar.
 */
.task-list-inner:not(:empty)::after {
  content: '';
  display: block;
  height: var(--task-list-bottom-safety);
}

/* ── Task card layer ─────────────────────────────────────────────────── */
.task-list-inner {
  flex: 1;
  position: relative;
  z-index: 1;
}
.task-list-sentinel {
  width: 100%;
  height: 1px;
  flex: 0 0 1px;
}
.task-page-swap-enter-active {
  transition:
    opacity 0.2s cubic-bezier(0.2, 0, 0, 1),
    transform 0.2s cubic-bezier(0.2, 0, 0, 1);
}
.task-page-swap-leave-active {
  pointer-events: none;
  transition:
    opacity 0.15s cubic-bezier(0.3, 0, 0.8, 0.15),
    transform 0.15s cubic-bezier(0.3, 0, 0.8, 0.15);
}
.task-page-swap-enter-from,
.task-page-swap-leave-to {
  opacity: 0;
  transform: scale(0.98);
}
.task-list-item {
  position: relative;
  margin-bottom: 16px;
  content-visibility: auto;
  contain-intrinsic-size: auto 116px;
}
.task-list--compact .task-list-item {
  contain-intrinsic-size: auto 64px;
}
.task-list-card-enter-active,
.task-list-card-leave-active,
.task-list-item--dragging,
.task-list-item--floating,
.task-list-item--settling,
.task-list-item--collapsing {
  content-visibility: visible;
}
.task-list-card-move,
.task-list-card-enter-active {
  transition:
    transform 260ms ease,
    opacity 180ms ease;
}
.task-list-card-enter-from {
  opacity: 0;
  transform: scale(0.98);
}
.task-list-card-leave-to {
  opacity: 0;
  transform: translate3d(-26px, 0, 0) scale(0.985);
}
.task-list-card-leave-active {
  transition:
    transform 320ms cubic-bezier(0.34, 1.18, 0.64, 1),
    opacity 220ms ease;
  pointer-events: none;
}
.task-list-card-leave-active.task-list-item--collapsing {
  height: var(--task-list-card-leave-height);
  overflow: hidden;
  transition:
    height 300ms cubic-bezier(0.2, 0, 0, 1),
    margin-bottom 300ms cubic-bezier(0.2, 0, 0, 1),
    opacity 220ms ease,
    transform 320ms cubic-bezier(0.34, 1.18, 0.64, 1);
}
.task-list-card-leave-to.task-list-item--collapsing {
  height: 0;
  margin-bottom: 0;
  opacity: 0;
  transform: translate3d(-26px, 0, 0) scale(0.985);
}
.task-list-item--checked {
  border-radius: var(--radius-sm);
  outline: 2px solid var(--m3-primary);
  outline-offset: 2px;
}
.task-list-item--ghost {
  overflow: hidden;
  opacity: 0;
}
.task-list-item--floating {
  opacity: 1 !important;
  filter: none !important;
  pointer-events: none;
  transition: none !important;
}
.task-list-item--dragging {
  opacity: 1 !important;
}
.task-list-item--settling {
  z-index: 3;
  transform: translate3d(var(--task-drop-x), var(--task-drop-y), 0);
  will-change: transform;
}
.task-list-item--settling.task-list-item--settled {
  transform: translate3d(0, 0, 0);
  transition: transform 300ms ease;
}
</style>
