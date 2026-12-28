<script setup lang="ts">
/** @fileoverview Single-line compact task row with percentage and actions. */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { TASK_STATUS } from '@shared/constants'
import { NIcon } from 'naive-ui'
import MTooltip from '@/components/common/MTooltip.vue'
import AnimatedNumber from '@/components/common/AnimatedNumber.vue'
import { AlertCircleOutline, CheckmarkCircleOutline, RadioOutline, TimeOutline } from '@vicons/ionicons5'
import { useTaskCardModel } from '@/composables/useTaskCardModel'
import { useTaskFileIcon } from '@/composables/useTaskFileIcon'
import { usePlatform } from '@/composables/usePlatform'
import { canOpenTaskContent, dragTaskContent } from '@/composables/useTaskContentOpen'
import { useTaskFileMissing } from '@/composables/useTaskFileMissing'
import TaskItemActions from './TaskItemActions.vue'
import WebDavStatusBadge from './WebDavStatusBadge.vue'
import TaskTextTransition from './TaskTextTransition.vue'
import type { Component } from 'vue'
import type { Aria2Task } from '@shared/types'
import { getTaskAccentColor } from '@shared/utils/task'

const props = withDefaults(defineProps<{ task: Aria2Task; actionPending?: boolean }>(), { actionPending: false })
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
  'select-files': [task: Aria2Task]
  'send-to-local': [task: Aria2Task]
  'remote-details': [task: Aria2Task]
  'remote-checksum': [task: Aria2Task]
  'stop-seeding': [task: Aria2Task]
}>()

const { t } = useI18n()
const { isAndroid } = usePlatform()
const taskRef = computed(() => props.task)
const { taskFullName, isSharing, statusBadge, isActive, indeterminate, percent } = useTaskCardModel(taskRef)
const fileIcon = useTaskFileIcon(taskFullName)
const cardStyle = computed(() => ({ '--task-device-accent': getTaskAccentColor(props.task) }))
const formatPercent = (value: number) => `${Math.round(value)}%`
const { fileMissing, fileState } = useTaskFileMissing(taskRef)
// The rail orders the list; the rest of a finished card drags its file out.
const contentDraggable = computed(
  () =>
    !props.task.remote &&
    !isAndroid.value &&
    !fileMissing.value &&
    !props.actionPending &&
    (props.task.status === TASK_STATUS.COMPLETE || isSharing.value),
)

const remoteOffline = computed(() => Boolean(props.task.remote && !props.task.remote.online))

const compactStatus = computed<{ label: string; tone: string; icon: Component } | null>(() => {
  if (props.task.remote) {
    if (remoteOffline.value) return { label: t('task.remote-offline'), tone: 'muted', icon: AlertCircleOutline }
    const status = props.task.status
    const complete = status === TASK_STATUS.COMPLETE || Boolean(props.task.remote.seeder)
    return {
      label: complete
        ? t('task.status-complete')
        : status === TASK_STATUS.ERROR
          ? t('task.status-error')
          : status === TASK_STATUS.PAUSED
            ? t('task.status-paused')
            : status === TASK_STATUS.WAITING
              ? t('task.status-waiting')
              : t('task.status-active'),
      tone: complete
        ? 'success'
        : status === TASK_STATUS.ERROR
          ? 'error'
          : status === TASK_STATUS.WAITING
            ? 'waiting'
            : 'muted',
      icon: complete ? CheckmarkCircleOutline : status === TASK_STATUS.ERROR ? AlertCircleOutline : RadioOutline,
    }
  }
  if (fileMissing.value) {
    return {
      label: fileState.value === 'inaccessible' ? t('task.file-inaccessible') : t('task.file-missing'),
      tone: 'error',
      icon: AlertCircleOutline,
    }
  }
  if (!statusBadge.value) return null

  switch (statusBadge.value.key) {
    case TASK_STATUS.ERROR:
      return { label: statusBadge.value.label, tone: 'error', icon: AlertCircleOutline }
    case TASK_STATUS.WAITING:
      return { label: statusBadge.value.label, tone: statusBadge.value.tone, icon: TimeOutline }
    case 'bt-metadata-fetching':
      return { label: statusBadge.value.label, tone: statusBadge.value.tone, icon: RadioOutline }
    default:
      return { label: statusBadge.value.label, tone: statusBadge.value.tone, icon: RadioOutline }
  }
})

const compactStatusColor = computed(() => {
  if (!compactStatus.value && isActive.value) return 'var(--m3-status-active)'
  switch (compactStatus.value?.tone) {
    case 'error':
      return 'var(--m3-error)'
    case 'success':
      return 'var(--m3-status-success)'
    case 'waiting':
      return 'var(--m3-status-waiting)'
    default:
      return 'var(--m3-on-surface-variant)'
  }
})
</script>

<template>
  <div
    class="task-compact-item"
    :style="cardStyle"
    :class="{
      'is-sharing': isSharing,
      'is-remote-offline': remoteOffline,
    }"
    @dblclick="
      !task.remote && !fileMissing && !actionPending && canOpenTaskContent(task, $event) && emit('open-file', task)
    "
  >
    <div class="compact-body" :draggable="contentDraggable" @dragstart="dragTaskContent(task, $event)">
      <span class="compact-drag-handle" data-task-drag-handle aria-hidden="true">
        <span class="compact-file-icon" :class="`compact-file-icon--${fileIcon.tone}`">
          <NIcon :size="15"><component :is="fileIcon.icon" /></NIcon>
        </span>
      </span>
      <span v-if="task.remote" class="compact-remote-badge">{{ task.remote.deviceName }}</span>
      <MTooltip placement="bottom-start">
        <template #trigger>
          <div class="compact-name">
            <TaskTextTransition :value="taskFullName">{{ taskFullName }}</TaskTextTransition>
          </div>
        </template>
        {{ taskFullName }}
      </MTooltip>
      <span
        class="compact-percent"
        :style="{ color: compactStatusColor }"
        :title="compactStatus?.label ?? t('task.status-active')"
      >
        <AnimatedNumber v-if="!indeterminate" :value="percent" :formatter="formatPercent" />
        <template v-else>—</template>
      </span>
      <span class="compact-status-text">{{ compactStatus?.label ?? t('task.status-active') }}</span>
      <WebDavStatusBadge :gid="task.gid" compact />
      <TaskItemActions
        :task="task"
        :file-missing="fileMissing"
        :pending="actionPending"
        density="compact"
        minimal
        @pause="emit('pause', task)"
        @resume="emit('resume', task)"
        @retry="emit('retry', task)"
        @redownload="emit('redownload', task)"
        @finish-sharing="emit('finish-sharing', task)"
        @finish-media="emit('finish-media', task)"
        @delete="emit('delete', task)"
        @delete-record="emit('delete-record', task)"
        @copy-link="emit('copy-link', task)"
        @show-info="emit('show-info', task)"
        @folder="emit('folder', task)"
        @checksum="emit('checksum', task)"
        @install-apk="emit('install-apk', task)"
        @preview-media="emit('preview-media', task)"
        @select-files="emit('select-files', task)"
        @send-to-local="emit('send-to-local', task)"
        @remote-details="emit('remote-details', task)"
        @remote-checksum="emit('remote-checksum', task)"
        @stop-seeding="emit('stop-seeding', task)"
      />
    </div>
  </div>
</template>

<style scoped>
.task-compact-item {
  position: relative;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-height: 44px;
  background:
    linear-gradient(
      270deg,
      color-mix(in srgb, var(--task-device-accent, var(--m3-primary)) 10%, transparent) 0%,
      transparent 62%
    ),
    var(--task-item-bg);
  border: 1px solid var(--m3-outline-variant);
  border-left: 3px solid var(--task-device-accent, var(--m3-outline-variant));
  border-radius: var(--radius-sm);
  overflow: hidden;
  transition: border-color 0.2s cubic-bezier(0.2, 0, 0, 1);
}
.task-compact-item::before {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  background: linear-gradient(90deg, color-mix(in srgb, var(--m3-success) 6%, transparent) 0%, transparent 40%);
  opacity: 0;
  pointer-events: none;
  transition: opacity var(--task-motion-state) var(--task-motion-ease);
}
.task-compact-item.is-sharing {
  border-left-color: var(--task-device-accent, var(--m3-success));
}
.task-compact-item.is-sharing::before {
  opacity: 1;
}
.task-compact-item.is-remote-offline {
  opacity: 0.55;
}
.compact-remote-badge {
  flex: 0 1 auto;
  max-width: 16%;
  overflow: hidden;
  padding: 1px 6px;
  color: var(--m3-on-tertiary-container);
  background: var(--m3-tertiary-container);
  border-radius: var(--radius-full);
  font-size: 10px;
  font-weight: 600;
  line-height: 16px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.compact-body {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  min-height: 44px;
  padding: 6px 8px;
}
.compact-drag-handle {
  display: grid;
  flex: 0 0 24px;
  width: 24px;
  height: 24px;
  place-items: center;
}
.compact-file-icon {
  display: grid;
  width: 24px;
  height: 24px;
  place-items: center;
  color: var(--m3-primary);
  background: color-mix(in srgb, var(--m3-primary) 12%, var(--m3-surface-container));
  border-radius: 8px;
}
@media (max-width: 768px), (pointer: coarse) {
  .compact-body {
    gap: 4px;
    padding: 0 4px 0 2px;
  }
  .compact-drag-handle {
    flex: 0 0 44px;
    width: 44px;
    height: 44px;
  }
}
.compact-file-icon--video {
  color: var(--m3-tertiary);
  background: color-mix(in srgb, var(--m3-tertiary) 12%, var(--m3-surface-container));
}
.compact-file-icon--audio {
  color: var(--m3-success);
  background: color-mix(in srgb, var(--m3-success) 12%, var(--m3-surface-container));
}
.compact-file-icon--image {
  color: var(--m3-secondary);
  background: color-mix(in srgb, var(--m3-secondary) 12%, var(--m3-surface-container));
}
.compact-body :deep(.n-tooltip-trigger) {
  flex: 1 1 auto;
  min-width: 0;
  max-width: 100%;
}
.compact-body :deep(.task-item-actions) {
  flex: 0 0 auto;
  /* Pinned to the right edge of the row so it never looks glued to the name. */
  margin-left: auto;
  padding-left: 6px;
  border-left: 1px solid color-mix(in srgb, var(--m3-outline-variant) 70%, transparent);
}
.compact-name {
  display: block;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  color: var(--m3-on-surface-variant);
  font-size: var(--font-size-base);
  line-height: 20px;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.compact-name > .task-text-transition {
  display: block;
  min-width: 0;
}
.compact-name :deep(.task-text-transition-content) {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.compact-percent {
  flex: 0 0 auto;
  min-width: 4ch;
  font-size: var(--font-size-xs);
  line-height: 14px;
  font-weight: 600;
  text-align: end;
  font-variant-numeric: tabular-nums;
}
.compact-status-text {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}
</style>
