<script setup lang="ts">
/** @fileoverview Action buttons for individual task items. */
import { computed, h, type Component } from 'vue'
import { getActivePinia } from 'pinia'
import { useI18n } from 'vue-i18n'
import { useMediaQuery } from '@vueuse/core'
import { canFinishMedia } from '@shared/utils/media'
import { TASK_STATUS } from '@shared/constants'
import { NDropdown, NIcon, type DropdownOption } from 'naive-ui'
import MTooltip from '@/components/common/MTooltip.vue'
import { triggerHaptic } from '@/composables/useHaptics'
import { usePlatform } from '@/composables/usePlatform'
import { usePreferenceStore } from '@/stores/preference'
import {
  PauseOutline,
  PlayOutline,
  StopCircleOutline,
  RefreshOutline,
  CloseOutline,
  TrashOutline,
  LinkOutline,
  InformationCircleOutline,
  FolderOpenOutline,
  ListOutline,
  ShareSocialOutline,
  ShieldCheckmarkOutline,
  DocumentTextOutline,
  CubeOutline,
  PlayCircleOutline,
  EllipsisHorizontalOutline,
} from '@vicons/ionicons5'
import SendToDeviceIcon from './SendToDeviceIcon.vue'
import type { Aria2Task } from '@shared/types'
import { getBtLifecycleState } from '@/composables/useBtLifecycle'
import { getSharingActionLabelKey, getTaskSharingState } from '@shared/utils/task'

const props = withDefaults(
  defineProps<{
    task: Aria2Task
    fileMissing?: boolean
    pending?: boolean
    density?: 'full' | 'compact' | 'detail'
    minimal?: boolean
  }>(),
  { density: 'full', minimal: false },
)
const emit = defineEmits<{
  pause: []
  resume: []
  retry: []
  redownload: []
  'finish-sharing': []
  'finish-media': []
  delete: []
  'delete-record': []
  'copy-link': []
  'show-info': []
  folder: []
  checksum: []
  'share-file': []
  'select-files': []
  'send-to-local': []
  'remote-details': []
  'remote-checksum': []
  'stop-seeding': []
  'install-apk': []
  'preview-media': []
}>()

const { t } = useI18n()
const { isAndroid } = usePlatform()
const preferenceStore = getActivePinia() ? usePreferenceStore() : null
const isMobileViewport = useMediaQuery('(max-width: 768px), (pointer: coarse)')
const actionBarMode = computed(() => preferenceStore?.config.taskActionBarMode ?? 'fit')
const shouldStreamlineActions = computed(
  () => props.density === 'compact' && !props.minimal && isMobileViewport.value && actionBarMode.value === 'compact',
)
const androidFolderLabel = computed(() => t('task.open-file'))
const desktopFolderLabel = computed(() => t('task.show-in-folder'))
const folderActionLabel = computed(() => (isAndroid.value ? androidFolderLabel.value : desktopFolderLabel.value))

/** Package formats the Android installer understands. */
const INSTALLABLE_EXTENSIONS = new Set(['apk', 'apks', 'xapk'])
/** Formats the system player can preview. */
const PREVIEWABLE_EXTENSIONS = new Set([
  'mp4',
  'mkv',
  'webm',
  'mov',
  'm4v',
  'avi',
  'flv',
  'ts',
  'mp3',
  'flac',
  'm4a',
  'ogg',
  'opus',
  'wav',
  'aac',
])

/** Extension of the task's first file, lowercased and without the dot. */
function taskFileExtension(task: Aria2Task): string {
  const raw = task.files?.[0]?.path ?? task.files?.[0]?.uris?.[0]?.uri ?? ''
  const name = raw.split(/[\\/]/).pop() ?? ''
  return name.includes('.') ? name.split('.').pop()!.toLowerCase() : ''
}

interface ActionDef {
  key: string
  icon: Component
  label: string
  event: string
  emphasis?: boolean
  disabled?: boolean
}

function remoteActions(): ActionDef[] {
  const remote = props.task.remote
  if (!remote) return []
  const offline = !remote.online
  const busy = offline || props.pending
  const complete = props.task.status === TASK_STATUS.COMPLETE || Boolean(remote.seeder)
  const list: ActionDef[] = []
  if (props.task.status === TASK_STATUS.ACTIVE || props.task.status === TASK_STATUS.WAITING) {
    list.push({ key: 'toggle', icon: PauseOutline, label: t('task.pause-task'), event: 'pause', disabled: busy })
  } else if (props.task.status === TASK_STATUS.PAUSED) {
    list.push({ key: 'toggle', icon: PlayOutline, label: t('task.resume-task'), event: 'resume', disabled: busy })
  }
  if (complete) {
    list.push({
      key: 'send-to-local',
      icon: SendToDeviceIcon,
      label: t('task.remote-send-local'),
      event: 'send-to-local',
      emphasis: true,
      disabled: busy,
    })
  }
  if (remote.seeder) {
    list.push({
      key: 'stop-seeding',
      icon: StopCircleOutline,
      label: t('task.remote-stop-seeding'),
      event: 'stop-seeding',
      disabled: busy,
    })
  }
  list.push({
    key: 'details',
    icon: DocumentTextOutline,
    label: t('task.remote-details'),
    event: 'remote-details',
  })
  if (complete) {
    list.push({
      key: 'checksum',
      icon: ShieldCheckmarkOutline,
      label: t('task.remote-checksum'),
      event: 'remote-checksum',
      disabled: offline,
    })
  }
  list.push({ key: 'delete', icon: TrashOutline, label: t('task.delete-task'), event: 'delete' })
  if (props.minimal) {
    // The compact row keeps a single row action so the filename gets the space.
    // "Send to this device" stays reachable by swiping the row right, and from
    // the task detail page.
    const details = list.find((action) => action.key === 'details')
    return details ? [details] : []
  }
  return list.reverse()
}

const actions = computed(() => {
  if (props.task.remote) return remoteActions()
  const lifecycle = getBtLifecycleState(props.task)
  const sharing = getTaskSharingState(props.task)
  let primary: ActionDef[]
  if (props.task.media?.state === 'awaiting-selection') {
    primary = [
      { key: 'select-content', icon: ListOutline, label: t('media.select-tracks'), event: 'resume', emphasis: true },
      { key: 'delete', icon: CloseOutline, label: t('task.delete-task'), event: 'delete' },
    ]
  } else if (lifecycle === 'selection') {
    primary = [
      {
        key: 'select-files',
        icon: ListOutline,
        label: t('task.select-files'),
        event: 'select-files',
        emphasis: true,
      },
      { key: 'delete', icon: CloseOutline, label: t('task.delete-task'), event: 'delete' },
    ]
  } else if (lifecycle === 'recovering') {
    primary = [{ key: 'delete', icon: CloseOutline, label: t('task.delete-task'), event: 'delete' }]
  } else if (lifecycle === 'error') {
    primary = [
      ...(props.task.status === TASK_STATUS.ERROR
        ? [{ key: 'retry', icon: RefreshOutline, label: t('task.retry-task'), event: 'retry' }]
        : []),
      { key: 'info', icon: InformationCircleOutline, label: t('task.task-detail-title'), event: 'show-info' },
      { key: 'delete', icon: CloseOutline, label: t('task.delete-task'), event: 'delete' },
    ]
  } else if (sharing?.phase === 'active') {
    primary = [
      { key: 'toggle', icon: PauseOutline, label: t(getSharingActionLabelKey(sharing.kind, 'pause')), event: 'pause' },
      {
        key: 'finish-sharing',
        icon: StopCircleOutline,
        label: t(getSharingActionLabelKey(sharing.kind, 'finish')),
        event: 'finish-sharing',
      },
      { key: 'delete', icon: CloseOutline, label: t('task.delete-task'), event: 'delete' },
    ]
  } else if (sharing?.phase === 'paused') {
    primary = [
      { key: 'toggle', icon: PlayOutline, label: t(getSharingActionLabelKey(sharing.kind, 'resume')), event: 'resume' },
      {
        key: 'finish-sharing',
        icon: StopCircleOutline,
        label: t(getSharingActionLabelKey(sharing.kind, 'finish')),
        event: 'finish-sharing',
      },
      { key: 'delete', icon: CloseOutline, label: t('task.delete-task'), event: 'delete' },
    ]
  } else {
    const actionsMap: Record<string, ActionDef[]> = {
      [TASK_STATUS.ACTIVE]: [
        { key: 'toggle', icon: PauseOutline, label: t('task.pause-task'), event: 'pause' },
        { key: 'delete', icon: CloseOutline, label: t('task.delete-task'), event: 'delete' },
      ],
      [TASK_STATUS.PAUSED]: [
        { key: 'toggle', icon: PlayOutline, label: t('task.resume-task'), event: 'resume' },
        { key: 'delete', icon: CloseOutline, label: t('task.delete-task'), event: 'delete' },
      ],
      [TASK_STATUS.WAITING]: [
        { key: 'toggle', icon: PauseOutline, label: t('task.pause-task'), event: 'pause' },
        { key: 'delete', icon: CloseOutline, label: t('task.delete-task'), event: 'delete' },
      ],
      [TASK_STATUS.ERROR]: [
        { key: 'folder', icon: FolderOpenOutline, label: folderActionLabel.value, event: 'folder' },
        { key: 'retry', icon: RefreshOutline, label: t('task.retry-task'), event: 'retry' },
        { key: 'trash', icon: TrashOutline, label: t('task.remove-record'), event: 'delete-record' },
      ],
      [TASK_STATUS.COMPLETE]: [
        { key: 'folder', icon: FolderOpenOutline, label: folderActionLabel.value, event: 'folder' },
        { key: 'redownload', icon: RefreshOutline, label: t('task.restart-task'), event: 'redownload' },
        { key: 'trash', icon: TrashOutline, label: t('task.remove-record'), event: 'delete-record' },
      ],
      [TASK_STATUS.REMOVED]: [
        { key: 'folder', icon: FolderOpenOutline, label: folderActionLabel.value, event: 'folder' },
        { key: 'redownload', icon: RefreshOutline, label: t('task.restart-task'), event: 'redownload' },
        { key: 'trash', icon: TrashOutline, label: t('task.remove-record'), event: 'delete-record' },
      ],
    }
    primary = actionsMap[props.task.status] || []
  }
  if (canFinishMedia(props.task))
    primary.unshift({ key: 'finish-media', icon: StopCircleOutline, label: t('media.finish'), event: 'finish-media' })
  const primaryKeys = new Set(primary.map((a) => a.key))

  // Destructive actions (trash, delete) always go to the far right
  const destructiveKeys = new Set(['trash', 'delete'])
  const leading = primary.filter((a) => !destructiveKeys.has(a.key))
  const trailing = primary.filter((a) => destructiveKeys.has(a.key))

  const common: ActionDef[] = [
    ...(props.task.status === TASK_STATUS.COMPLETE || props.task.status === TASK_STATUS.REMOVED || sharing
      ? [{ key: 'folder', icon: FolderOpenOutline, label: folderActionLabel.value, event: 'folder' }]
      : !isAndroid.value
        ? [{ key: 'folder', icon: FolderOpenOutline, label: folderActionLabel.value, event: 'folder' }]
        : []),
    ...(props.task.status === TASK_STATUS.COMPLETE || props.task.status === TASK_STATUS.REMOVED || sharing
      ? [{ key: 'checksum', icon: ShieldCheckmarkOutline, label: t('task.sha256'), event: 'checksum' }]
      : []),
    { key: 'link', icon: LinkOutline, label: t('task.copy-link'), event: 'copy-link' },
    { key: 'info', icon: InformationCircleOutline, label: t('task.task-detail-title'), event: 'show-info' },
    ...(isAndroid.value && (props.task.status === TASK_STATUS.COMPLETE || props.task.status === TASK_STATUS.REMOVED)
      ? [
          {
            key: 'share-file',
            icon: ShareSocialOutline,
            label: t('task.share-file'),
            event: 'share-file',
          },
        ]
      : []),
    ...(isAndroid.value && (props.task.status === TASK_STATUS.COMPLETE || props.task.status === TASK_STATUS.REMOVED)
      ? [
          ...(INSTALLABLE_EXTENSIONS.has(taskFileExtension(props.task))
            ? [{ key: 'install-apk', icon: CubeOutline, label: t('task.install-apk'), event: 'install-apk' }]
            : []),
          ...(PREVIEWABLE_EXTENSIONS.has(taskFileExtension(props.task))
            ? [
                {
                  key: 'preview-media',
                  icon: PlayCircleOutline,
                  label: t('task.preview-media'),
                  event: 'preview-media',
                },
              ]
            : []),
        ]
      : []),
  ].filter((a) => !primaryKeys.has(a.key))

  const fullOrdered = [...leading, ...common, ...trailing]
    .filter(
      (action) =>
        action.key !== 'folder' ||
        !isAndroid.value ||
        props.task.status === TASK_STATUS.COMPLETE ||
        props.task.status === TASK_STATUS.REMOVED ||
        sharing !== null,
    )
    .map((action) =>
      action.key === 'retry' || action.key === 'redownload' ? { ...action, disabled: props.pending } : action,
    )

  if (props.minimal) {
    return [{ key: 'info', icon: InformationCircleOutline, label: t('task.task-detail-title'), event: 'show-info' }]
  }
  if (props.density === 'detail') return fullOrdered.filter((action) => action.key !== 'info').reverse()

  if (shouldStreamlineActions.value && fullOrdered.length > 5) {
    const hasSpecializedOpen = fullOrdered.some((a) => a.key === 'install-apk' || a.key === 'preview-media')
    const foldKeys = new Set<string>(['checksum', 'link'])
    if (isAndroid.value && hasSpecializedOpen) {
      foldKeys.add('folder')
    }
    let kept = fullOrdered.filter((a) => !foldKeys.has(a.key))
    let folded = fullOrdered.filter((a) => foldKeys.has(a.key))
    // Keep total bar slots (including the "more" trigger) at most 6 on mobile.
    if (folded.length > 0 && kept.length >= 6) {
      const redownload = kept.find((a) => a.key === 'redownload')
      if (redownload) {
        kept = kept.filter((a) => a.key !== 'redownload')
        folded = [redownload, ...folded]
      }
    }
    if (folded.length > 0) {
      const keptNonDestructive = kept.filter((a) => !destructiveKeys.has(a.key))
      const keptDestructive = kept.filter((a) => destructiveKeys.has(a.key))
      const moreDef: ActionDef = {
        key: 'more',
        icon: EllipsisHorizontalOutline,
        label: t('task.more-actions'),
        event: 'more',
      }
      return [...keptNonDestructive, moreDef, ...keptDestructive].reverse()
    }
  }

  return fullOrdered.reverse()
})

const overflowActions = computed<ActionDef[]>(() => {
  if (!shouldStreamlineActions.value || props.task.remote) return []
  const visibleKeys = new Set(actions.value.map((a) => a.key))
  if (!visibleKeys.has('more')) return []
  const candidates: ActionDef[] = []
  const status = props.task.status
  const sharing = getTaskSharingState(props.task)
  if ((status === TASK_STATUS.COMPLETE || status === TASK_STATUS.REMOVED) && !visibleKeys.has('redownload')) {
    candidates.push({
      key: 'redownload',
      icon: RefreshOutline,
      label: t('task.restart-task'),
      event: 'redownload',
      disabled: props.pending,
    })
  }
  if ((status === TASK_STATUS.COMPLETE || status === TASK_STATUS.REMOVED || sharing) && !visibleKeys.has('folder')) {
    candidates.push({
      key: 'folder',
      icon: FolderOpenOutline,
      label: folderActionLabel.value,
      event: 'folder',
    })
  }
  if ((status === TASK_STATUS.COMPLETE || status === TASK_STATUS.REMOVED || sharing) && !visibleKeys.has('checksum')) {
    candidates.push({
      key: 'checksum',
      icon: ShieldCheckmarkOutline,
      label: t('task.sha256'),
      event: 'checksum',
    })
  }
  if (!visibleKeys.has('link')) {
    candidates.push({
      key: 'link',
      icon: LinkOutline,
      label: t('task.copy-link'),
      event: 'copy-link',
    })
  }
  return candidates
})

const overflowOptions = computed<DropdownOption[]>(() =>
  overflowActions.value.map((action) => ({
    key: action.event,
    label: action.label,
    disabled: action.disabled,
    icon: () => h(NIcon, null, { default: () => h(action.icon) }),
  })),
)

function onOverflowSelect(key: string | number) {
  onAction(String(key))
}

function onAction(event: string) {
  switch (event) {
    case 'pause':
      emit('pause')
      break
    case 'resume':
      emit('resume')
      break
    case 'retry':
      emit('retry')
      break
    case 'redownload':
      emit('redownload')
      break
    case 'finish-media':
      emit('finish-media')
      break
    case 'finish-sharing':
      emit('finish-sharing')
      break
    case 'delete':
      triggerHaptic()
      emit('delete')
      break
    case 'delete-record':
      triggerHaptic()
      emit('delete-record')
      break
    case 'copy-link':
      emit('copy-link')
      break
    case 'show-info':
      emit('show-info')
      break
    case 'folder':
      emit('folder')
      break
    case 'checksum':
      emit('checksum')
      break
    case 'install-apk':
      emit('install-apk')
      break
    case 'preview-media':
      emit('preview-media')
      break
    case 'share-file':
      emit('share-file')
      break
    case 'select-files':
      emit('select-files')
      break
    case 'send-to-local':
      emit('send-to-local')
      break
    case 'remote-details':
      emit('remote-details')
      break
    case 'remote-checksum':
      emit('remote-checksum')
      break
    case 'stop-seeding':
      emit('stop-seeding')
      break
  }
}
</script>

<template>
  <TransitionGroup
    tag="ul"
    name="action-item"
    class="task-item-actions"
    :class="{
      'task-item-actions--compact': props.density === 'compact',
      'task-item-actions--mobile-scroll': actionBarMode === 'scroll',
    }"
  >
    <li v-for="action in actions" :key="action.key" class="task-item-action-slot">
      <NDropdown
        v-if="action.key === 'more'"
        trigger="click"
        placement="bottom-end"
        :options="overflowOptions"
        @select="onOverflowSelect"
      >
        <button type="button" class="task-item-action" :aria-label="action.label" @click.stop>
          <span class="task-action-visual" aria-hidden="true">
            <NIcon class="task-action-icon"><component :is="action.icon" /></NIcon>
          </span>
        </button>
      </NDropdown>
      <MTooltip v-else>
        <template #trigger>
          <button
            type="button"
            class="task-item-action"
            :class="{ 'task-item-action--emphasis': action.emphasis }"
            :aria-label="action.label"
            :disabled="action.disabled"
            @click="onAction(action.event)"
          >
            <span class="task-action-visual" aria-hidden="true">
              <Transition name="icon-swap">
                <NIcon :key="action.event" class="task-action-icon"><component :is="action.icon" /></NIcon>
              </Transition>
            </span>
          </button>
        </template>
        {{ action.label }}
      </MTooltip>
    </li>
  </TransitionGroup>
</template>

<style scoped>
.task-item-actions {
  --task-action-height: 32px;
  --task-action-padding-x: 12px;
  --task-action-item-margin: 3px;
  --task-action-icon-size: 20px;
  --task-action-item-max-width: 38px;
  --task-action-button-size: 32px;
  display: flex;
  align-items: center;
  height: var(--task-action-height);
  padding: 0 var(--task-action-padding-x);
  margin: 0;
  overflow: hidden;
  user-select: none;
  cursor: default;
  direction: rtl;
  border: 1px solid var(--m3-surface-container-highest);
  color: var(--m3-outline);
  background-color: var(--task-action-bg);
  border-radius: var(--radius-full);
  transition: all 0.2s cubic-bezier(0.2, 0, 0, 1);
  list-style: none;
}
.task-item-actions:hover {
  border-color: var(--m3-outline);
  background-color: var(--m3-surface-container-high);
}
.task-item-action-slot {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 var(--task-action-button-size);
  width: var(--task-action-button-size);
  height: var(--task-action-button-size);
  margin: 0 var(--task-action-item-margin);
  max-width: var(--task-action-item-max-width);
  direction: ltr;
  transition:
    max-width 0.2s ease-out,
    margin 0.2s ease-out,
    opacity 0.2s ease-out;
}
.task-item-action {
  appearance: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: var(--task-action-button-size);
  height: var(--task-action-button-size);
  min-width: var(--task-action-button-size);
  margin: 0;
  padding: 0;
  border: 0;
  color: inherit;
  background: transparent;
  font: inherit;
  font-size: 0;
  line-height: var(--task-action-icon-size);
  cursor: pointer;
  transition: color 0.15s;
}
.task-item-actions--compact {
  --task-action-height: 28px;
  --task-action-padding-x: 0;
  --task-action-item-margin: 2px;
  --task-action-icon-size: 15px;
  --task-action-item-max-width: 26px;
  --task-action-button-size: 26px;
  border: 0;
  background: transparent;
  border-radius: 0;
}
.task-item-actions--compact:hover,
.task-item-actions--compact:focus-within {
  background: transparent;
}
.task-item-action:hover,
.task-item-action:active,
.task-item-action:focus-visible {
  color: var(--m3-primary);
}
.task-item-action--emphasis {
  color: var(--m3-primary);
}
.task-item-action:disabled {
  cursor: default;
  opacity: 0.56;
}
.task-action-visual {
  display: inline-grid;
  align-items: center;
  justify-content: center;
  width: var(--task-action-icon-size);
  height: var(--task-action-icon-size);
  transform: scale(1);
  transform-origin: center;
  transition: transform 0.18s cubic-bezier(0.05, 0.7, 0.1, 1);
}
.task-item-action:active .task-action-visual {
  transform: scale(0.9);
  transition: transform 0.09s cubic-bezier(0.2, 0, 0, 1);
}

.task-action-icon {
  grid-area: 1 / 1;
  font-size: var(--task-action-icon-size);
}

/* M3 icon crossfade for play ↔ pause toggle */
.icon-swap-enter-active {
  transition: opacity var(--task-motion-enter) var(--task-motion-ease);
}
.icon-swap-leave-active {
  transition: opacity var(--task-motion-leave) var(--task-motion-ease);
}
.icon-swap-enter-from {
  opacity: 0;
}
.icon-swap-leave-to {
  opacity: 0;
}
/* ── TransitionGroup: directional toolbar grow/shrink ────────── */

/* Enter: button slides in horizontally (width 0 → full) */
.action-item-enter-active {
  transition:
    opacity 0.2s ease-out,
    max-width 0.2s ease-out,
    margin 0.2s ease-out;
}

/* Leave: button collapses out horizontally (width full → 0) */
.action-item-leave-active {
  transition:
    opacity 0.15s ease-in,
    max-width 0.15s ease-in,
    margin 0.15s ease-in;
}

.action-item-enter-from {
  opacity: 0;
  max-width: 0 !important;
  margin: 0 !important;
  overflow: hidden;
}

.action-item-leave-to {
  opacity: 0;
  max-width: 0 !important;
  margin: 0 !important;
  overflow: hidden;
}

/* Move transition: remaining items slide smoothly to fill gaps */
.action-item-move {
  transition: transform 0.2s ease-out;
}

@media (max-width: 768px), (pointer: coarse) {
  .task-item-actions {
    flex-wrap: nowrap;
    max-width: 100%;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    -webkit-overflow-scrolling: touch;
  }
  .task-item-actions::-webkit-scrollbar {
    display: none;
  }
  .task-item-actions:not(.task-item-actions--compact) {
    --task-action-height: 44px;
    --task-action-padding-x: 4px;
    --task-action-item-margin: 0;
    --task-action-icon-size: 20px;
    --task-action-item-max-width: 44px;
    --task-action-button-size: 44px;
    border-radius: var(--radius-lg);
  }
  .task-item-actions.task-item-actions--compact {
    --task-action-height: 44px;
    --task-action-padding-x: 0;
    --task-action-item-margin: 0;
    --task-action-icon-size: 16px;
    --task-action-item-max-width: 44px;
    --task-action-button-size: 44px;
    width: 100%;
  }
  /* Plan A (default fit & streamlined compact): single row, keep 44px height,
     flex slot width down cleanly to 34px on 360px phones, scroll only if narrower. */
  .task-item-actions:not(.task-item-actions--mobile-scroll) .task-item-action-slot {
    flex: 0 1 44px;
    width: 44px;
    min-width: 34px;
    max-width: 44px;
    height: 44px;
  }
  .task-item-actions:not(.task-item-actions--mobile-scroll) .task-item-action {
    width: 100%;
    min-width: 0;
    height: 44px;
    min-height: 44px;
  }
  /* Scroll mode: strict 44x44px buttons with horizontal touch scrolling. */
  .task-item-actions.task-item-actions--mobile-scroll .task-item-action-slot {
    flex: 0 0 44px;
    width: 44px;
    min-width: 44px;
    max-width: 44px;
    height: 44px;
  }
}
</style>
