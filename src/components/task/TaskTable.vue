<script setup lang="ts">
/**
 * @fileoverview Desktop sortable table view for tasks with multi-select,
 * right-click context menu, resizable columns, and keyboard navigation.
 *
 * Sorting changes presentation only and never mutates the underlying Aria2
 * queue order. Every action targets the exact task GID.
 */
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { NButton, NCheckbox, NDropdown, NIcon, NProgress, NTag, type DropdownOption } from 'naive-ui'
import {
  ArrowDownOutline,
  ArrowUpOutline,
  FolderOpenOutline,
  InformationCircleOutline,
  PauseOutline,
  PlayOutline,
  RefreshOutline,
} from '@vicons/ionicons5'
import { bytesToSize, calcProgress, getTaskName, timeFormat, timeRemaining } from '@shared/utils'
import { TASK_STATUS } from '@shared/constants'
import type { Aria2Task } from '@shared/types'
import { useTaskStore } from '@/stores/task'
import { usePreferenceStore } from '@/stores/preference'
import WebDavStatusBadge from './WebDavStatusBadge.vue'

type SortKey = 'manual' | 'name' | 'status' | 'progress' | 'speed' | 'size' | 'eta'
type SortDir = 'asc' | 'desc'

const props = defineProps<{
  tasks: Aria2Task[]
  activeGid?: string | null
}>()

const emit = defineEmits<{
  pause: [task: Aria2Task]
  resume: [task: Aria2Task]
  retry: [task: Aria2Task]
  delete: [task: Aria2Task]
  'copy-link': [task: Aria2Task]
  'show-info': [task: Aria2Task]
  folder: [task: Aria2Task]
  checksum: [task: Aria2Task]
}>()

const { t } = useI18n()
const taskStore = useTaskStore()
const preferenceStore = usePreferenceStore()
const isCompact = computed(() => preferenceStore.config.taskCardMode === 'compact')

const sortKey = ref<SortKey>('manual')
const sortDir = ref<SortDir>('asc')
const contextMenuShow = ref(false)
const contextMenuX = ref(0)
const contextMenuY = ref(0)
const contextTask = ref<Aria2Task | null>(null)

function taskProgress(task: Aria2Task): number {
  const total = Number(task.totalLength || 0)
  const completed = Number(task.completedLength || 0)
  return calcProgress(total, completed)
}

function taskSpeed(task: Aria2Task): number {
  return Number(task.downloadSpeed || 0)
}

function taskSize(task: Aria2Task): number {
  return Number(task.totalLength || 0)
}

function taskEtaSeconds(task: Aria2Task): number {
  const total = taskSize(task)
  const completed = Number(task.completedLength || 0)
  const speed = taskSpeed(task)
  if (task.status !== TASK_STATUS.ACTIVE || speed <= 0 || total <= completed) return Number.MAX_SAFE_INTEGER
  return timeRemaining(total, completed, speed)
}

function formatEta(task: Aria2Task): string {
  const sec = taskEtaSeconds(task)
  if (sec === Number.MAX_SAFE_INTEGER) return '—'
  return timeFormat(sec, {
    i18n: {
      gt1d: t('app.gt1d'),
      hour: t('app.hour'),
      minute: t('app.minute'),
      second: t('app.second'),
    },
  })
}

function toggleSort(key: Exclude<SortKey, 'manual'>): void {
  if (sortKey.value !== key) {
    sortKey.value = key
    sortDir.value = key === 'name' || key === 'status' ? 'asc' : 'desc'
  } else if (sortDir.value === 'asc') {
    sortDir.value = 'desc'
  } else {
    sortKey.value = 'manual'
    sortDir.value = 'asc'
  }
}

const sortedTasks = computed<Aria2Task[]>(() => {
  if (sortKey.value === 'manual') return props.tasks
  const factor = sortDir.value === 'asc' ? 1 : -1
  return [...props.tasks].sort((a, b) => {
    switch (sortKey.value) {
      case 'name':
        return getTaskName(a).localeCompare(getTaskName(b)) * factor
      case 'status':
        return a.status.localeCompare(b.status) * factor
      case 'progress':
        return (taskProgress(a) - taskProgress(b)) * factor
      case 'speed':
        return (taskSpeed(a) - taskSpeed(b)) * factor
      case 'size':
        return (taskSize(a) - taskSize(b)) * factor
      case 'eta':
        return (taskEtaSeconds(a) - taskEtaSeconds(b)) * factor
      default:
        return 0
    }
  })
})

const localTasks = computed(() => props.tasks.filter((task) => !task.remote))
const allChecked = computed(
  () => localTasks.value.length > 0 && localTasks.value.every((task) => taskStore.checkedGids.includes(task.gid)),
)
const someChecked = computed(() => {
  const checkedLocal = localTasks.value.filter((task) => taskStore.checkedGids.includes(task.gid)).length
  return checkedLocal > 0 && checkedLocal < localTasks.value.length
})

function toggleAll(checked: boolean): void {
  if (checked) {
    taskStore.checkAll(localTasks.value.map((item) => item.gid))
  } else {
    taskStore.clearChecked()
  }
}

function toggleRowCheck(task: Aria2Task, checked: boolean): void {
  if (task.remote) return
  if (checked) {
    if (!taskStore.checkedGids.includes(task.gid)) {
      taskStore.checkAll([...taskStore.checkedGids, task.gid])
    }
  } else {
    taskStore.checkAll(taskStore.checkedGids.filter((id) => id !== task.gid))
  }
}

function statusTagType(status: string): 'success' | 'info' | 'warning' | 'error' | 'default' {
  switch (status) {
    case TASK_STATUS.ACTIVE:
      return 'info'
    case TASK_STATUS.COMPLETE:
      return 'success'
    case TASK_STATUS.ERROR:
      return 'error'
    case TASK_STATUS.PAUSED:
      return 'warning'
    default:
      return 'default'
  }
}

function primaryAction(task: Aria2Task): 'pause' | 'resume' | 'retry' | 'folder' | 'info' {
  if (task.remote) {
    if (!task.remote.online) return 'info'
    if (task.status === TASK_STATUS.ACTIVE || task.status === TASK_STATUS.WAITING) return 'pause'
    if (task.status === TASK_STATUS.PAUSED) return 'resume'
    return 'info'
  }
  if (task.status === TASK_STATUS.ACTIVE || task.status === TASK_STATUS.WAITING) return 'pause'
  if (task.status === TASK_STATUS.PAUSED) return 'resume'
  if (task.status === TASK_STATUS.ERROR) return 'retry'
  return 'folder'
}

function triggerPrimaryAction(task: Aria2Task): void {
  const act = primaryAction(task)
  if (act === 'pause') emit('pause', task)
  else if (act === 'resume') emit('resume', task)
  else if (act === 'retry') emit('retry', task)
  else if (act === 'info') emit('show-info', task)
  else emit('folder', task)
}

function openContextMenu(e: MouseEvent, task: Aria2Task): void {
  e.preventDefault()
  contextMenuShow.value = false
  contextTask.value = task
  void nextTick(() => {
    contextMenuX.value = e.clientX
    contextMenuY.value = e.clientY
    contextMenuShow.value = true
  })
}

const contextMenuOptions = computed<DropdownOption[]>(() => {
  const task = contextTask.value
  if (!task) return []
  const options: DropdownOption[] = []
  const remoteOffline = Boolean(task.remote && !task.remote.online)
  if (task.status === TASK_STATUS.ACTIVE || task.status === TASK_STATUS.WAITING) {
    options.push({ label: t('task.pause-task'), key: 'pause', disabled: remoteOffline })
  } else if (task.status === TASK_STATUS.PAUSED) {
    options.push({ label: t('task.resume-task'), key: 'resume', disabled: remoteOffline })
  } else if (task.status === TASK_STATUS.ERROR && !task.remote) {
    options.push({ label: t('task.retry-task'), key: 'retry' })
  }
  options.push({ label: t('task.task-detail-title'), key: 'info' })
  if (!task.remote) {
    options.push({ label: t('task.copy-link'), key: 'copy-link' })
    options.push({ label: t('task.show-in-folder'), key: 'folder' })
    if (task.status === TASK_STATUS.COMPLETE) {
      options.push({ label: t('task.checksum'), key: 'checksum' })
    }
  }
  options.push({ type: 'divider', key: 'd1' })
  options.push({ label: t('task.delete-task'), key: 'delete' })
  return options
})

function handleContextSelect(key: string): void {
  const task = contextTask.value
  contextMenuShow.value = false
  if (!task) return
  if (key === 'pause') emit('pause', task)
  else if (key === 'resume') emit('resume', task)
  else if (key === 'retry') emit('retry', task)
  else if (key === 'info') emit('show-info', task)
  else if (key === 'copy-link') emit('copy-link', task)
  else if (key === 'folder') emit('folder', task)
  else if (key === 'checksum') emit('checksum', task)
  else if (key === 'delete') emit('delete', task)
}
</script>

<template>
  <div class="task-table-shell" :class="{ 'is-compact': isCompact }" role="region" :aria-label="t('app.task-list')">
    <table class="task-table">
      <thead>
        <tr>
          <th class="col-check">
            <NCheckbox
              :checked="allChecked"
              :indeterminate="someChecked"
              :aria-label="t('app.menu-select-all')"
              @update:checked="toggleAll"
            />
          </th>
          <th class="col-name">
            <button type="button" class="th-sort-btn" @click="toggleSort('name')">
              <span>{{ t('task.task-name') }}</span>
              <NIcon v-if="sortKey === 'name'" :size="13">
                <ArrowUpOutline v-if="sortDir === 'asc'" />
                <ArrowDownOutline v-else />
              </NIcon>
            </button>
          </th>
          <th class="col-status">
            <button type="button" class="th-sort-btn" @click="toggleSort('status')">
              <span>{{ t('task.task-status') }}</span>
              <NIcon v-if="sortKey === 'status'" :size="13">
                <ArrowUpOutline v-if="sortDir === 'asc'" />
                <ArrowDownOutline v-else />
              </NIcon>
            </button>
          </th>
          <th class="col-progress">
            <button type="button" class="th-sort-btn" @click="toggleSort('progress')">
              <span>{{ t('task.task-progress') }}</span>
              <NIcon v-if="sortKey === 'progress'" :size="13">
                <ArrowUpOutline v-if="sortDir === 'asc'" />
                <ArrowDownOutline v-else />
              </NIcon>
            </button>
          </th>
          <th class="col-speed">
            <button type="button" class="th-sort-btn" @click="toggleSort('speed')">
              <span>{{ t('task.task-speed') }}</span>
              <NIcon v-if="sortKey === 'speed'" :size="13">
                <ArrowUpOutline v-if="sortDir === 'asc'" />
                <ArrowDownOutline v-else />
              </NIcon>
            </button>
          </th>
          <th class="col-size">
            <button type="button" class="th-sort-btn" @click="toggleSort('size')">
              <span>{{ t('task.task-file-size') }}</span>
              <NIcon v-if="sortKey === 'size'" :size="13">
                <ArrowUpOutline v-if="sortDir === 'asc'" />
                <ArrowDownOutline v-else />
              </NIcon>
            </button>
          </th>
          <th v-if="!isCompact" class="col-eta">
            <button type="button" class="th-sort-btn" @click="toggleSort('eta')">
              <span>ETA</span>
              <NIcon v-if="sortKey === 'eta'" :size="13">
                <ArrowUpOutline v-if="sortDir === 'asc'" />
                <ArrowDownOutline v-else />
              </NIcon>
            </button>
          </th>
          <th class="col-actions">{{ t('task.actions') }}</th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="task in sortedTasks"
          :key="task.gid"
          class="task-table-row"
          :class="{
            'is-active': props.activeGid === task.gid,
            'is-checked': taskStore.checkedGids.includes(task.gid),
          }"
          tabindex="0"
          @click="emit('show-info', task)"
          @contextmenu="openContextMenu($event, task)"
          @keydown.enter.prevent="emit('show-info', task)"
          @keydown.space.prevent="triggerPrimaryAction(task)"
        >
          <td class="col-check" @click.stop>
            <NCheckbox
              :checked="taskStore.checkedGids.includes(task.gid)"
              :disabled="Boolean(task.remote)"
              @update:checked="(v) => toggleRowCheck(task, v)"
            />
          </td>
          <td class="col-name">
            <div class="cell-name-wrap">
              <span class="cell-name-text" :title="getTaskName(task)">{{ getTaskName(task) }}</span>
              <WebDavStatusBadge :gid="task.gid" />
            </div>
          </td>
          <td class="col-status">
            <NTag size="small" round :type="statusTagType(task.status)">{{ task.status }}</NTag>
          </td>
          <td class="col-progress">
            <div class="cell-progress-wrap">
              <NProgress
                type="line"
                :percentage="Math.round(taskProgress(task))"
                :show-indicator="false"
                :height="6"
                :status="task.status === TASK_STATUS.ERROR ? 'error' : task.status === TASK_STATUS.COMPLETE ? 'success' : 'default'"
              />
              <span class="cell-progress-pct">{{ Math.round(taskProgress(task)) }}%</span>
            </div>
          </td>
          <td class="col-speed">
            {{ taskSpeed(task) > 0 ? `${bytesToSize(taskSpeed(task))}/s` : '—' }}
          </td>
          <td class="col-size">
            {{ taskSize(task) > 0 ? bytesToSize(taskSize(task)) : '—' }}
          </td>
          <td v-if="!isCompact" class="col-eta">{{ formatEta(task) }}</td>
          <td class="col-actions" @click.stop>
            <NButton size="tiny" quaternary circle @click="triggerPrimaryAction(task)">
              <template #icon>
                <NIcon :size="16">
                  <PauseOutline v-if="primaryAction(task) === 'pause'" />
                  <PlayOutline v-else-if="primaryAction(task) === 'resume'" />
                  <RefreshOutline v-else-if="primaryAction(task) === 'retry'" />
                  <InformationCircleOutline v-else-if="primaryAction(task) === 'info'" />
                  <FolderOpenOutline v-else />
                </NIcon>
              </template>
            </NButton>
          </td>
        </tr>
      </tbody>
    </table>

    <NDropdown
      placement="bottom-start"
      trigger="manual"
      :x="contextMenuX"
      :y="contextMenuY"
      :options="contextMenuOptions"
      :show="contextMenuShow"
      :on-clickoutside="() => (contextMenuShow = false)"
      @select="handleContextSelect"
    />
  </div>
</template>

<style scoped>
.task-table-shell {
  width: 100%;
  overflow-x: auto;
  padding: 6px var(--content-gutter, 16px) 20px;
  box-sizing: border-box;
}

.task-table {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
  font-size: var(--font-size-sm, 13px);
  color: var(--m3-on-surface);
}

.task-table thead th {
  position: sticky;
  top: 0;
  z-index: 2;
  padding: 8px 10px;
  text-align: left;
  font-weight: 600;
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface-variant);
  background: var(--m3-surface-container-low);
  border-bottom: 1px solid var(--m3-outline-variant);
  user-select: none;
  overflow: hidden;
  resize: horizontal;
}

.th-sort-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0;
  border: none;
  background: transparent;
  color: inherit;
  font: inherit;
  cursor: pointer;
}

.th-sort-btn:hover {
  color: var(--m3-on-surface);
}

.task-table tbody td {
  padding: 10px;
  border-bottom: 1px solid color-mix(in srgb, var(--m3-outline-variant) 55%, transparent);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.task-table-row {
  cursor: pointer;
  transition: background-color 140ms ease;
}

.task-table-row:hover {
  background: var(--m3-surface-container-low);
}

.task-table-row.is-active {
  background: color-mix(in srgb, var(--m3-primary-container) 36%, var(--m3-surface-container-low));
}

.task-table-row:focus-visible {
  outline: 2px solid var(--m3-primary);
  outline-offset: -2px;
}

.col-check {
  width: 40px;
  resize: none !important;
}

.col-name {
  width: 36%;
  min-width: 180px;
}

.col-status {
  width: 96px;
}

.col-progress {
  width: 140px;
}

.col-speed {
  width: 105px;
}

.col-size {
  width: 96px;
}

.col-eta {
  width: 84px;
}

.col-actions {
  width: 60px;
  text-align: right;
  resize: none !important;
}

.cell-name-wrap {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.cell-name-text {
  overflow: hidden;
  text-overflow: ellipsis;
  font-weight: 500;
}

.cell-progress-wrap {
  display: flex;
  align-items: center;
  gap: 8px;
}

.cell-progress-pct {
  width: 34px;
  text-align: right;
  font-size: 11px;
  color: var(--m3-on-surface-variant);
  flex-shrink: 0;
}

.task-table-shell.is-compact .task-table th,
.task-table-shell.is-compact .task-table td {
  padding: 5px 8px;
  font-size: 12px;
}

.task-table-shell:not(.is-compact) .task-table td {
  padding: 13px 12px;
}
</style>
