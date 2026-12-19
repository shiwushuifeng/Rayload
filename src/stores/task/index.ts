/** @fileoverview Pinia store for download task management: list, add, pause, resume, remove. */
import { defineStore } from 'pinia'
import { canSelectMedia } from '@shared/utils/media'
import { isPendingMagnetSelectionTask } from '@/composables/useMagnetFlow'
import { useTaskSelectionStore, type SelectionRequest } from '@/stores/taskSelection'
import { computed, markRaw, reactive, ref, shallowRef, watch } from 'vue'
import { EMPTY_STRING } from '@shared/constants'
import { checkTaskIsEd2kSearch } from '@shared/utils'
import { logger } from '@shared/logger'
import type {
  Aria2Task,
  Aria2File,
  Aria2Peer,
  Aria2EngineOptions,
  AddUriParams,
  TaskApi,
  HistoryRecord,
} from '@shared/types'

import { historyRecordToTask, isMetadataTask } from '@/composables/useTaskLifecycle'
import {
  registerAddedAt,
  getAddedAt,
  trackFirstSeen,
  loadAddedAtFromRecords,
  buildSortableAddedAtMap,
} from '@/composables/useTaskOrder'
import {
  applyManualOrder,
  createManualOrderSnapshot,
  sortTasks,
  type ProgressSortField,
  type AllSortField,
  type SortDirection,
  type TaskScope,
  type TerminalSortField,
} from '@/composables/useTaskSort'
import { DEFAULT_TASK_SORT } from '@/composables/useTaskSort'
import { useHistoryStore } from '@/stores/history'
import { useDatabaseStore } from '@/stores/database'
import { usePreferenceStore } from '@/stores/preference'

import { resubmitTask, type TaskResubmissionMode } from './resubmit'
import { createTaskOperations } from './operations'

import type { TaskListRow, TaskListSnapshot, TaskDelta, TaskDetail } from '@shared/types'
import { useAppStore } from '@/stores/app'
function hydrateRow(row: TaskListRow): Aria2Task {
  return { ...row, listProjection: true, files: row.files.map((file) => ({ uris: [], ...file })) }
}
export type { Aria2Task, Aria2File, Aria2Peer }

const DEFAULT_TASK_PAGE_SIZE = 20
const TASK_SCOPES: readonly TaskScope[] = ['all', 'progress', 'failed', 'completed']

function isLiveTask(task: Aria2Task): boolean {
  return task.status === 'active' || task.status === 'waiting' || task.status === 'paused'
}

function normalizeTaskScope(list: string): TaskScope {
  return TASK_SCOPES.includes(list as TaskScope) ? (list as TaskScope) : 'all'
}

function isSameTaskFiles(prev: Aria2File[], next: Aria2File[]): boolean {
  if (prev === next) return true
  if (prev.length !== next.length) return false
  for (let i = 0; i < prev.length; i++) {
    const pf = prev[i]
    const nf = next[i]
    if (
      pf?.path !== nf?.path ||
      pf?.selected !== nf?.selected ||
      pf?.completedLength !== nf?.completedLength ||
      pf?.length !== nf?.length
    ) {
      return false
    }
  }
  return true
}

function isSameTaskSnapshot(prev: Aria2Task, next: Aria2Task): boolean {
  if (prev === next) return true
  if (
    prev.gid !== next.gid ||
    prev.status !== next.status ||
    prev.totalLength !== next.totalLength ||
    prev.completedLength !== next.completedLength ||
    prev.uploadLength !== next.uploadLength ||
    prev.downloadSpeed !== next.downloadSpeed ||
    prev.uploadSpeed !== next.uploadSpeed ||
    prev.connections !== next.connections ||
    prev.numSeeders !== next.numSeeders ||
    prev.seeder !== next.seeder ||
    prev.dir !== next.dir ||
    prev.infoHash !== next.infoHash ||
    prev.errorCode !== next.errorCode ||
    prev.errorMessage !== next.errorMessage ||
    prev.verifiedLength !== next.verifiedLength ||
    prev.verifyIntegrityPending !== next.verifyIntegrityPending ||
    prev.selectionManaged !== next.selectionManaged ||
    prev.selectionPrompt !== next.selectionPrompt ||
    prev.filesTotal !== next.filesTotal ||
    prev.following !== next.following ||
    prev.belongsTo !== next.belongsTo ||
    prev.bitfield !== next.bitfield ||
    (prev.followedBy?.length ?? 0) !== (next.followedBy?.length ?? 0)
  ) {
    return false
  }
  if (!isSameTaskFiles(prev.files ?? [], next.files ?? [])) return false
  if (
    prev.bittorrent?.state !== next.bittorrent?.state ||
    prev.bittorrent?.fileSelectionState !== next.bittorrent?.fileSelectionState ||
    prev.bittorrent?.info?.name !== next.bittorrent?.info?.name ||
    prev.bittorrent?.error?.message !== next.bittorrent?.error?.message ||
    prev.bittorrent?.progress !== next.bittorrent?.progress ||
    prev.bittorrent?.numPeers !== next.bittorrent?.numPeers ||
    prev.bittorrent?.numSeeds !== next.bittorrent?.numSeeds
  ) {
    return false
  }
  if (
    prev.media?.state !== next.media?.state ||
    prev.media?.progress !== next.media?.progress ||
    prev.media?.error !== next.media?.error ||
    prev.media?.completedDuration !== next.media?.completedDuration
  ) {
    return false
  }
  if (
    prev.ed2k?.name !== next.ed2k?.name ||
    prev.ed2k?.peerCount !== next.ed2k?.peerCount ||
    prev.ed2k?.connectedServerCount !== next.ed2k?.connectedServerCount
  ) {
    return false
  }
  if (
    Boolean(prev.remote) !== Boolean(next.remote) ||
    prev.remote?.online !== next.remote?.online ||
    prev.remote?.error !== next.remote?.error
  ) {
    return false
  }
  return true
}

export interface TaskCounts {
  all: number
  progress: number
  failed: number
  completed: number
}

export const useTaskStore = defineStore('task', () => {
  const preferenceStore = usePreferenceStore()
  const currentList = ref<TaskScope>('all')
  const taskDetailVisible = ref(false)
  const taskDetailClosing = ref(false)
  const currentTaskGid = ref(EMPTY_STRING)
  const enabledFetchPeers = ref(false)
  const currentTaskItem = shallowRef<Aria2Task | null>(null)
  const currentTaskFiles = shallowRef<Aria2File[]>([])
  const currentTaskPeers = shallowRef<Aria2Peer[]>([])
  const taskList = shallowRef<Aria2Task[]>([])
  const removingGids = ref<string[]>([])
  /** Tasks the user picked in the current list for a batch action. */
  const checkedGids = ref<string[]>([])
  const checkedGidSet = computed(() => new Set(checkedGids.value))
  const selectionMode = computed(() => checkedGids.value.length > 0)
  let checkAnchor = ''
  const resubmittingGids = ref<string[]>([])
  const resubmittingGidSet = computed(() => new Set(resubmittingGids.value))
  const taskCounts = reactive<TaskCounts>({ all: 0, progress: 0, failed: 0, completed: 0 })
  const isCurrentListEmpty = computed(() => taskList.value.length === 0)
  const taskPagination = reactive({
    all: { page: 1, total: 0, loaded: false },
    progress: { page: 1, total: 0, loaded: false },
    failed: { page: 1, total: 0, loaded: false },
    completed: { page: 1, total: 0, loaded: false },
    pageSize: clampPageSize(preferenceStore.config.taskPageSize),
  })
  const visibleTaskPageCount = ref(1)

  let api: TaskApi
  let apiReady = false
  const currentTaskDetail = shallowRef<Aria2Task | null>(null)
  const lastSequence = ref<number | null>(null)
  const createdCount = ref(0)
  let detailSequence = 0
  let liveSnapshot = new Map<string, Aria2Task>()
  let historyRecords: HistoryRecord[] = []
  let cachedHistoryRecords: HistoryRecord[] | null = null
  let cachedCompletedAtIndex = new Map<string, string>()
  let cachedHistoryTasks: Aria2Task[] = []
  let refreshWork: Promise<void> | undefined
  let refreshAgain = false
  let historyWork: Promise<void> | undefined
  let historyAgain = false
  let detailWork: Promise<void> | undefined
  const resubmissionPromises = new Map<string, Promise<void>>()
  /** In-memory map: GID → original .torrent file path for post-download cleanup. */
  const torrentSourcePaths = new Map<string, string>()
  const registerTorrentSource = (gid: string, path: string) => torrentSourcePaths.set(gid, path)
  function consumeTorrentSource(gid: string): string | undefined {
    const p = torrentSourcePaths.get(gid)
    if (p) torrentSourcePaths.delete(gid)
    return p
  }

  function setApi(a: TaskApi) {
    api = a
    apiReady = true
    // Wire up task operations once API is available
    const ops = createTaskOperations({
      api,
      taskList,
      currentTaskGid,
      hideTaskDetail,
      fetchList,
      setTaskRemoving,
      requestMediaSelection: (task) => useTaskSelectionStore().request({ kind: 'media', gid: task.gid }),
      requestMagnetSelection: (gid) => useTaskSelectionStore().request({ kind: 'bt', gid }),
      clearSelections: (gids) => useTaskSelectionStore().forget(gids),
    })
    Object.assign(taskOps, ops)
  }

  async function changeCurrentList(list: string) {
    const scope = normalizeTaskScope(list)
    const sameList = currentList.value === scope
    currentList.value = scope
    if (!sameList) {
      clearChecked()
      const tab = currentTaskTab()
      if (taskPagination[tab].loaded) refreshCurrentTaskPageCount()
      // The list keyed by the new tab renders in this tick: give it the tab's
      // tasks from the last snapshot rather than the previous tab's (#781).
      if (apiReady) publishSnapshot()
    }
    await fetchList()
  }

  function currentTaskTab(): TaskScope {
    return currentList.value
  }

  function clampPage(page: number): number {
    return Math.max(1, Math.floor(Number.isFinite(page) ? page : 1))
  }

  function clampPageSize(size: number): number {
    return Math.min(Math.max(1, Math.floor(Number.isFinite(size) ? size : DEFAULT_TASK_PAGE_SIZE)), 100)
  }

  function maxTaskPage(tab = currentTaskTab()): number {
    return Math.max(1, Math.ceil(taskPagination[tab].total / taskPagination.pageSize))
  }

  function currentTaskPageCount(): number {
    return visibleTaskPageCount.value
  }

  function refreshCurrentTaskPageCount(tab = currentTaskTab()) {
    visibleTaskPageCount.value = maxTaskPage(tab)
  }

  function clampCurrentTaskPage() {
    const tab = currentTaskTab()
    taskPagination[tab].page = Math.min(clampPage(taskPagination[tab].page), maxTaskPage(tab))
  }

  function updateCurrentTaskTotal(total: number) {
    const tab = currentTaskTab()
    taskPagination[tab].total = Math.max(0, Math.floor(Number.isFinite(total) ? total : 0))
    taskPagination[tab].loaded = true
  }

  function setTaskPage(tab: TaskScope, page: number) {
    taskPagination[tab].page = clampPage(page)
  }

  function setCurrentTaskPage(page: number) {
    setTaskPage(currentTaskTab(), page)
  }

  function applyTaskPageSize(size: number) {
    const pageSize = clampPageSize(size)
    if (taskPagination.pageSize === pageSize) return pageSize
    taskPagination.pageSize = pageSize
    clampCurrentTaskPage()
    refreshCurrentTaskPageCount()
    return pageSize
  }

  function setTaskPageSize(size: number) {
    const pageSize = applyTaskPageSize(size)
    preferenceStore
      .updateAndSave({ taskPageSize: pageSize })
      .catch((e: unknown) => logger.error('TaskStore.setTaskPageSize', e))
  }

  watch(
    () => preferenceStore.config.taskPageSize,
    (size) => {
      applyTaskPageSize(size)
    },
  )

  function publishSnapshot() {
    const scope = currentTaskTab()
    const waiting: SelectionRequest[] = []
    const available: SelectionRequest[] = []
    const selectionPromptGids: string[] = []
    const terminalGids: string[] = []
    const liveTasks: Aria2Task[] = []
    const liveGids = new Set<string>()
    for (const task of liveSnapshot.values()) {
      if (isPendingMagnetSelectionTask(task)) {
        waiting.push({ kind: 'bt', gid: task.gid })
        available.push({ kind: 'bt', gid: task.gid })
      } else if (canSelectMedia(task)) {
        available.push({ kind: 'media', gid: task.gid })
        if (task.media?.state === 'awaiting-selection') waiting.push({ kind: 'media', gid: task.gid })
      }
      if (task.selectionPrompt) selectionPromptGids.push(task.gid)
      if (task.status === 'complete' || task.status === 'removed') terminalGids.push(task.gid)
      if (task.status !== 'removed') {
        liveTasks.push(task)
        liveGids.add(task.gid)
      }
    }
    const selection = useTaskSelectionStore()
    selection.reconcile(waiting, available, selectionPromptGids)
    selection.forget(terminalGids)

    if (historyRecords !== cachedHistoryRecords) {
      cachedHistoryRecords = historyRecords
      loadAddedAtFromRecords(historyRecords)
      cachedCompletedAtIndex = new Map(historyRecords.map((record) => [record.gid, record.completed_at ?? '']))
      cachedHistoryTasks = historyRecords.map((record) => markRaw(historyRecordToTask(record)))
    }

    const removing = new Set(removingGids.value)
    const tasks: Aria2Task[] = []
    let progressCount = 0
    let completedCount = 0
    let failedCount = 0
    const collectVisible = (candidates: Aria2Task[], skipLiveGids: boolean) => {
      for (const task of candidates) {
        if (skipLiveGids && liveGids.has(task.gid)) continue
        if (removing.has(task.gid) || checkTaskIsEd2kSearch(task)) continue
        const live = isLiveTask(task)
        if (!live && isMetadataTask(task)) continue
        tasks.push(task)
        if (live) progressCount++
        else if (task.status === 'complete') completedCount++
        else if (task.status === 'error') failedCount++
      }
    }
    collectVisible(liveTasks, false)
    if (cachedHistoryTasks.length > 0) collectVisible(cachedHistoryTasks, true)

    if (
      taskCounts.all !== tasks.length ||
      taskCounts.progress !== progressCount ||
      taskCounts.completed !== completedCount ||
      taskCounts.failed !== failedCount
    ) {
      Object.assign(taskCounts, {
        all: tasks.length,
        progress: progressCount,
        completed: completedCount,
        failed: failedCount,
      })
    }

    const data =
      scope === 'all'
        ? tasks
        : tasks.filter((task) =>
            scope === 'progress' ? isLiveTask(task) : task.status === (scope === 'failed' ? 'error' : 'complete'),
          )
    trackFirstSeen(data)
    const addedAtIndex = buildSortableAddedAtMap(data, historyRecords)
    const { field, direction } = preferenceStore.config.taskSort?.[scope] ?? DEFAULT_TASK_SORT[scope]
    if (field === 'manual') {
      applyManualOrder(data, preferenceStore.config.taskManualOrder[scope], (fresh) => {
        sortTasks(fresh, 'added-at', 'desc', addedAtIndex)
      })
    } else {
      sortTasks(data, field, direction, addedAtIndex, cachedCompletedAtIndex)
    }

    const prevByGid = new Map(taskList.value.map((task) => [task.gid, task]))
    taskList.value = data.map((task) => {
      const prev = prevByGid.get(task.gid)
      if (prev && isSameTaskSnapshot(prev, task)) return prev
      return markRaw(task)
    })
    if (checkedGids.value.length) {
      const present = new Set(data.map((task) => task.gid))
      const kept = checkedGids.value.filter((gid) => present.has(gid))
      if (kept.length !== checkedGids.value.length) checkedGids.value = kept
    }
    updateCurrentTaskTotal(data.length)
    clampCurrentTaskPage()
    refreshCurrentTaskPageCount()
    if (taskDetailVisible.value) {
      const current = tasks.find((task) => task.gid === currentTaskGid.value)
      if (current) {
        const detail = currentTaskDetail.value
        updateCurrentTaskItem(
          detail
            ? {
                ...detail,
                status: current.status,
                downloadSpeed: current.downloadSpeed,
                uploadSpeed: current.uploadSpeed,
                completedLength: current.completedLength,
                totalLength: current.totalLength,
                peers: currentTaskPeers.value,
              }
            : { ...current, peers: currentTaskPeers.value },
        )
      }
    }
  }

  function refreshHistory() {
    if (!useDatabaseStore().isReady) return
    if (historyWork) {
      historyAgain = true
      return
    }
    historyWork = (async () => {
      do {
        historyAgain = false
        try {
          historyRecords = await useHistoryStore().getRecords()
          publishSnapshot()
        } catch (error) {
          logger.warn('TaskStore.history', error)
        }
      } while (historyAgain)
    })().finally(() => {
      historyWork = undefined
    })
  }

  function refreshDetail() {
    if (detailWork || !taskDetailVisible.value || !currentTaskGid.value) return
    const gid = currentTaskGid.value
    detailWork = api
      .fetchTaskItemWithPeers({ gid })
      .then((task) => {
        if (taskDetailVisible.value && currentTaskGid.value === gid) {
          currentTaskPeers.value = task.peers ?? []
        }
      })
      .catch((error: unknown) => logger.debug('TaskStore.fetchPeers', error))
      .finally(() => {
        detailWork = undefined
      })
  }

  /** Applies a pump snapshot, pushed as `tasks:snapshot` or returned by a refresh. */
  function applyFull(payload: TaskListSnapshot, reset = false) {
    if (reset && payload.sequence === 1 && lastSequence.value !== 1) {
      lastSequence.value = null
      detailSequence = 0
    }
    if (payload.sequence !== undefined && lastSequence.value !== null && payload.sequence <= lastSequence.value) return
    lastSequence.value = payload.sequence ?? null
    useAppStore().applyStat(payload.stat)
    if (payload.sequence === undefined) {
      applySnapshot(payload.tasks.map((row) => ({ ...hydrateRow(row), listProjection: false })))
      return
    }
    liveSnapshot = new Map(payload.tasks.map((row) => [row.gid, hydrateRow(row)]))
    publishSnapshot()
  }
  function applyDelta(delta: TaskDelta) {
    if (lastSequence.value === null || delta.sequence !== lastSequence.value + 1) {
      if (lastSequence.value !== delta.sequence) void fetchList(false)
      return
    }
    lastSequence.value = delta.sequence
    useAppStore().applyStat(delta.stat)
    if (!delta.removed.length && !delta.upserts.length) return
    const map = liveSnapshot
    for (const gid of delta.removed) map.delete(gid)
    for (const row of delta.upserts) map.set(row.gid, hydrateRow(row))
    publishSnapshot()
  }
  function applyDetail({ sequence, task, peers }: TaskDetail) {
    if (
      !taskDetailVisible.value ||
      task.gid !== currentTaskGid.value ||
      sequence <= detailSequence ||
      sequence < (lastSequence.value ?? 0)
    )
      return
    detailSequence = sequence
    currentTaskDetail.value = markRaw(task)
    updateCurrentTaskItem({ ...task, peers: peers ?? task.peers ?? [] })
  }
  function applySnapshot(tasks: Aria2Task[]) {
    liveSnapshot = new Map(tasks.map((task) => [task.gid, task]))
    publishSnapshot()
    refreshDetail()
  }

  /** Concurrent calls share the current read; actions request one fresh read after it. */
  function fetchList(invalidate = true): Promise<void> {
    if (!apiReady) return Promise.resolve()
    if (invalidate) refreshHistory()
    if (refreshWork) {
      refreshAgain ||= invalidate
      return refreshWork
    }
    refreshWork = (async () => {
      do {
        refreshAgain = false
        try {
          applyFull(await api.refreshTasks())
        } catch (error) {
          logger.warn('TaskStore.fetchList', error)
        }
      } while (refreshAgain)
    })().finally(() => {
      refreshWork = undefined
    })
    return refreshWork
  }

  function toggleChecked(gid: string) {
    checkAnchor = gid
    checkedGids.value = checkedGids.value.includes(gid)
      ? checkedGids.value.filter((item) => item !== gid)
      : [...checkedGids.value, gid]
  }

  function setChecked(gid: string, checked: boolean) {
    checkAnchor = gid
    if (checked) {
      if (!checkedGids.value.includes(gid)) checkedGids.value = [...checkedGids.value, gid]
    } else {
      checkedGids.value = checkedGids.value.filter((item) => item !== gid)
    }
  }

  /** Checks every task between the last toggled one and `gid` in `order`. */
  function checkRange(gid: string, order: string[]) {
    const from = order.indexOf(checkAnchor)
    const to = order.indexOf(gid)
    if (from < 0 || to < 0) return toggleChecked(gid)
    const range = order.slice(Math.min(from, to), Math.max(from, to) + 1)
    checkedGids.value = [...new Set([...checkedGids.value, ...range])]
  }

  function checkAll(gids: string[]) {
    checkedGids.value = [...gids]
  }

  function clearChecked() {
    checkAnchor = ''
    if (checkedGids.value.length) checkedGids.value = []
  }

  function setTaskRemoving(gid: string, removing: boolean) {
    if (removing) {
      if (!removingGids.value.includes(gid)) removingGids.value = [...removingGids.value, gid]
      taskList.value = taskList.value.filter((task) => task.gid !== gid)
      updateCurrentTaskTotal(taskList.value.length)
      clampCurrentTaskPage()
      refreshCurrentTaskPageCount()
      return
    }
    removingGids.value = removingGids.value.filter((candidate) => candidate !== gid)
  }

  async function saveManualOrder(gids: string[]) {
    const preferenceStore = usePreferenceStore()
    const tab = currentTaskTab()
    const taskSort = {
      ...preferenceStore.config.taskSort,
      [tab]: {
        ...preferenceStore.config.taskSort[tab],
        field: 'manual',
      },
    }
    const taskManualOrder = {
      ...preferenceStore.config.taskManualOrder,
      [tab]: [...gids],
    }
    preferenceStore.updatePreference({ taskSort, taskManualOrder })
    await preferenceStore.updateAndSave({ taskSort, taskManualOrder })
  }

  async function saveCurrentManualOrder() {
    await saveManualOrder(createManualOrderSnapshot(taskList.value))
  }

  async function saveVisibleTaskOrder(gids: string[]) {
    const tasks = new Map(taskList.value.map((task) => [task.gid, task]))
    const reordered = gids.flatMap((gid) => {
      const task = tasks.get(gid)
      return task ? [task] : []
    })
    const moved = new Set(gids)
    const nextList = [...reordered, ...taskList.value.filter((task) => !moved.has(task.gid))]
    taskList.value = nextList
    await saveManualOrder(createManualOrderSnapshot(nextList))
  }

  async function changeCurrentSort(field: ProgressSortField | TerminalSortField | AllSortField) {
    const preferenceStore = usePreferenceStore()
    const tab = currentTaskTab()
    const taskSort = preferenceStore.config?.taskSort ?? DEFAULT_TASK_SORT
    const current = taskSort[tab]
    const direction: SortDirection =
      field === 'manual' ? 'desc' : current.field === field ? (current.direction === 'desc' ? 'asc' : 'desc') : 'desc'
    const nextTaskSort = { ...taskSort, [tab]: { field, direction } }
    const nextConfig =
      field === 'manual'
        ? {
            taskSort: nextTaskSort,
            taskManualOrder: {
              ...preferenceStore.config.taskManualOrder,
              [tab]: createManualOrderSnapshot(taskList.value),
            },
          }
        : { taskSort: nextTaskSort }

    preferenceStore.updatePreference(nextConfig)
    await fetchList()
    preferenceStore.updateAndSave(nextConfig).catch((e: unknown) => logger.error('TaskStore.changeCurrentSort', e))
  }

  async function fetchItem(gid: string) {
    const data = await api.fetchTaskItem({ gid })
    updateCurrentTaskItem(data)
  }

  function showTaskDetail(task: Aria2Task) {
    currentTaskDetail.value = null
    detailSequence = lastSequence.value ?? 0
    updateCurrentTaskItem(task)
    currentTaskGid.value = task.gid
    taskDetailVisible.value = true
    api?.setDetailedTask?.(task.gid).catch((error) => logger.debug('TaskStore.setDetailedTask', error))
  }

  async function showTaskDetailByGid(gid: string) {
    const task = await api.fetchTaskItem({ gid })
    showTaskDetail(task)
  }

  function hideTaskDetail() {
    currentTaskDetail.value = null
    if (taskDetailVisible.value) taskDetailClosing.value = true
    taskDetailVisible.value = false
    api?.setDetailedTask?.(null).catch((error) => logger.debug('TaskStore.setDetailedTask', error))
  }

  function updateCurrentTaskItem(task: Aria2Task | null) {
    currentTaskItem.value = task ? markRaw(task) : null
    if (task) {
      currentTaskFiles.value = task.files
      currentTaskPeers.value = task.peers || []
    } else {
      currentTaskFiles.value = []
      currentTaskPeers.value = []
    }
  }

  async function addUri(data: AddUriParams) {
    const gids = await api.addUri(data)
    if (gids.length) createdCount.value++
    gids.forEach((gid) => useTaskSelectionStore().register(gid, true))

    const now = new Date().toISOString()
    const historyStore = useHistoryStore()
    for (const gid of gids) {
      registerAddedAt(gid, now)
      historyStore.recordTaskBirth(gid, now).catch((e) => logger.debug('taskBirth.write', e))
    }
    await fetchList()
  }

  async function addUriAtomic(data: { uris: string[]; options: Aria2EngineOptions }) {
    const gid = await api.addUriAtomic(data)
    if (gid) createdCount.value++
    useTaskSelectionStore().register(gid, true)
    const now = new Date().toISOString()
    registerAddedAt(gid, now)
    const historyStore = useHistoryStore()
    historyStore.recordTaskBirth(gid, now).catch((e) => logger.debug('taskBirth.write', e))
    await fetchList()
    return gid
  }

  /**
   * Adds a magnet URI as a normal download. The returned GID owns the complete
   * metadata, file-selection, download, and seeding lifecycle.
   *
   * aria2 either continues with every file or pauses for selection according
   * to the application-owned magnet selection policy.
   */
  async function addMagnetUri(data: { uri: string; requestId?: string; options: Aria2EngineOptions }): Promise<string> {
    const gids = await api.addUri({
      uris: [data.uri],
      outs: [],
      options: data.options,
      ...(data.requestId ? { contexts: { [data.uri]: { requestId: data.requestId } } } : {}),
    })
    const gid = gids[0]
    if (gid) createdCount.value++

    // Register birth timestamp
    const now = new Date().toISOString()
    registerAddedAt(gid, now)
    const historyStore = useHistoryStore()
    historyStore.recordTaskBirth(gid, now).catch((e) => logger.debug('taskBirth.write', e))

    await fetchList()
    return gid
  }

  /** Fetch a single task's full status. */
  async function fetchTaskStatus(gid: string): Promise<Aria2Task> {
    return api.fetchTaskItem({ gid })
  }

  /** Retrieves the file list for a download task. */
  async function getFiles(gid: string): Promise<Aria2File[]> {
    return api.getFiles({ gid })
  }

  async function addTorrent(data: { torrent: string; options: Aria2EngineOptions; requestId?: string }) {
    const gid = await api.addTorrent(data)
    if (gid) createdCount.value++
    const now = new Date().toISOString()
    registerAddedAt(gid, now)
    const historyStore = useHistoryStore()
    historyStore.recordTaskBirth(gid, now).catch((e) => logger.debug('taskBirth.write', e))
    await fetchList()
    return gid
  }

  async function getTaskOption(gid: string) {
    return api.getOption({ gid })
  }

  async function changeTaskOption(payload: { gid: string; options: Aria2EngineOptions }) {
    return api.changeOption(payload)
  }

  // Task CRUD operations are delegated to the taskOperations module.
  // The ops object is populated when setApi() is called.
  const taskOps = {} as ReturnType<typeof createTaskOperations>

  function resubmitTerminalTask(task: Aria2Task, mode: TaskResubmissionMode, source?: string): Promise<void> {
    const existing = resubmissionPromises.get(task.gid)
    if (existing) return existing

    const historyStore = useHistoryStore()
    resubmittingGids.value = [...resubmittingGids.value, task.gid]
    const operation = (
      task.media && mode === 'retry'
        ? api.retryMedia(task.gid).then((gid) => [gid])
        : resubmitTask(task, mode, api, historyStore, source)
    )
      .then(async (gids) => {
        if (task.media) gids.forEach((gid) => useTaskSelectionStore().register(gid, true))
        const replacement = gids[0]
        if (!replacement) return
        const addedAt = getAddedAt(task.gid) ?? new Date().toISOString()
        registerAddedAt(replacement, addedAt)
        historyStore.recordTaskBirth(replacement, addedAt).catch((error) => logger.warn('taskBirth.replace', error))
        const order = preferenceStore.config.taskManualOrder
        if (!TASK_SCOPES.some((scope) => order[scope].includes(task.gid))) return
        await preferenceStore
          .updateAndSave({
            taskManualOrder: {
              all: order.all.map((gid) => (gid === task.gid ? replacement : gid)),
              progress: order.progress.map((gid) => (gid === task.gid ? replacement : gid)),
              failed: order.failed.map((gid) => (gid === task.gid ? replacement : gid)),
              completed: order.completed.map((gid) => (gid === task.gid ? replacement : gid)),
            },
          })
          .catch((error) => logger.warn('TaskStore.replaceManualOrder', error))
      })
      .then(async () => {
        await api.saveSession()
      })
      .finally(async () => {
        resubmissionPromises.delete(task.gid)
        resubmittingGids.value = resubmittingGids.value.filter((gid) => gid !== task.gid)
        await fetchList()
      })
    resubmissionPromises.set(task.gid, operation)
    return operation
  }

  return {
    currentList,
    taskCounts,
    isCurrentListEmpty,
    taskDetailVisible,
    taskDetailClosing,
    currentTaskGid,
    enabledFetchPeers,
    currentTaskItem,
    currentTaskFiles,
    currentTaskPeers,
    taskList,
    removingGids,
    resubmittingGids,
    resubmittingGidSet,
    checkedGids,
    checkedGidSet,
    selectionMode,
    toggleChecked,
    setChecked,
    checkRange,
    checkAll,
    clearChecked,
    taskPagination,
    currentTaskPageCount,
    setApi,
    changeCurrentList,
    fetchList,
    applySnapshot,
    applyFull,
    applyDelta,
    applyDetail,
    currentTaskDetail,
    lastSequence,
    createdCount,
    saveManualOrder,
    saveCurrentManualOrder,
    saveVisibleTaskOrder,
    setTaskPage,
    setCurrentTaskPage,
    setTaskPageSize,
    clampCurrentTaskPage,
    changeCurrentSort,
    fetchItem,
    showTaskDetail,
    showTaskDetailByGid,
    hideTaskDetail,
    updateCurrentTaskItem,
    addUri,
    addUriAtomic,
    addTorrent,
    addMagnetUri,
    getFiles,
    fetchTaskStatus,
    getTaskOption,
    changeTaskOption,
    removeTask: (task: Aria2Task, options?: import('@shared/types').TaskDeletionOptions) =>
      taskOps.removeTask(task, options),
    pauseTask: (task: Aria2Task) => taskOps.pauseTask(task),
    finishSharing: (task: Aria2Task) => taskOps.finishSharing(task),
    finishSharingTasks: (gids: string[]) => taskOps.finishSharingTasks(gids),
    resumeTask: (task: Aria2Task) => taskOps.resumeTask(task),
    pauseAllTask: () => taskOps.pauseAllTask(),
    resumeAllTask: () => taskOps.resumeAllTask(),
    pauseTasks: (tasks: Aria2Task[]) => taskOps.pauseTasks(tasks),
    resumeTasks: (tasks: Aria2Task[]) => taskOps.resumeTasks(tasks),
    toggleTask: (task: Aria2Task) => taskOps.toggleTask(task),
    removeTaskRecord: (task: Aria2Task) => taskOps.removeTaskRecord(task),
    purgeTaskRecord: () => taskOps.purgeTaskRecord(),
    saveSession: () => taskOps.saveSession(),
    batchRemoveTask: (gids: string[], options?: import('@shared/types').TaskDeletionOptions) =>
      taskOps.batchRemoveTask(gids, options),
    retryTask: (task: Aria2Task, source?: string) => resubmitTerminalTask(task, 'retry', source),
    redownloadTask: (task: Aria2Task) => resubmitTerminalTask(task, 'redownload'),

    registerTorrentSource,
    consumeTorrentSource,
    hasActiveTasks: () => taskOps.hasActiveTasks(),
    hasPausedTasks: () => taskOps.hasPausedTasks(),
  }
})
