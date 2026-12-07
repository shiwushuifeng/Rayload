<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { NIcon } from 'naive-ui'
import { ChevronDownOutline } from '@vicons/ionicons5'
import LinearProgress from '@/components/common/LinearProgress.vue'
import AnimatedNumber from '@/components/common/AnimatedNumber.vue'
import { TASK_STATUS } from '@shared/constants'
import {
  bytesToSize,
  calcProgress,
  checkTaskIsSharing,
  getTaskCompletedLength,
  timeFormat,
  timeRemaining,
} from '@shared/utils'
import type { Aria2Task } from '@shared/types'
import type { TaskTransferSummary } from '@/composables/useTaskDetailSummary'
import TaskGraphic from '../TaskGraphic.vue'

const props = defineProps<{
  task: Aria2Task | null
  transferSummary: TaskTransferSummary
}>()

const { t } = useI18n()
const isPieceMapExpanded = ref(false)

watch(
  () => props.task?.gid,
  () => {
    isPieceMapExpanded.value = false
  },
)

const formatSpeed = (value: number) => bytesToSize(Math.max(0, Math.round(value)))
const formatPercent = (value: number) => `${Math.round(value)}%`
const isPieceTransferring = computed(() => {
  const task = props.task
  if (!task) return false
  if (task.remote && !task.remote.online) return false
  if (checkTaskIsSharing(task) || Boolean(task.remote?.seeder)) return false
  return task.status === TASK_STATUS.ACTIVE
})
const pieceCount = computed(() => {
  const count = Number(props.task?.numPieces)
  return Number.isFinite(count) && count > 0 ? Math.floor(count) : (props.task?.bitfield?.length ?? 0) * 4
})
const completedLengthValue = computed(() => (props.task ? getTaskCompletedLength(props.task) : 0))
const percent = computed(() => (props.task ? calcProgress(props.task.totalLength, completedLengthValue.value) : 0))
const remaining = computed(() => {
  if (!isPieceTransferring.value || !props.task) return 0
  return timeRemaining(Number(props.task.totalLength), completedLengthValue.value, Number(props.task.downloadSpeed))
})
const remainingText = computed(() => {
  if (remaining.value <= 0) return ''
  return timeFormat(remaining.value, {
    prefix: t('task.remaining-prefix') || '',
    i18n: {
      gt1d: t('app.gt1d') || '>1d',
      hour: t('app.hour') || 'h',
      minute: t('app.minute') || 'm',
      second: t('app.second') || 's',
    },
  })
})

function onBeforeEnter(el: Element) {
  if (!(el instanceof HTMLElement)) return
  el.style.height = '0px'
  el.style.opacity = '0'
  el.style.transform = 'translateY(-4px)'
}

function onEnter(el: Element) {
  if (!(el instanceof HTMLElement)) return
  // Force reflow so height/opacity transition smoothly from 0 to scrollHeight.
  void el.offsetHeight
  el.style.height = `${el.scrollHeight}px`
  el.style.opacity = '1'
  el.style.transform = 'translateY(0)'
}

function onAfterEnter(el: Element) {
  if (!(el instanceof HTMLElement)) return
  el.style.height = ''
  el.style.opacity = ''
  el.style.transform = ''
}

function onBeforeLeave(el: Element) {
  if (!(el instanceof HTMLElement)) return
  el.style.height = `${el.scrollHeight}px`
  el.style.opacity = '1'
  el.style.transform = 'translateY(0)'
}

function onLeave(el: Element) {
  if (!(el instanceof HTMLElement)) return
  void el.offsetHeight
  el.style.height = '0px'
  el.style.opacity = '0'
  el.style.transform = 'translateY(-4px)'
}

function onAfterLeave(el: Element) {
  if (!(el instanceof HTMLElement)) return
  el.style.height = ''
  el.style.opacity = ''
  el.style.transform = ''
}
</script>

<template>
  <div v-if="task" class="activity-cards">
    <div class="activity-card">
      <span>{{ t('task.task-progress-info') || 'Progress' }}</span>
      <div class="progress-row">
        <LinearProgress :percentage="percent" :height="10" :active="isPieceTransferring" />
        <span class="progress-pct"><AnimatedNumber :value="percent" :formatter="formatPercent" /></span>
      </div>
    </div>
    <div class="activity-card">
      <span>{{ t('task.task-file-size') || 'Size' }}</span>
      <strong>
        {{ bytesToSize(completedLengthValue, 2) }}
        <span v-if="Number(task.totalLength) > 0"> / {{ bytesToSize(task.totalLength, 2) }}</span>
        <span v-if="remainingText" class="remaining-text">{{ remainingText }}</span>
      </strong>
    </div>
    <div class="activity-card">
      <span>{{ t('task.task-download-speed') || 'DL Speed' }}</span>
      <strong><AnimatedNumber :value="Number(task.downloadSpeed) || 0" :formatter="formatSpeed" />/s</strong>
    </div>
    <div v-if="transferSummary.showUploadMetrics" class="activity-card">
      <span>{{ t('task.task-upload-speed') || 'UL Speed' }}</span>
      <strong><AnimatedNumber :value="Number(task.uploadSpeed) || 0" :formatter="formatSpeed" />/s</strong>
    </div>
    <div v-if="transferSummary.showUploadMetrics" class="activity-card">
      <span>{{ t('task.task-upload-length') || 'Uploaded' }}</span>
      <strong>{{ bytesToSize(task.uploadLength) }}</strong>
    </div>
    <div v-if="transferSummary.showUploadMetrics" class="activity-card">
      <span>{{ t('task.task-ratio') || 'Ratio' }}</span>
      <strong>{{ transferSummary.ratio }}</strong>
    </div>
    <div v-if="transferSummary.showSeeders" class="activity-card">
      <span>{{ t('task.task-num-seeders') || 'Seeders' }}</span>
      <strong>{{ task.numSeeders }}</strong>
    </div>
    <div class="activity-card">
      <span>{{ t('task.task-connections') || 'Connections' }}</span>
      <strong>{{ task.connections }}</strong>
    </div>
    <div v-if="task.bitfield" class="activity-card activity-card--graphic">
      <button
        type="button"
        class="piece-map-toggle"
        :aria-expanded="isPieceMapExpanded"
        @click="isPieceMapExpanded = !isPieceMapExpanded"
      >
        <span class="piece-map-heading">
          <span class="piece-map-title">{{ t('task.piece-map') }}</span>
          <span class="piece-map-count">{{ t('task.piece-map-count', { count: pieceCount.toLocaleString() }) }}</span>
        </span>
        <span class="piece-map-action">
          <span>{{ isPieceMapExpanded ? t('task.piece-map-hide') : t('task.piece-map-show') }}</span>
          <NIcon :size="16" class="piece-map-chevron" :class="{ 'is-expanded': isPieceMapExpanded }">
            <ChevronDownOutline />
          </NIcon>
        </span>
      </button>
      <Transition
        name="piece-map-collapse"
        @before-enter="onBeforeEnter"
        @enter="onEnter"
        @after-enter="onAfterEnter"
        @before-leave="onBeforeLeave"
        @leave="onLeave"
        @after-leave="onAfterLeave"
      >
        <div v-if="isPieceMapExpanded" class="piece-map-body">
          <TaskGraphic :bitfield="task.bitfield" :active="isPieceTransferring && isPieceMapExpanded" />
        </div>
      </Transition>
    </div>
  </div>
</template>

<style scoped>
.activity-cards {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 8px;
  min-width: 0;
}
.activity-card {
  display: grid;
  grid-template-columns: minmax(72px, 0.36fr) minmax(0, 1fr);
  gap: 10px;
  align-items: center;
  min-width: 0;
  padding: 10px 12px;
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--radius-md);
}
.activity-card > span {
  min-width: 0;
  overflow-wrap: anywhere;
  color: var(--m3-on-surface-variant);
  font-size: var(--font-size-xs);
}
.activity-card strong {
  min-width: 0;
  overflow-wrap: anywhere;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}
.activity-card--graphic {
  display: block;
  padding: 0;
  overflow: hidden;
}
.piece-map-toggle {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  width: 100%;
  min-height: 44px;
  padding: 10px 12px;
  border: 0;
  background: transparent;
  color: var(--m3-on-surface);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: background-color 0.18s cubic-bezier(0.2, 0, 0, 1);
}
.piece-map-toggle:hover {
  background: var(--m3-surface-container);
}
.piece-map-toggle:focus-visible {
  outline: 2px solid var(--m3-primary);
  outline-offset: -2px;
}
.piece-map-heading {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 4px 8px;
  min-width: 0;
}
.piece-map-title {
  color: var(--m3-on-surface);
  font-size: var(--font-size-xs);
  font-weight: 600;
}
.piece-map-count {
  color: var(--m3-on-surface-variant);
  font-size: var(--font-size-xs);
  font-variant-numeric: tabular-nums;
}
.piece-map-action {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex: 0 0 auto;
  color: var(--m3-primary);
  font-size: var(--font-size-xs);
  font-weight: 500;
}
.piece-map-chevron {
  transition: transform 0.22s cubic-bezier(0.2, 0, 0, 1);
}
.piece-map-chevron.is-expanded {
  transform: rotate(180deg);
}
.piece-map-body {
  overflow: hidden;
  padding: 0 12px 10px;
}
.piece-map-collapse-enter-active {
  transition:
    height 240ms cubic-bezier(0.2, 0, 0, 1),
    opacity 200ms cubic-bezier(0.2, 0, 0, 1),
    transform 240ms cubic-bezier(0.2, 0, 0, 1);
}
.piece-map-collapse-leave-active {
  transition:
    height 180ms cubic-bezier(0.2, 0, 0, 1),
    opacity 150ms cubic-bezier(0.2, 0, 0, 1),
    transform 180ms cubic-bezier(0.2, 0, 0, 1);
}
.progress-row {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}
.progress-row :deep(.linear-progress) {
  flex: 1 1 auto;
  min-width: 0;
}
.progress-pct {
  white-space: nowrap;
  font-size: var(--font-size-xs);
  color: var(--m3-on-surface-variant);
  min-width: 45px;
  text-align: right;
}
.remaining-text {
  margin-left: 12px;
  color: var(--m3-on-surface-variant);
  font-size: var(--font-size-xs);
}
@media (prefers-reduced-motion: reduce) {
  .piece-map-toggle,
  .piece-map-chevron,
  .piece-map-collapse-enter-active,
  .piece-map-collapse-leave-active {
    transition: none;
  }
}
</style>
