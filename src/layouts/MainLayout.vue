<script setup lang="ts">
/** @fileoverview Main application layout with application shell and IPC event handling. */
import { computed, defineAsyncComponent, ref, nextTick, watch } from 'vue'
import { useMediaQuery } from '@vueuse/core'
import { useRoute, useRouter } from 'vue-router'
import { onMounted, onUnmounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '@/stores/app'
import { useEngineStore } from '@/stores/engine'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { listen } from '@tauri-apps/api/event'
import { logger } from '@shared/logger'
import { isMetadataTask } from '@/composables/useTaskLifecycle'
import { resolveTaskFilePath, requestFileRecheck } from '@/composables/useTaskPaths'
import { handleTaskComplete, handleP2pDownloadComplete, handleTaskError } from '@/composables/useTaskNotifyHandlers'
import { verifyCompletedDownload } from '@/composables/useChecksumAutoVerify'
import { shouldDeleteTorrent, trashTorrentFile } from '@/composables/useDownloadCleanup'
import { getTaskName, resolveOpenTarget, checkTaskIsSharing, getTaskSharingKind } from '@shared/utils'
import type { TaskSharingKind } from '@shared/utils/task'
import type {
  Aria2Task,
  BatchItem,
  ExternalDownloadInput,
  FloatWindowMode,
  TaskListSnapshot,
  TaskDelta,
  TaskDetail,
  TauriUpdate,
} from '@shared/types'
import { ARIA2_ERROR_CODES } from '@shared/aria2ErrorCodes'
import { FLOAT_WINDOW_MODE_LABELS } from '@shared/constants'
import { useHistoryStore } from '@/stores/history'
import { useDatabaseStore } from '@/stores/database'
import { useDatabaseReset } from '@/composables/useDatabaseReset'
import aria2Api from '@/api/aria2'
import { usePlatform } from '@/composables/usePlatform'
import { useEscapeKey } from '@/composables/useEscapeKey'
import { painted } from '@/composables/useWindowReveal'
import { throttledResizeHandler, cancelPendingResize } from '@/layouts/resizeThrottle'
import AppSidebar from '@/components/layout/AppSidebar.vue'
import { providePreferenceActions } from '@/composables/usePreferenceActions'
import { useNavigationVisibility } from '@/composables/useNavigationVisibility'
import { useExtensionPanel } from '@/composables/useExtensionPanel'
import {
  readAndroidFloatOrbEnabled,
  readAndroidFloatOrbOverlayStatus,
  setAndroidAppIcon,
  syncAndroidEngineCredentials,
  syncAndroidNotificationMode,
} from '@/composables/useAndroidNative'
import TaskActions from '@/components/task/TaskActions.vue'
import { useTaskDestinations } from '@/components/layout/navigation'
import Speedometer from '@/components/layout/Speedometer.vue'
import PairRequestDialog from '@/components/lan/PairRequestDialog.vue'
import TaskSelectionHost from '@/components/task/TaskSelectionHost.vue'
import type UpdateDialogComponent from '@/components/preference/UpdateDialog.vue'

const KeepAwakeOverlay = defineAsyncComponent(() => import('@/components/layout/KeepAwakeOverlay.vue'))
const WindowControls = defineAsyncComponent(() => import('@/components/layout/WindowControls.vue'))
const EngineRecoveryDialog = defineAsyncComponent(() => import('@/components/layout/EngineRecoveryDialog.vue'))
const AboutPanel = defineAsyncComponent(() => import('@/components/about/AboutPanel.vue'))
const ExtensionPanel = defineAsyncComponent(() => import('@/components/extension/ExtensionPanel.vue'))
const TrashPanel = defineAsyncComponent(() => import('@/components/trash/TrashPanel.vue'))
const TorrentDropOverlay = defineAsyncComponent(() => import('@/components/task/TorrentDropOverlay.vue'))
const UpdateDialog = defineAsyncComponent(() => import('@/components/preference/UpdateDialog.vue'))
const AddTask = defineAsyncComponent(() => import('@/components/task/AddTask.vue'))
const AndroidPermissionWelcome = defineAsyncComponent(
  () => import('@/components/onboarding/AndroidPermissionWelcome.vue'),
)
const DesktopWelcome = defineAsyncComponent(() => import('@/components/onboarding/DesktopWelcome.vue'))
const WhatsNewDialog = defineAsyncComponent(() => import('@/components/whatsNew/WhatsNewDialog.vue'))
import { getVersion } from '@tauri-apps/api/app'
import { markWhatsNewSeen, readWhatsNewSeen } from '@shared/whatsNew'
import { useTaskStore } from '@/stores/task'
import { useWebDavStore, type TaskWebDavUpload } from '@/stores/webdav'
import { usePreferenceStore } from '@/stores/preference'
import { useAppMessage } from '@/composables/useAppMessage'
import { NModal, NButton, NCheckbox, NProgress, useDialog, useDialogReactiveList } from 'naive-ui'

import { useAppEvents } from '@/composables/useAppEvents'
import { useFloatWindowRelaunch } from '@/composables/useFloatWindowRelaunch'
import { loadAddedAtFromRecords } from '@/composables/useTaskOrder'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const appStore = useAppStore()
const engineStore = useEngineStore()
const taskStore = useTaskStore()
const webdavStore = useWebDavStore()
const preferenceStore = usePreferenceStore()

watch(
  () => [preferenceStore.config.rpcListenPort, preferenceStore.config.rpcSecret] as const,
  ([port, secret]) => {
    if (isAndroid.value) syncAndroidEngineCredentials(port, secret)
  },
)

watch(
  () => preferenceStore.config.notificationKeepAlive,
  (keepAlive) => {
    if (isAndroid.value) syncAndroidNotificationMode(keepAlive)
  },
)

declare global {
  interface Window {
    __rayloadHandleBack?: () => boolean
    __rayloadDismissSpeedometerPanel?: () => boolean
  }
}

const dialogs = useDialogReactiveList()
const selectionHost = ref<InstanceType<typeof TaskSelectionHost> | null>(null)
const addTaskTransition = ref(false)
function handleAndroidBack(): boolean {
  const dialog = dialogs.value[dialogs.value.length - 1]
  if (dialog) {
    if (!dialog.loading && dialog.closeOnEsc !== false) {
      dialog.onEsc?.()
      dialog.destroy()
    }
    return true
  }
  if (selectionHost.value?.handleBack()) return true
  if (whatsNewVisible.value) {
    whatsNewVisible.value = false
    markWhatsNewSeen(whatsNewVersion.value)
    return true
  }
  if (appStore.keepAwakeVisible) {
    appStore.hideKeepAwake()
    return true
  }
  if (window.__rayloadDismissSpeedometerPanel?.()) return true
  if (showAbout.value) {
    showAbout.value = false
    return true
  }
  if (showExtensions.value) {
    showExtensions.value = false
    return true
  }
  if (showTrash.value) {
    showTrash.value = false
    return true
  }
  if (appStore.addTaskVisible) {
    appStore.hideAddTaskDialog()
    return true
  }
  if (taskStore.taskDetailVisible) {
    taskStore.hideTaskDetail()
    return true
  }
  if (showExitDialog.value) {
    handleExitCancel()
    return true
  }
  if (taskStore.selectionMode) {
    taskStore.clearChecked()
    return true
  }
  const status = String(route.params.status || 'all')
  const isHome = route.name === 'task' && status === 'all'
  if (!isHome) {
    router.back()
    return true
  }
  return false
}

function onAndroidBackHome(): void {
  message.info(t('app.press-back-again'))
}

function showDownloadsAfterSubmit() {
  if (preferenceStore.config.newTaskShowDownloading !== false) router.push({ path: '/task/all' }).catch(() => {})
}

interface MobileAddWindowInputs {
  inputs?: ExternalDownloadInput[]
  links?: string[]
  items?: BatchItem[]
  manual?: boolean
}

async function receiveMobileAddWindow(batch: MobileAddWindowInputs) {
  if (batch.manual) appStore.showAddTaskDialog()
  if (batch.items?.length) appStore.enqueueForwardedItems(batch.items)
  if (batch.links?.length) appStore.handleDeepLinkUrls(batch.links)
  if (batch.inputs?.length) await appStore.handleExternalInputs(batch.inputs)
}

function closeMobileAddTask() {
  appStore.hideAddTaskDialog()
}

function handleMobileAddSubmitted() {
  appStore.hideAddTaskDialog()
  showDownloadsAfterSubmit()
}
import { useOrbGuide } from '@/composables/useOrbGuide'
const guide = useOrbGuide()
const navDialog = useDialog()
const message = useAppMessage()
const database = useDatabaseStore()
const { showDatabaseReset } = useDatabaseReset()
watch(
  () => database.phase,
  (phase) => {
    if (phase === 'failed' && !database.notified) {
      database.notified = true
      showDatabaseReset(true)
    }
  },
  { immediate: true, flush: 'post' },
)
const isTaskPage = computed(() => route.path.startsWith('/task'))
const isPreferencePage = computed(() => route.matched.some((record) => record.name === 'preference'))
const isStatisticsPage = computed(() => route.name === 'statistics')
const isWebTransferPage = computed(() => route.name === 'web-transfer')
const isAiDownloadPage = computed(() => route.name === 'ai-download')
const isPluginsPage = computed(() => route.name === 'plugins')
providePreferenceActions()
const taskScope = computed(() => {
  const status = route.params.status
  return status === 'progress' || status === 'failed' || status === 'completed' ? status : 'all'
})

const { platform: currentPlatform, isMac, isLinux, isAndroid } = usePlatform()

// Android shows the native overlay capsule instead of the in-app Speedometer.
// Hide the Vue capsule only while the overlay is actually enabled and granted
// so the user always has one speed control, never two.
const androidOverlayActive = ref(false)

function refreshAndroidOverlayActive(): void {
  androidOverlayActive.value =
    isAndroid.value && readAndroidFloatOrbEnabled() && readAndroidFloatOrbOverlayStatus() === 'granted'
}
const SIDEBAR_COLLAPSED_KEY = 'rayload.sidebar.collapsed.v1'
const narrowNavigation = useMediaQuery('(max-width: 768px)')
const compactNavigation = computed(() => isAndroid.value || narrowNavigation.value)
const sidebarCollapsed = ref(false)
try {
  sidebarCollapsed.value = window.localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === '1'
} catch {
  sidebarCollapsed.value = false
}
function toggleSidebarCollapsed(): void {
  sidebarCollapsed.value = !sidebarCollapsed.value
  try {
    window.localStorage.setItem(SIDEBAR_COLLAPSED_KEY, sidebarCollapsed.value ? '1' : '0')
  } catch {
    // Ignore storage errors.
  }
}
const mobileModalOpen = computed(() => isAndroid.value && appStore.addTaskVisible)
const taskDestinations = useTaskDestinations()
const { isItemVisible, visibleItems } = useNavigationVisibility()
const pageTitle = computed(() => {
  if (isTaskPage.value && taskStore.selectionMode) {
    return t('task.selected-count', { count: taskStore.checkedGids.length })
  }
  if (isTaskPage.value)
    return (
      taskDestinations.value.find((item) => item.key === (route.params.status || 'all'))?.label ?? t('task.scope-all')
    )
  if (isStatisticsPage.value) return t('navigation.statistics')
  if (isWebTransferPage.value) return t('navigation.web-transfer')
  if (isAiDownloadPage.value) return t('navigation.ai-download')
  if (isPluginsPage.value) return t('navigation.plugins')
  return t('navigation.settings')
})
const showAbout = ref(false)
const showTrash = ref(false)
const { extensionPanelVisible: showExtensions, closeExtensionPanel } = useExtensionPanel()
const aboutMounted = ref(false)
const extensionsMounted = ref(false)
const trashMounted = ref(false)
const whatsNewMounted = ref(false)
const addTaskMounted = ref(false)
const keepAwakeMounted = ref(false)
const engineRecoveryMounted = ref(false)
const shouldMountOnboarding = computed(() => {
  if (!isAndroid.value) return false
  try {
    return window.localStorage.getItem('rayload-onboarding-v3') !== 'complete'
  } catch {
    return false
  }
})
const shouldMountDesktopOnboarding = computed(() => {
  if (isAndroid.value) return false
  try {
    return window.localStorage.getItem('rayload-desktop-onboarding-v1') !== 'complete'
  } catch {
    return false
  }
})
watch(showAbout, (open) => {
  if (open) aboutMounted.value = true
})
watch(
  showExtensions,
  (open) => {
    if (open) extensionsMounted.value = true
  },
  { immediate: true },
)
watch(showTrash, (open) => {
  if (open) trashMounted.value = true
})
watch(
  () => appStore.addTaskVisible,
  (open) => {
    if (open) addTaskMounted.value = true
    else if (isAndroid.value && addTaskMounted.value) addTaskTransition.value = true
  },
  { immediate: true },
)
watch(
  () => appStore.keepAwakeVisible,
  (open) => {
    if (open) keepAwakeMounted.value = true
  },
  { immediate: true },
)
watch(
  () => engineStore.showStatusDialog || engineStore.snapshot.phase === 'failed',
  (active) => {
    if (active) engineRecoveryMounted.value = true
  },
  { immediate: true },
)
function openAbout() {
  showAbout.value = true
}

function isTaskDestinationVisible(status: string): boolean {
  switch (status) {
    case 'progress':
      return isItemVisible('progress')
    case 'failed':
      return isItemVisible('failed')
    case 'completed':
      return isItemVisible('completed')
    default:
      return isItemVisible('all')
  }
}

watch(
  [compactNavigation, visibleItems, () => route.fullPath],
  () => {
    if (!compactNavigation.value) return
    if (route.name === 'task' && !isTaskDestinationVisible(String(route.params.status || 'all'))) {
      void router.replace({ name: 'task', params: { status: 'all' } })
    }
    if (!isItemVisible('trash')) showTrash.value = false
    if (!isItemVisible('about')) showAbout.value = false
  },
  { immediate: true, flush: 'post' },
)

const showExitDialog = ref(false)
const isExiting = ref(false)

// Overlays live in a teleported layer outside the grid shell. Publish the
// measured header bottom so dialogs can open below the title bar line instead
// of covering it.
let headerOffsetObserver: ResizeObserver | null = null
let headerOffsetFrame = 0

function syncHeaderOffset() {
  headerOffsetFrame = 0
  const header = document.querySelector<HTMLElement>('.page-header')
  if (!header) return
  const bottom = Math.round(header.getBoundingClientRect().bottom)
  document.documentElement.style.setProperty('--app-header-bottom', `${bottom}px`)
}

function scheduleHeaderOffsetSync() {
  if (headerOffsetFrame !== 0) return
  headerOffsetFrame = requestAnimationFrame(syncHeaderOffset)
}
const rememberChoice = ref(false)
const pendingTrayHide = ref(false)
const isMaximized = ref(false)
// Window managers that force server-side decorations draw their own buttons (#533).
const systemTitleBar = computed(() => isLinux.value && preferenceStore.config.systemTitleBar)
watch(
  systemTitleBar,
  (enabled, previous) => {
    if (!isLinux.value || (previous === undefined && !enabled)) return
    getCurrentWindow()
      .setDecorations(enabled)
      .catch((error: unknown) => logger.debug('MainLayout.setDecorations', error))
  },
  { immediate: true },
)

// Esc puts the window away like its close button would, without quitting (#569).
useEscapeKey(
  () => {
    const appWindow = getCurrentWindow()
    void (preferenceStore.config.minimizeToTrayOnClose ? appWindow.close() : appWindow.minimize())
  },
  { when: () => taskStore.checkedGids.length === 0 && !showExitDialog.value },
)
// ── Auto-shutdown countdown state ──────────────────────────────────
const showShutdownCountdown = ref(false)
const shutdownCountdown = ref(60)
let shutdownTimer: ReturnType<typeof setInterval> | null = null
let unlistenPowerCountdown: (() => void) | null = null

const updateDialogRef = ref<InstanceType<typeof UpdateDialogComponent> | null>(null)
const updateDialogMounted = ref(false)
const queuedUpdate = ref<TauriUpdate | null>(null)
const queuedUpdateOpen = ref(false)

let unlistenDragDrop: (() => void) | null = null
let unlistenMenuEvent: (() => void) | null = null
let unlistenCloseRequested: (() => void) | null = null
let unlistenDeepLink: (() => void) | null = null
let unlistenSingleInstance: (() => void) | null = null
let unlistenTrayMenu: (() => void) | null = null
let unlistenResize: (() => void) | null = null
let unlistenExitDialog: (() => void) | null = null
let unlistenAddWindowSubmit: (() => void) | null = null
let unlistenMobileAddWindow: (() => void) | null = null
let unlistenFloatMode: (() => void) | null = null
const offerFloatWindowRelaunch = useFloatWindowRelaunch()
let unlistenSnapshot: (() => void) | null = null
let unlistenTaskMonitor: Array<() => void> = []
let unlistenFocusRecheck: (() => void) | null = null

// ── Notification action helpers (reuse existing IPC commands) ────────

/**
 * Reveal the downloaded file in the system file manager.
 *
 * Reuses the same IPC commands as TaskItem's "Show in Folder" context menu:
 *   - `check_path_exists` to guard against deleted files
 *   - `show_item_in_dir` to invoke the platform-native file reveal
 */
async function showInFolderFromNotification(task: Aria2Task) {
  const { invoke } = await import('@tauri-apps/api/core')

  // Resolve correct path — archived location takes priority over aria2 original
  const filePath = resolveTaskFilePath(task)

  if (!filePath) return
  try {
    const fileExists = await invoke<boolean>('check_path_exists', { path: filePath })
    if (fileExists) {
      await invoke('show_item_in_dir', { path: filePath })
      message.success(t('task.open-folder-success'))
      return
    }
    // Fallback: file missing but BT folder or download dir may still exist
    const fallback = await resolveOpenTarget(task)
    if (fallback) {
      const fallbackExists = await invoke<boolean>('check_path_exists', { path: fallback })
      if (fallbackExists) {
        await invoke('show_item_in_dir', { path: fallback })
        message.success(t('task.open-folder-success'))
        return
      }
    }
    message.warning(t('task.file-not-exist'))
    requestFileRecheck()
  } catch (e) {
    logger.warn('Notification.showInFolder', e)
    message.warning(t('task.file-not-exist'))
    requestFileRecheck()
  }
}

const { setupListeners } = useAppEvents({
  t,
  appStore,
  taskStore,
  preferenceStore,
  message,
  navDialog,
  handleExitConfirm,
  onAbout: () => {
    showAbout.value = true
  },
})

// ── Engine snapshots ─────────────────────────────────────────────────
// Full lists bootstrap the stream. Normal ticks carry changes and global
// statistics, with the selected task on a separate detail channel.

async function startSnapshotListener() {
  stopSnapshotListener()
  void webdavStore.loadTargets().catch(() => {})
  void webdavStore.loadUploads().catch(() => {})
  const offDelta = await listen<TaskDelta>('tasks:delta', ({ payload }) => taskStore.applyDelta(payload))
  const offDetail = await listen<TaskDetail>('task:detail', ({ payload }) => taskStore.applyDetail(payload))
  const offFull = await listen<TaskListSnapshot>('tasks:snapshot', ({ payload }) => taskStore.applyFull(payload, true))
  const offWebDav = await listen<TaskWebDavUpload>('webdav:upload-updated', ({ payload }) =>
    webdavStore.applyUploadUpdate(payload),
  )
  unlistenSnapshot = () => {
    offDelta()
    offDetail()
    offFull()
    offWebDav()
  }
}

function stopSnapshotListener() {
  unlistenSnapshot?.()
  unlistenSnapshot = null
}

watch(
  () => engineStore.isReady,
  (ready) => {
    if (ready) void taskStore.fetchList()
  },
  { immediate: true },
)

/**
 * Handle the maximize-toggled event from WindowControls.
 * Query isMaximized() after a delay to let the native animation settle.
 * This is safe on all platforms — the bug only triggers inside onResized.
 */
async function onMaximizeToggled() {
  setTimeout(async () => {
    const appWindow = getCurrentWindow()
    isMaximized.value = await appWindow.isMaximized()
  }, 300)
}

watch(updateDialogRef, (dialog) => {
  if (!dialog) return
  if (queuedUpdate.value) {
    const update = queuedUpdate.value
    queuedUpdate.value = null
    dialog.present(update)
  }
  if (queuedUpdateOpen.value) {
    queuedUpdateOpen.value = false
    dialog.open()
  }
})

watch(
  () => appStore.pendingUpdate,
  (update) => {
    if (update) {
      updateDialogMounted.value = true
      if (updateDialogRef.value) {
        nextTick(() => updateDialogRef.value?.present(update))
      } else {
        queuedUpdate.value = update
      }
      appStore.pendingUpdate = null
    }
  },
)

watch(
  () => appStore.updateCheckRequestId,
  (requestId) => {
    if (requestId > 0) {
      updateDialogMounted.value = true
      if (updateDialogRef.value) {
        nextTick(() => updateDialogRef.value?.open())
      } else {
        queuedUpdateOpen.value = true
      }
    }
  },
)

/** Saves the button the user chose as what closing does from now on. */
async function rememberCloseAction(action: 'tray' | 'quit') {
  if (!rememberChoice.value) return
  preferenceStore.config.minimizeToTrayOnClose = action === 'tray'
  preferenceStore.config.quitOnClose = action === 'quit'
  await preferenceStore.savePreference()
}

/** Closing the main window asks first, unless the user chose to quit directly. */
function requestClose() {
  if (isExiting.value) return
  if (preferenceStore.config.quitOnClose) void quitApp()
  else showExitDialog.value = true
}

async function handleExitConfirm() {
  await rememberCloseAction('quit')
  await quitApp()
}

async function quitApp() {
  isExiting.value = true
  showExitDialog.value = false
  rememberChoice.value = false

  // Hide the window and let the OS play its native close animation
  // (DWM fade on Windows, AppKit transition on macOS, compositor
  // effect on Linux).  No custom CSS or alpha animation needed.
  const appWindow = getCurrentWindow()
  await appWindow.hide()

  // exit(0) sends an IPC call to Rust — if we destroy() first,
  // the webview is gone and the IPC silently fails.
  const { exit } = await import('@tauri-apps/plugin-process')
  await exit(0)
}

async function handleMinimizeToTray() {
  await rememberCloseAction('tray')
  // Defer window hide until NModal exit animation completes.
  // If we hide immediately, the GPU compositor caches the frame with
  // the dialog still visible, causing a flash when the window re-shows.
  pendingTrayHide.value = true
  showExitDialog.value = false
  rememberChoice.value = false
}

async function onExitDialogAfterLeave() {
  if (pendingTrayHide.value) {
    pendingTrayHide.value = false
    const appWindow = getCurrentWindow()

    // Signal Rust to hide the Dock icon if the user opted in.
    // The Rust command reads the preference from the persistent store.
    const { invoke } = await import('@tauri-apps/api/core')
    await invoke('set_dock_visible', { visible: false })

    await appWindow.hide()
  }
}

function handleExitCancel() {
  showExitDialog.value = false
  rememberChoice.value = false
}

// ── Auto-shutdown countdown ─────────────────────────────────────────

function startShutdownCountdown() {
  if (showShutdownCountdown.value) return
  shutdownCountdown.value = 60
  showShutdownCountdown.value = true

  // Bring window to front so the user sees the countdown
  const countdownWindow = getCurrentWindow()
  countdownWindow.unminimize().catch(() => {})
  countdownWindow.show().catch(() => {})
  countdownWindow.setFocus().catch(() => {})

  shutdownTimer = setInterval(async () => {
    shutdownCountdown.value--
    if (shutdownCountdown.value <= 0) {
      dismissCountdown()
      try {
        const { invoke } = await import('@tauri-apps/api/core')
        await invoke('system_shutdown')
      } catch (e) {
        logger.error('Power.shutdown', e)
        message.error(t('app.shutdown-failed'))
      }
    }
  }, 1000)
}

/** Shared countdown teardown — stops timer and hides dialog. */
function dismissCountdown() {
  showShutdownCountdown.value = false
  if (shutdownTimer) {
    clearInterval(shutdownTimer)
    shutdownTimer = null
  }
  // Signal Rust safety-net to skip this shutdown cycle.
  import('@tauri-apps/api/core').then(({ invoke }) =>
    invoke('cancel_shutdown').catch((e: unknown) => logger.debug('Power.cancel', String(e))),
  )
}

/** "Disable Auto-Shutdown" button — turns off the preference permanently. */
function disableShutdownAndCancel() {
  dismissCountdown()
  preferenceStore.updateAndSave({ shutdownWhenComplete: false })
}

/** "Skip This Time" button — cancels only the current countdown. */
function skipShutdownOnce() {
  dismissCountdown()
}

/**
 * Event-driven shutdown condition check.
 *
 * Called from lifecycle callbacks instead
 * of a stat watcher. Queries aria2 directly for real-time task state,
 * bypassing the stale taskStore.taskList and the unreliable
 * appStore.stat.numActive (which counts seeders as active).
 */
async function checkShutdownCondition() {
  if (!preferenceStore.config.shutdownWhenComplete) return
  if (showShutdownCountdown.value) return

  try {
    const activeWebDavUploads = Object.values(webdavStore.uploadsByGid).some(
      (u) => u.state === 'downloading' || u.state === 'staged' || u.state === 'uploading' || u.state === 'verifying',
    )
    if (activeWebDavUploads) return

    const activeTasks = await aria2Api.fetchTaskList({ type: 'active' })
    const activeDownloads = activeTasks.filter((t) => !checkTaskIsSharing(t))
    if (activeDownloads.length > 0) return

    const waitingTasks = await aria2Api.fetchTaskList({ type: 'waiting' })
    if (waitingTasks.length > 0) return

    startShutdownCountdown()
  } catch (e) {
    logger.debug('Power.checkCondition', e)
  }
}

onMounted(async () => {
  document.documentElement.classList.add('rayload-main-window')
  const header = document.querySelector<HTMLElement>('.page-header')
  if (header && typeof ResizeObserver !== 'undefined') {
    headerOffsetObserver = new ResizeObserver(scheduleHeaderOffsetSync)
    headerOffsetObserver.observe(header)
  }
  window.addEventListener('resize', scheduleHeaderOffsetSync)
  scheduleHeaderOffsetSync()

  if (isAndroid.value) {
    setAndroidAppIcon(preferenceStore.config.androidAppIcon)
    syncAndroidEngineCredentials(preferenceStore.config.rpcListenPort, preferenceStore.config.rpcSecret)
    syncAndroidNotificationMode(preferenceStore.config.notificationKeepAlive)
    window.__rayloadHandleBack = handleAndroidBack
    window.addEventListener('rayload-back-home', onAndroidBackHome)
  }

  // Registered on every platform so a late platform probe still hides the
  // in-app capsule once the native overlay becomes active.
  refreshAndroidOverlayActive()
  if (isAndroid.value) {
    guide.resume()
    window.addEventListener('rayload-permission-state-changed', guide.resume)
    window.addEventListener('focus', guide.resume)
    document.addEventListener('visibilitychange', guide.resume)
  }
  window.addEventListener('rayload-float-orb-changed', refreshAndroidOverlayActive)
  window.addEventListener('rayload-permission-state-changed', refreshAndroidOverlayActive)
  document.addEventListener('visibilitychange', refreshAndroidOverlayActive)

  // Platform is initialised by usePlatform() singleton — no per-component call needed.

  // Show the main window now that the frontend has mounted and the
  // webview has renderable content.  This prevents the transparent-frame
  // flash on Windows where DWM renders a native shadow before WebView2
  // finishes initializing.  Follows Tauri official recommendation:
  // visible:false in config → show() from frontend when content is ready.
  //
  // Skip show when the app was launched by OS autostart AND the user has
  // opted into "minimize to tray on autostart" — the window stays hidden.
  //
  // Architecture (two-layer defense-in-depth):
  //   1. PRIMARY: Rust setup_app() force-hides the window synchronously
  //      before the frontend mounts (see lib.rs autostart silent-mode guard).
  //   2. SECONDARY: This frontend check acts as a safety net.  If the
  //      --autostart flag was lost (auto-launch crate #771) or if a
  //      window-state plugin update re-introduces VISIBLE restoration,
  //      this code detects and corrects the state.
  //
  // NOTE: The Rust backend logs the same detection at INFO level in
  // setup_app().  Both logs together provide a full diagnostic trace for
  // autostart bugs (e.g. --autostart flag missing on Windows cold boot).

  {
    const { invoke } = await import('@tauri-apps/api/core')
    const isAutostart: boolean = await invoke('is_autostart_launch')
    const silentPendingDeepLinks = await invoke<boolean>('peek_pending_deep_links_silent')
    const silentPendingExternalInputs = await invoke<boolean>('peek_pending_external_inputs_silent')
    // Read autoHideWindow directly from the same Tauri persistent store
    // used by the Rust setup() guard. This keeps the frontend safety net
    // aligned with the native cold-start decision, including WebView
    // recreation in lightweight mode.
    const { load } = await import('@tauri-apps/plugin-store')
    const tauriStore = await load('config.json')
    const prefs = await tauriStore.get<Record<string, unknown>>('preferences')
    const autoHide = !!(prefs?.autoHideWindow ?? false)
    const silentExternalInput = silentPendingDeepLinks || silentPendingExternalInputs
    const shouldHide = (isAutostart && autoHide) || silentExternalInput
    logger.info(
      'MainLayout.windowVisibility',
      `autostart=${isAutostart} autoHide=${autoHide} silentDeepLinks=${silentPendingDeepLinks} silentExternalInputs=${silentPendingExternalInputs} -> shouldHide=${shouldHide}`,
    )
    if (!shouldHide) {
      const appWindow = getCurrentWindow()
      // The window is transparent: show it once the layout has painted, not before.
      await painted()
      await appWindow.show()
      await appWindow.setFocus()
    } else {
      // Defense-in-depth: if the window is somehow visible despite the
      // Rust-layer guard (e.g. --autostart flag lost, window-state race),
      // force-hide it now.  Log a warning so the root cause can be
      // investigated from user-submitted logs.
      const appWindow = getCurrentWindow()
      const visible = await appWindow.isVisible()
      if (visible) {
        logger.warn(
          'MainLayout.windowVisibility',
          'window unexpectedly visible during autostart silent mode — forcing hide',
        )
        await appWindow.hide()
      }
    }
    // Android owns the add task form inside the main page.
    if (!isAndroid.value) {
      invoke('add_window_prepare').catch((error: unknown) => logger.debug('MainLayout.addWindowPrepare', error))
    }
  }

  await startSnapshotListener()

  // ── Auto-shutdown event from Rust monitor (lightweight mode fallback) ──
  unlistenPowerCountdown = await listen('power:countdown', () => {
    startShutdownCountdown()
  })

  // ── Task lifecycle reactions (driven by native Aria2 Next events) ─
  // Rust persists lifecycle records before emitting these UI events. The
  // frontend owns in-app toasts, auto-archive moves, and torrent cleanup.
  const historyStore = useHistoryStore()

  // ── Pre-populate task birth timestamps from DB ──────────────────
  // Ensures position-stable ordering survives app restarts.
  try {
    const birthRecords = await historyStore.loadBirthRecords()
    loadAddedAtFromRecords(birthRecords)
    // Also load from download_history.added_at for completed tasks
    // whose task_birth entry may have been cleaned up.
    const historyRecords = await historyStore.getRecords()
    loadAddedAtFromRecords(historyRecords)
  } catch (e) {
    logger.debug('TaskOrder.loadBirthRecords', e)
  }

  async function fetchTaskForEvent(gid: string): Promise<Aria2Task | null> {
    try {
      return await aria2Api.fetchTaskItem({ gid })
    } catch (e) {
      logger.debug('Lifecycle.fetchTask', e)
      return null
    }
  }

  async function onTaskError(task: Aria2Task): Promise<void> {
    if (isMetadataTask(task)) return
    taskStore.fetchList().catch((e) => logger.debug('Lifecycle.taskCounts.error', e))
    const i18nKey = task.errorCode ? ARIA2_ERROR_CODES[task.errorCode] : undefined
    const errorText = i18nKey ? t(i18nKey) : task.errorMessage || t('task.error-unknown')
    handleTaskError(task, errorText, {
      messageError: message.error,
      t,
    })
  }

  async function onTaskComplete(task: Aria2Task): Promise<void> {
    if (isMetadataTask(task)) return
    taskStore.fetchList().catch((e) => logger.debug('Lifecycle.taskCounts', e))
    handleTaskComplete(task, {
      messageSuccess: message.success,
      messageError: message.error,
      t,
      onShowInFolder: showInFolderFromNotification,
    })

    // ── Auto-shutdown: check after task completion ──
    checkShutdownCondition()

    // ── Optional checksum verification of published digests ──
    if (!webdavStore.getUpload(task.gid)) {
      void verifyCompletedDownload(task, {
        config: () => preferenceStore.config,
        t,
        messageSuccess: (content) => message.success(content),
        messageWarning: (content) => message.warning(content),
      }).catch((error: unknown) => logger.debug('Lifecycle.checksumVerify', error))
    }
  }

  async function onP2pDownloadComplete(task: Aria2Task, kind: TaskSharingKind): Promise<void> {
    if (!isMetadataTask(task)) {
      taskStore.fetchList().catch((e) => logger.debug('Lifecycle.p2pDownloadComplete.taskCounts', e))
    }
    handleP2pDownloadComplete(task, kind, {
      messageSuccess: message.success,
      messageError: message.error,
      t,
      onShowInFolder: showInFolderFromNotification,
    })

    // ── Auto-shutdown: check after P2P download completion ──
    // Must be BEFORE shouldDeleteTorrent early return to avoid being skipped.
    checkShutdownCondition()

    if (kind !== 'bt') return
    if (!shouldDeleteTorrent(preferenceStore.config)) return
    const sourcePath = taskStore.consumeTorrentSource(task.gid)
    if (sourcePath) {
      const ok = await trashTorrentFile(sourcePath)
      if (ok) {
        const taskName = getTaskName(task)
        message.success(t('task.torrent-trashed', { taskName }))
      }
    }
  }

  unlistenTaskMonitor = [
    await listen<string>('bt-selection:error', ({ payload }) => message.error(payload)),
    await listen<{ gid: string }>('task-monitor:error', async ({ payload }) => {
      const task = await fetchTaskForEvent(payload.gid)
      if (task) await onTaskError(task)
    }),
    await listen<{ gid: string }>('task-monitor:complete', async ({ payload }) => {
      const task = await fetchTaskForEvent(payload.gid)
      if (task) await onTaskComplete(task)
    }),
    await listen<{ gid: string; sharingKind?: TaskSharingKind }>(
      'task-monitor:p2p-download-complete',
      async ({ payload }) => {
        const task = await fetchTaskForEvent(payload.gid)
        if (!task) return
        const kind = payload.sharingKind ?? getTaskSharingKind(task)
        if (kind) await onP2pDownloadComplete(task, kind)
      },
    ),
  ]

  // ── Window-focus file-existence recheck ─────────────────────────────
  // When the user switches back from Finder / Explorer after deleting a
  // file, the focus event bumps recheckTrigger so visible TaskItems
  // re-run check_path_exists.  Zero polling overhead.
  if (!isAndroid.value) {
    unlistenFocusRecheck = await getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (focused) {
        requestFileRecheck()
        void taskStore.fetchList()
      }
    })
  }

  // Track maximize state for WindowControls icon toggle (maximize ↔ restore).
  // macOS: skipped — native traffic lights handle this; isMaximized() inside
  // onResized triggers an infinite loop (tauri-apps/tauri#5812).
  if (!isMac.value && !isAndroid.value) {
    const appWindow = getCurrentWindow()
    isMaximized.value = await appWindow.isMaximized()
    unlistenResize = await appWindow.onResized(() => {
      throttledResizeHandler(async () => {
        isMaximized.value = await appWindow.isMaximized()
      })
    })
  }

  // Engine-init feedback, navigation guards, IPC listeners, and crash recovery
  // are encapsulated in the useAppEvents composable.
  const listeners = await setupListeners()
  unlistenDragDrop = listeners.unlistenDragDrop
  unlistenMenuEvent = listeners.unlistenMenuEvent
  unlistenTrayMenu = listeners.unlistenTrayMenu
  unlistenDeepLink = listeners.unlistenDeepLink
  unlistenSingleInstance = listeners.unlistenSingleInstance

  // Android owns lifecycle and back navigation in MainActivity. The desktop
  // close-request interception API is unavailable in a mobile WebView.
  if (!isAndroid.value) {
    const appWindow = getCurrentWindow()
    // Close prevention: both JS event.preventDefault() and Rust
    // api.prevent_close() are needed for reliable interception across
    // all close paths (native traffic light, Cmd+W, taskbar close).
    unlistenCloseRequested = await appWindow.onCloseRequested(async (event) => {
      // With native decorations (macOS overlay), the JS handler MUST call
      // preventDefault() to prevent the native close.  The Rust on_window_event
      // handler calls api.prevent_close() as a parallel safeguard.
      event.preventDefault()
      // Rust on_window_event handles the full close flow:
      // - minimizeToTrayOnClose=true → handle_minimize_to_tray (hide or destroy)
      // - minimizeToTrayOnClose=false → emit("show-exit-dialog")
      // This JS path is a fallback for platforms where the Rust event may
      // not reliably fire (e.g. macOS traffic-light with overlay titlebar).
      if (preferenceStore.config.minimizeToTrayOnClose) return
      requestClose()
    })
  }

  // Rust emits "show-exit-dialog" when the native close is intercepted
  // and minimize-to-tray is NOT enabled. This is more reliable than the
  // JS onCloseRequested listener on Linux/Wayland with decorations:false,
  // where certain close paths (taskbar close, GNOME overview ×) do not
  // trigger the webview callback.
  unlistenExitDialog = await listen('show-exit-dialog', requestClose)
  unlistenAddWindowSubmit = await listen('add-window:submitted', showDownloadsAfterSubmit)
  if (isAndroid.value) {
    unlistenMobileAddWindow = await listen<MobileAddWindowInputs>('add-window:inputs', ({ payload }) => {
      void receiveMobileAddWindow(payload).catch((error: unknown) => logger.warn('MainLayout.mobileAddWindow', error))
    })
  }
  // The floating window's mode changed from its menu or the tray.
  unlistenFloatMode = await listen<FloatWindowMode>('float-window:mode', ({ payload }) => {
    void offerFloatWindowRelaunch(payload)
  })

  // Sync native menu labels with current locale
  try {
    const { invoke } = await import('@tauri-apps/api/core')
    await invoke('update_tray_menu_labels', {
      labels: {
        show: t('app.show'),
        'tray-new-task': t('app.tray-new-task'),
        'tray-resume-all': t('app.tray-resume-all'),
        'tray-pause-all': t('app.tray-pause-all'),
        'tray-quit': t('app.quit'),
        'tray-float': t('preferences.float-window'),
        'float-always': t(FLOAT_WINDOW_MODE_LABELS.always),
        'float-downloading': t(FLOAT_WINDOW_MODE_LABELS.downloading),
        'float-off': t(FLOAT_WINDOW_MODE_LABELS.off),
      },
    })
    await invoke('update_menu_labels', {
      labels: {
        // Custom menu items (matched by ID)
        about: t('app.menu-about'),
        'new-task': t('app.menu-new-task'),
        'open-torrent': t('app.menu-open-torrent'),
        preferences: t('app.menu-preferences'),
        'release-notes': t('app.menu-release-notes'),
        'report-issue': t('app.menu-report-issue'),
        'minimize-window': t('app.menu-minimize'),
        'zoom-window': t('app.menu-zoom'),
        'close-window': t('app.menu-close-window'),
        // Submenu titles (matched by ID)
        'file-menu': t('app.menu-file'),
        'edit-menu': t('app.menu-edit'),
        'window-menu': t('app.menu-window'),
        'help-menu': t('app.menu-help'),
        // PredefinedMenuItems — keyed by English default text because
        // their IDs are auto-generated UUIDs that cannot be predicted.
        Undo: t('app.menu-undo'),
        Redo: t('app.menu-redo'),
        Cut: t('app.menu-cut'),
        Copy: t('app.menu-copy'),
        Paste: t('app.menu-paste'),
        'Select All': t('app.menu-select-all'),
        'Hide Rayload': t('app.hide'),
        'Hide Others': t('app.hide-others'),
        'Show All': t('app.unhide'),
        'Quit Rayload': t('app.quit'),
      },
    })
  } catch (e) {
    logger.debug('MainLayout.trayMenu', e)
  }
})

const whatsNewVisible = ref(false)
const whatsNewVersion = ref('')
watch(whatsNewVisible, (open) => {
  if (open) whatsNewMounted.value = true
})

onMounted(async () => {
  try {
    const version = await getVersion()
    if (!version || readWhatsNewSeen() === version) return
    if (isAndroid.value) {
      let onboardingComplete = false
      try {
        onboardingComplete = window.localStorage.getItem('rayload-onboarding-v3') === 'complete'
      } catch {
        // Hardened WebViews can reject storage; skip the update dialog.
      }
      if (!onboardingComplete) return
    }
    whatsNewVersion.value = version
    window.setTimeout(() => {
      whatsNewVisible.value = true
    }, 900)
  } catch (error) {
    logger.debug('MainLayout.whatsNew', error)
  }
})

onUnmounted(() => {
  document.documentElement.classList.remove('rayload-main-window')
  document.documentElement.style.removeProperty('--app-header-bottom')
  headerOffsetObserver?.disconnect()
  headerOffsetObserver = null
  window.removeEventListener('resize', scheduleHeaderOffsetSync)
  if (headerOffsetFrame !== 0) {
    cancelAnimationFrame(headerOffsetFrame)
    headerOffsetFrame = 0
  }

  if (isAndroid.value) {
    delete window.__rayloadHandleBack
    window.removeEventListener('rayload-back-home', onAndroidBackHome)
  }
  window.removeEventListener('rayload-permission-state-changed', guide.resume)
  window.removeEventListener('focus', guide.resume)
  document.removeEventListener('visibilitychange', guide.resume)
  window.removeEventListener('rayload-float-orb-changed', refreshAndroidOverlayActive)
  window.removeEventListener('rayload-permission-state-changed', refreshAndroidOverlayActive)
  document.removeEventListener('visibilitychange', refreshAndroidOverlayActive)

  stopSnapshotListener()
  unlistenTaskMonitor.forEach((fn) => fn())
  unlistenTaskMonitor = []
  if (unlistenFocusRecheck) unlistenFocusRecheck()
  if (unlistenDragDrop) unlistenDragDrop()
  if (unlistenMenuEvent) unlistenMenuEvent()
  if (unlistenCloseRequested) unlistenCloseRequested()
  if (unlistenDeepLink) unlistenDeepLink()
  if (unlistenSingleInstance) unlistenSingleInstance()
  if (unlistenTrayMenu) unlistenTrayMenu()
  if (unlistenResize) unlistenResize()
  if (unlistenExitDialog) unlistenExitDialog()
  if (unlistenAddWindowSubmit) unlistenAddWindowSubmit()
  if (unlistenMobileAddWindow) unlistenMobileAddWindow()
  if (unlistenFloatMode) unlistenFloatMode()
  if (unlistenPowerCountdown) unlistenPowerCountdown()
  dismissCountdown()
  cancelPendingResize()
})
watch(
  () => taskStore.createdCount,
  (count) => {
    if (count) guide.created(isAndroid.value)
  },
  { immediate: true },
)
</script>

<template>
  <div
    id="container"
    :class="{
      'compact-navigation': compactNavigation,
      'sidebar-collapsed': !compactNavigation && sidebarCollapsed,
    }"
  >
    <!-- Minimal progress bar during engine initialization / restart -->
    <Transition name="engine-slide">
      <div v-if="engineStore.isBusy" class="engine-banner">
        <div class="engine-progress" />
      </div>
    </Transition>
    <div class="window-chrome" data-tauri-drag-region />
    <div class="sidebar-heading" data-tauri-drag-region>
      <h2 data-tauri-drag-region>{{ t('app.task-list') }}</h2>
    </div>
    <AppSidebar
      :compact="compactNavigation"
      :collapsed="!compactNavigation && sidebarCollapsed"
      :trash-open="showTrash"
      :inert="mobileModalOpen"
      class="sidebar-slot"
      @show-about="openAbout"
      @show-trash="showTrash = true"
      @toggle-collapse="toggleSidebarCollapsed"
    />
    <header
      class="page-header"
      :class="{ 'page-header--selecting': isTaskPage && taskStore.selectionMode }"
      data-tauri-drag-region
      :inert="mobileModalOpen"
    >
      <div class="page-title-slot" data-tauri-drag-region>
        <Transition name="page-title" mode="out-in">
          <h1 :key="pageTitle" data-tauri-drag-region>{{ pageTitle }}</h1>
        </Transition>
      </div>
      <Transition name="page-accessory">
        <TaskActions
          v-if="isTaskPage"
          :scope="taskScope"
          :mobile="isAndroid"
          :inert="taskStore.currentList !== (route.params.status || 'all')"
        />
      </Transition>
    </header>
    <main class="content" :inert="mobileModalOpen">
      <router-view v-slot="{ Component, route: viewRoute }">
        <Transition name="fade" mode="out-in" appear>
          <component :is="Component" :key="viewRoute.path" />
        </Transition>
      </router-view>
    </main>
    <WindowControls
      v-if="!systemTitleBar && !isAndroid && !isMac"
      class="window-controls"
      :is-maximized="isMaximized"
      :platform="currentPlatform"
      @close="requestClose"
      @maximize-toggled="onMaximizeToggled"
    />
    <Speedometer
      v-if="
        preferenceStore.config.showSpeedometer &&
        !androidOverlayActive &&
        !isPreferencePage &&
        route.name !== 'statistics'
      "
    />
    <KeepAwakeOverlay v-if="keepAwakeMounted || appStore.keepAwakeVisible" />
    <AboutPanel v-if="aboutMounted || showAbout" :show="showAbout" @close="showAbout = false" />
    <AndroidPermissionWelcome v-if="shouldMountOnboarding" />
    <DesktopWelcome v-if="shouldMountDesktopOnboarding" />
    <PairRequestDialog />
    <WhatsNewDialog
      v-if="whatsNewMounted || whatsNewVisible"
      v-model:show="whatsNewVisible"
      :version="whatsNewVersion"
    />
    <ExtensionPanel v-if="extensionsMounted || showExtensions" :show="showExtensions" @close="closeExtensionPanel" />
    <TrashPanel v-if="trashMounted || showTrash" :show="showTrash" @close="showTrash = false" />
    <UpdateDialog v-if="updateDialogMounted" ref="updateDialogRef" />
    <EngineRecoveryDialog
      v-if="engineRecoveryMounted || engineStore.showStatusDialog || engineStore.snapshot.phase === 'failed'"
    />
    <NModal
      v-if="isAndroid"
      :show="appStore.addTaskVisible"
      :show-mask="true"
      :z-index="9999"
      :mask-closable="false"
      :block-scroll="true"
      :trap-focus="true"
      :auto-focus="false"
      transform-origin="center"
      @after-leave="addTaskTransition = false"
      @after-enter="addTaskTransition = false"
    >
      <div class="mobile-add-task" @click.stop>
        <AddTask
          v-if="addTaskMounted || appStore.addTaskVisible"
          :show="appStore.addTaskVisible"
          @close="closeMobileAddTask"
          @submitted="handleMobileAddSubmitted"
        />
      </div>
    </NModal>
    <TaskSelectionHost
      ref="selectionHost"
      :blocked="
        appStore.addTaskVisible ||
        addTaskTransition ||
        dialogs.length > 0 ||
        taskStore.taskDetailVisible ||
        taskStore.taskDetailClosing ||
        showAbout ||
        showExtensions ||
        showTrash ||
        showExitDialog ||
        engineStore.isBusy
      "
    />

    <!-- Close action dialog: minimize-to-tray / quit / cancel -->
    <NModal
      :show="showExitDialog"
      preset="dialog"
      type="default"
      :title="t('app.close-action-title')"
      :closable="true"
      :mask-closable="true"
      style="width: min(480px, calc(100vw - 24px))"
      transform-origin="center"
      @after-leave="onExitDialogAfterLeave"
      @update:show="
        (v: boolean) => {
          if (!v) handleExitCancel()
        }
      "
    >
      <span>{{ t('app.close-action-message') }}</span>
      <div class="remember-choice">
        <NCheckbox v-model:checked="rememberChoice">
          {{ t('app.remember-close-choice') }}
        </NCheckbox>
      </div>
      <template #action>
        <NButton class="exit-btn" @click="handleExitCancel">
          {{ t('app.cancel') }}
        </NButton>
        <NButton class="exit-btn" @click="handleMinimizeToTray">
          {{ t('app.minimize-to-tray') }}
        </NButton>
        <NButton class="exit-btn" type="primary" @click="handleExitConfirm">
          {{ t('app.quit-app') }}
        </NButton>
      </template>
    </NModal>

    <NModal
      :show="showShutdownCountdown"
      preset="dialog"
      type="warning"
      :title="t('app.shutdown-countdown-title')"
      :closable="false"
      :mask-closable="false"
      style="width: min(480px, calc(100vw - 24px))"
      transform-origin="center"
      :positive-text="t('app.shutdown-skip-once')"
      :negative-text="t('app.shutdown-disable')"
      @positive-click="skipShutdownOnce"
      @negative-click="disableShutdownAndCancel"
    >
      <span>{{ t('app.shutdown-countdown-message', { seconds: shutdownCountdown }) }}</span>
      <NProgress
        type="line"
        :percentage="(shutdownCountdown / 60) * 100"
        :show-indicator="false"
        style="margin-top: 12px"
      />
    </NModal>
    <TorrentDropOverlay v-if="!isAndroid" />
  </div>
  <NModal
    v-model:show="guide.visible.value"
    preset="card"
    :title="t('preferences.float-orb')"
    class="orb-guide"
    style="
      width: min(380px, calc(100vw - 40px));
      background: var(--m3-surface-container-high);
      color: var(--m3-on-surface);
      max-height: calc(100dvh - env(safe-area-inset-top) - env(safe-area-inset-bottom) - 40px);
      overflow: auto;
    "
    :closable="false"
  >
    <p>{{ t('preferences.float-orb-hint') }}</p>
    <div style="display: flex; gap: 8px; flex-wrap: wrap; justify-content: flex-end">
      <NButton style="min-height: 44px" @click="guide.dismiss">{{ t('preferences.orb-later') }}</NButton>
      <NButton type="primary" style="min-height: 44px" @click="guide.enable">{{ t('preferences.orb-enable') }}</NButton>
    </div>
  </NModal>
</template>

<style scoped>
#container {
  display: grid;
  grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
  grid-template-rows: 32px 56px minmax(0, 1fr) auto;
  transition: grid-template-columns var(--navigation-duration) var(--navigation-easing);
  height: 100vh;
  position: relative;
  overflow: hidden;
  background: var(--main-bg);
}
.window-chrome {
  grid-column: 1 / -1;
  grid-row: 1;
  background: linear-gradient(
    to right,
    var(--sidebar-bg) 0 var(--sidebar-width),
    var(--main-bg) var(--sidebar-width) 100%
  );
}
.sidebar-heading {
  grid-column: 1;
  grid-row: 2;
  padding-inline: 20px;
  overflow: hidden;
  background: var(--sidebar-bg);
}
.sidebar-heading,
.page-header {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}
.sidebar-heading h2,
.page-header h1 {
  margin: 0;
  font-size: var(--font-size-lg);
  line-height: 24px;
  font-weight: 500;
}
.sidebar-heading h2 {
  transition: opacity var(--navigation-duration) var(--navigation-easing);
  overflow: clip visible;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.sidebar-slot {
  grid-column: 1;
  grid-row: 3 / 5;
  min-height: 0;
}
.page-header {
  grid-column: 2;
  grid-row: 2;
  position: relative;
  min-height: 44px;
  margin-inline: var(--content-gutter);
  padding-bottom: 12px;
  align-items: flex-end;
  border-bottom: 2px solid var(--panel-border);
  border-radius: 0 0 var(--radius-md) var(--radius-md);
  transition:
    background-color 240ms var(--task-motion-ease),
    border-color 240ms var(--task-motion-ease),
    color 240ms var(--task-motion-ease),
    margin-inline 240ms var(--task-motion-ease),
    padding-inline 240ms var(--task-motion-ease);
}
.page-header--selecting {
  margin-inline: calc(var(--content-gutter) - 12px);
  padding-inline: 12px;
  color: var(--m3-on-primary-container);
  background: color-mix(in srgb, var(--m3-primary-container) 62%, transparent);
  border-bottom-color: color-mix(in srgb, var(--m3-primary) 40%, transparent);
}
.page-title-slot {
  position: absolute;
  inset-inline: 0;
  text-align: center;
  pointer-events: none;
}
.page-header h1 {
  min-width: 0;
  overflow: clip visible;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.page-header :deep(.task-actions),
.page-header :deep(.mobile-task-toolbar) {
  margin-inline-start: auto;
  flex-shrink: 0;
}
.content {
  grid-column: 2;
  grid-row: 3;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}
.window-controls {
  z-index: 100;
}
/* The title and the task toolbar swap in place with the page's `fade`. */
.page-title-enter-active,
.page-accessory-enter-active {
  transition:
    opacity 0.2s cubic-bezier(0.2, 0, 0, 1),
    transform 0.2s cubic-bezier(0.2, 0, 0, 1);
}
.page-title-leave-active,
.page-accessory-leave-active {
  pointer-events: none;
  transition:
    opacity 0.15s cubic-bezier(0.3, 0, 0.8, 0.15),
    transform 0.15s cubic-bezier(0.3, 0, 0.8, 0.15);
}
/* The title swaps out-in, so the toolbar waits for the old title to leave. */
.page-accessory-enter-active {
  transition-delay: 0.15s;
}
.page-title-enter-from,
.page-title-leave-to,
.page-accessory-enter-from,
.page-accessory-leave-to {
  opacity: 0;
  transform: scale(0.98);
}
.page-title-enter-active,
.page-title-leave-active {
  transform-origin: left center;
}
.page-accessory-enter-active,
.page-accessory-leave-active {
  transform-origin: right center;
}

.exit-btn {
  min-width: 88px;
  padding: 0 20px;
}
.mobile-add-task {
  width: min(600px, 90vw);
  max-height: calc(100dvh - env(safe-area-inset-top, 0px) - env(safe-area-inset-bottom, 0px) - 32px);
  overflow: auto;
  border-radius: var(--radius-lg);
  background: var(--m3-surface-container-high);
  box-shadow: var(--shadow-xl, 0 24px 64px rgb(0 0 0 / 0.32));
  isolation: isolate;
}
.remember-choice {
  margin-top: 16px;
  margin-bottom: 8px;
  display: flex;
  justify-content: flex-start;
  font-size: var(--font-size-sm);
  opacity: 0.85;
}

/* Minimal progress bar during engine initialization / restart */
.engine-banner {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  height: 2px;
  z-index: 200;
  overflow: hidden;
  pointer-events: none;
}
.engine-progress {
  position: absolute;
  top: 0;
  left: 0;
  height: 2px;
  width: 30%;
  background: linear-gradient(90deg, transparent, var(--m3-primary), transparent);
  animation: engine-indeterminate 1.5s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  will-change: transform;
  contain: layout style paint;
}
@keyframes engine-indeterminate {
  0% {
    left: -30%;
  }
  100% {
    left: 100%;
  }
}

@media (max-width: 699px) {
  .sidebar-heading h2 {
    opacity: 0;
    pointer-events: none;
  }
  .page-header {
    gap: 8px;
  }
}
#container.sidebar-collapsed {
  --sidebar-width: 64px;
}
#container.sidebar-collapsed .sidebar-heading h2 {
  opacity: 0;
  pointer-events: none;
}
#container.compact-navigation {
  grid-template-columns: minmax(0, 1fr);
  grid-template-rows: auto minmax(0, 1fr) auto auto;
  height: 100dvh;
  padding-top: env(safe-area-inset-top, 0px);
}
#container.compact-navigation .window-chrome,
#container.compact-navigation .sidebar-heading,
#container.compact-navigation .window-controls {
  display: none;
}
#container.compact-navigation .page-header {
  grid-column: 1;
  grid-row: 1;
  margin-inline: 16px;
  padding: 8px 0 10px;
  align-items: center;
  flex-wrap: wrap;
  row-gap: 6px;
}
#container.compact-navigation .page-title-slot {
  flex: 1 0 auto;
}
#container.compact-navigation .page-header :deep(.task-actions),
#container.compact-navigation .page-header :deep(.mobile-task-toolbar) {
  max-width: 100%;
  margin-inline-start: auto;
  overflow-x: auto;
  scrollbar-width: none;
}
#container.compact-navigation .content {
  grid-column: 1;
  grid-row: 2;
  width: 100%;
}
#container.compact-navigation .sidebar-slot {
  grid-column: 1;
  grid-row: 4;
  width: 100%;
  min-width: 0;
}

#container.compact-navigation .engine-banner {
  top: env(safe-area-inset-top, 0px);
}
#container.compact-navigation .mobile-add-task {
  width: 90vw;
  max-height: calc(100dvh - env(safe-area-inset-top, 0px) - env(safe-area-inset-bottom, 0px) - 24px);
}
@media (prefers-reduced-motion: reduce) {
  .page-title-enter-active,
  .page-title-leave-active,
  .page-accessory-enter-active,
  .page-accessory-leave-active,
  #container,
  .sidebar-heading h2 {
    transition-duration: 1ms;
    transition-delay: 0s;
  }
}

.engine-slide-enter-active {
  transition:
    transform 0.25s cubic-bezier(0, 0, 0, 1),
    opacity 0.2s linear;
}
.engine-slide-leave-active {
  transition:
    transform 0.2s cubic-bezier(0.3, 0, 1, 1),
    opacity 0.15s linear;
}
.engine-slide-enter-from,
.engine-slide-leave-to {
  transform: translateY(-100%);
  opacity: 0;
}
</style>
