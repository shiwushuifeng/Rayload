<script setup lang="ts">
import AiSearch from './AiSearch.vue'
import type { Resource } from '@shared/utils/aiDownloads'
import { invoke } from '@tauri-apps/api/core'
/**
 * @fileoverview Add task dialog: dual-tab layout (URI / Torrent) with AutoAnimate list transitions.
 * It fills the standalone add-task window.
 */
import { h, ref, computed, watch, onMounted, onBeforeUnmount, type VNodeChild } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '@/stores/app'
import { useTaskStore } from '@/stores/task'
import { usePreferenceStore } from '@/stores/preference'
import { useBuildInfoStore } from '@/stores/build'
import { useLanStore, type LanDevice } from '@/stores/lan'
import { useWebDavStore, validateWebDavUriInput } from '@/stores/webdav'
import { usePreferenceNumericValidation } from '@/composables/usePreferenceNumericValidation'
import { useHttpAuthStore } from '@/stores/httpAuth'
import { useFilenamePreview } from '@/composables/useFilenamePreview'
import { useDownloadPreview } from '@/composables/useDownloadPreview'
import { knownBatchSize, useFreeSpace } from '@/composables/useFreeSpace'
import { ADD_TASK_TYPE } from '@shared/constants'
import { bytesToSize, detectResource } from '@shared/utils'
import {
  createBatchItem,
  mergeRawUriLines,
  normalizeUriLines,
  parseAria2Input,
  extractDecodedFilename,
  extractMagnetDisplayName,
  invalidInputOut,
} from '@shared/utils/batchHelpers'
import { resolveDownloadCategory, resolveFileSetCategory } from '@shared/utils/fileCategory'
import { buildOuts } from '@shared/utils/rename'
import {
  buildEngineOptions,
  classifySubmitError,
  downloadPreviewRequests,
  submitBatchItems,
  submitManualUris,
  getDownloadProxy,
} from '@/composables/useAddTaskSubmit'
import type { AddTaskForm, ManualUriSubmitResult } from '@/composables/useAddTaskSubmit'
import { isValidAria2ProxyUrl } from '@shared/utils/proxy'
import { handleTaskStart } from '@/composables/useTaskNotifyHandlers'
import { isMagnetUri } from '@/composables/useMagnetFlow'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { logger } from '@shared/logger'
import { getErrorMessage } from '@shared/utils/errorMessage'
import { usePlatform } from '@/composables/usePlatform'
import { chooseAndroidDirectory } from '@/composables/useAndroidNative'
import {
  getDefaultTaskProxyMode,
  getDefaultTaskProxyPassword,
  getDefaultTaskProxyServer,
  getDefaultTaskProxyUsername,
} from '@shared/utils/proxy'
import { resolveUserVisibleDownloadDir } from '@shared/utils/userVisibleDirectory'
import { findMatchingUserAgentRule, resolveUserAgent } from '@shared/utils/userAgentPolicy'
import { parseChecksum } from '@shared/utils/checksum'
import { findDuplicateTasks, type DuplicateTask } from '@/api/aria2'
import { useMirrorStore } from '@/stores/mirror'

import {
  isRemoteTorrentSource,
  resolveUnresolvedItems,
  retryTorrentInspection,
  chooseTorrentFile as chooseTorrentFileImpl,
} from '@/composables/useAddTaskFileOps'
import {
  NCard,
  NTabs,
  NTabPane,
  NForm,
  NFormItem,
  NInput,
  NInputNumber,
  NButton,
  NSelect,
  type SelectOption,
  NSpace,
  NIcon,
  NInputGroup,
  NTag,
  NEllipsis,
  NSpin,
  NText,
  NAlert,
  useDialog,
} from 'naive-ui'
import { useAppMessage } from '@/composables/useAppMessage'
import { deviceArchLabel } from '@/composables/usePlatform'
import type { BatchItem, BatchItemKind, BtFileSelectionItem, UserAgentProfile } from '@shared/types'
import {
  FolderOpenOutline,
  CloudUploadOutline,
  InformationCircleOutline,
  LinkOutline,
  ClipboardOutline,
  CloseCircleOutline,
  PhonePortraitOutline,
  WifiOutline,
} from '@vicons/ionicons5'
import { vMotionAutoAnimate } from '@/directives/motionAutoAnimate'
import { defaultMediaOptions, mediaOutputHint } from '@shared/utils/media'
import AdvancedOptions from './addtask/AdvancedOptions.vue'
import DirectoryPopover from '@/components/common/DirectoryPopover.vue'
import BtFileSelector from '@/components/task/BtFileSelector.vue'
import FriendlyErrorNotice from '@/components/common/FriendlyErrorNotice.vue'

const props = defineProps<{ show: boolean }>()
const emit = defineEmits<{ close: []; submitted: [] }>()

const { t } = useI18n()
const appStore = useAppStore()
const taskStore = useTaskStore()
const preferenceStore = usePreferenceStore()
const httpAuthStore = useHttpAuthStore()
const { isAndroid } = usePlatform()
const message = useAppMessage()
const dialog = useDialog()
const { constraint, configFieldProps, areConfigFieldsValid } = usePreferenceNumericValidation()
/** Tracks whether the user manually edited the download directory in this session. */
const dirUserModified = ref(false)
const rememberedDirectory = computed(() =>
  preferenceStore.config.rememberSaveLocation ? preferenceStore.config.lastSaveLocation : '',
)

const activeTab = ref<BatchItemKind>(ADD_TASK_TYPE.URI)
const buildInfo = useBuildInfoStore()
const lan = useLanStore()
const webdavStore = useWebDavStore()
const mirrorStore = useMirrorStore()
const mirrorMatchCount = ref(0)
const probingMirror = ref(false)
const targetDevice = ref('local')
const selectedWebDavTargetId = ref('')
const isWebDavTargetSelected = computed(() => Boolean(selectedWebDavTargetId.value && targetDevice.value === 'local'))
const webdavTargetOptions = computed(() => [
  { label: t('webdav.destination-local'), value: '' },
  ...webdavStore.targets.map((target) => ({
    label: `${target.name} (${target.remoteDir})`,
    value: target.id,
  })),
])
async function switchUriToFastestMirror(): Promise<void> {
  const lines = normalizeUriLines(form.value.uris)
  if (lines.length !== 1 || probingMirror.value) return
  probingMirror.value = true
  try {
    const best = await mirrorStore.probeAndPickBest(lines[0])
    if (!best) {
      message.warning(t('mirror.probe-none-healthy'))
      return
    }
    form.value.uris = best.candidateUrl
    mirrorMatchCount.value = 0
    message.success(t('mirror.switched-toast', { name: best.mirrorName, ms: best.latencyMs }))
  } catch (err) {
    message.error(getErrorMessage(err))
  } finally {
    probingMirror.value = false
  }
}

watch(
  () => form.value.uris,
  async (raw) => {
    const lines = normalizeUriLines(raw)
    if (lines.length !== 1 || !/^https?:\/\//i.test(lines[0])) {
      mirrorMatchCount.value = 0
      return
    }
    try {
      const matches = await mirrorStore.matchUrl(lines[0])
      mirrorMatchCount.value = matches.length
    } catch {
      mirrorMatchCount.value = 0
    }
  },
)

const webdavGuardError = computed(() => {
  if (!selectedWebDavTargetId.value || targetDevice.value !== 'local') return ''
  if (activeTab.value === ADD_TASK_TYPE.TORRENT || hasBatch.value) {
    return t('webdav.single-file-only-warning')
  }
  const check = validateWebDavUriInput(form.value.uris)
  if (!check.valid && check.reason !== 'empty') {
    return t('webdav.single-file-only-warning')
  }
  return ''
})
const deviceOptions = computed(() => [
  { label: t('task.handoff-local'), value: 'local' },
  ...lan.devices.map((device) => ({
    label: device.name,
    value: device.id,
    disabled: !device.online,
  })),
])
function onDeviceMenuToggle(show: boolean): void {
  if (show) void lan.refreshDevices()
}

function deviceForOption(option: SelectOption): LanDevice | undefined {
  return lan.devices.find((device) => device.id === String(option.value ?? ''))
}
function renderDeviceOption(info: { option?: SelectOption }): VNodeChild {
  const option = info.option
  if (!option) return ''
  const device = deviceForOption(option)
  const online = device?.online ?? true
  return h('div', { class: ['device-option', { 'device-option--offline': !online }] }, [
    h(
      NIcon,
      { size: 20, class: 'device-option__icon' },
      {
        default: () => h(device ? WifiOutline : PhonePortraitOutline),
      },
    ),
    h('div', { class: 'device-option__copy' }, [
      h('strong', { class: 'device-option__name' }, device?.name ?? t('task.handoff-local')),
      h(
        'span',
        { class: 'device-option__meta' },
        device
          ? `${deviceArchLabel(device.arch) || '—'} · ${online ? t('lan-devices.online') : t('lan-devices.offline')}`
          : '',
      ),
    ]),
    h('span', { class: ['device-option__dot', online ? 'online' : 'offline'], 'aria-hidden': 'true' }),
  ])
}
function renderDeviceLabel(option: SelectOption): VNodeChild {
  return renderDeviceOption({ option })
}
const selectedDeviceName = computed(() => lan.devices.find((device) => device.id === targetDevice.value)?.name ?? '')
/** Torrents always download here, so a stale device choice must not hide options. */
const remoteTarget = computed(() => activeTab.value === ADD_TASK_TYPE.URI && targetDevice.value !== 'local')
const tabsRef = ref<InstanceType<typeof import('naive-ui').NTabs> | null>(null)

/**
 * Switch tab programmatically with correct animation direction.
 *
 * NTabs only computes `animationDirection` inside its internal `activateTab()`
 * handler (user clicks).  Programmatic `:value` changes skip that and always
 * default to `'next'`.  This helper mirrors the direction logic from the NTabs
 * source and sets it on the component instance before updating `activeTab`.
 */
const TAB_ORDER = [ADD_TASK_TYPE.URI, ADD_TASK_TYPE.TORRENT] as const
function switchTab(target: BatchItemKind): void {
  if (activeTab.value === target) return
  const inst = tabsRef.value as Record<string, unknown> | null
  if (inst && 'animationDirection' in inst) {
    const curIdx = TAB_ORDER.indexOf(activeTab.value as (typeof TAB_ORDER)[number])
    const tgtIdx = TAB_ORDER.indexOf(target as (typeof TAB_ORDER)[number])
    ;(inst as { animationDirection: string }).animationDirection = tgtIdx > curIdx ? 'next' : 'prev'
  }
  activeTab.value = target
}

function activateTab(value: string): void {
  if (value === ADD_TASK_TYPE.URI || value === ADD_TASK_TYPE.TORRENT) activeTab.value = value
}
const showAdvanced = ref(false)
const submitting = ref(false)
const submitError = ref<{ raw: string; url: string } | null>(null)
const selectedBatchIndex = ref(0)
const userAgentManuallyEdited = ref(false)
const defaultTaskProxyMode = () => getDefaultTaskProxyMode(preferenceStore.config.proxy)
const defaultTaskProxyServer = () => getDefaultTaskProxyServer(preferenceStore.config.proxy)
const defaultTaskProxyUsername = () => getDefaultTaskProxyUsername(preferenceStore.config.proxy)
const defaultTaskProxyPassword = () => getDefaultTaskProxyPassword(preferenceStore.config.proxy)

function syncDefaultTaskProxy() {
  form.value.proxyMode = defaultTaskProxyMode()
  form.value.customProxy = defaultTaskProxyServer()
  form.value.customProxyUsername = defaultTaskProxyUsername()
  form.value.customProxyPassword = defaultTaskProxyPassword()
  form.value.appProxy = preferenceStore.config.proxy
}

function syncPendingExternalMetadata() {
  form.value.referer = appStore.pendingReferer
  form.value.cookie = appStore.pendingCookie
  form.value.out = ''
  form.value.userAgent = appStore.pendingUserAgent
  form.value.requestHeaders = appStore.pendingRequestHeaders
  applyResolvedUserAgent()
}

const form = ref<AddTaskForm>({
  media: defaultMediaOptions(preferenceStore.config),
  uris: '',
  out: '',
  dir: rememberedDirectory.value || preferenceStore.config.dir || '',
  streamMaxConnections: preferenceStore.config.streamMaxConnections,
  userAgent: '',
  authorization: '',
  httpAuthUsername: '',
  httpAuthPassword: '',
  saveHttpAuth: true,
  referer: '',
  cookie: '',
  proxyMode: defaultTaskProxyMode(),
  customProxy: defaultTaskProxyServer(),
  customProxyUsername: defaultTaskProxyUsername(),
  customProxyPassword: defaultTaskProxyPassword(),
  appProxy: preferenceStore.config.proxy,
  requestHeaders: [],
  uriRequestContexts: {},
  speedLimit: '',
  checksum: '',
})

const firstRegularUri = computed(
  () =>
    form.value.uris
      .split(/\r?\n/)
      .map((uri) => uri.trim())
      .find((uri) => uri && !isMagnetUri(uri)) ?? '',
)
const uriTaskCount = computed(() => normalizeUriLines(form.value.uris).length)

async function pasteUrisFromClipboard() {
  if (submitting.value) return
  try {
    const { readText } = await import('@tauri-apps/plugin-clipboard-manager')
    const text = ((await readText()) || '').trim()
    if (!text) {
      message.info(t('task.clipboard-empty'))
      return
    }
    const merged = mergeRawUriLines(form.value.uris, [text])
    if (merged === form.value.uris.trim()) {
      message.info(t('task.paste-no-new'))
      return
    }
    form.value.uris = merged
    const count = normalizeUriLines(text).length
    message.success(t('task.paste-success', { count }))
  } catch (error) {
    logger.warn('AddTask.paste', getErrorMessage(error))
    message.error(t('task.paste-failed'))
  }
}

function clearUriInput() {
  if (submitting.value) return
  form.value.uris = ''
  form.value.uriRequestContexts = {}
}
/** The form with the preference defaults a submission fills in. */
function requestForm(): AddTaskForm {
  return {
    ...form.value,
    dir: form.value.dir.trim() || rememberedDirectory.value || preferenceStore.config.dir,
    appProxy: preferenceStore.config.proxy,
    defaultUserAgent: preferenceStore.config.userAgent,
    userAgentProfiles: preferenceStore.config.userAgentProfiles,
    userAgentRules: preferenceStore.config.userAgentRules,
  }
}
// Each download's size, and the name of a single one, are read ahead the way
// the download will request them; the browser's own figures need no request.
const downloadRequests = computed(() => downloadPreviewRequests(requestForm()))
const previews = useDownloadPreview(
  () => downloadRequests.value,
  () => props.show,
  (uri) => form.value.uriRequestContexts?.[uri]?.size !== undefined,
)
const sizeOf = (uri: string) => form.value.uriRequestContexts?.[uri]?.size ?? previews.previewOf(uri)?.size ?? null
/** The name the browser or the server gives a URI's file; a redirect can hide it from the URI (#730). */
const announcedName = (uri: string) =>
  form.value.uriRequestContexts?.[uri]?.filename || previews.previewOf(uri)?.filename || undefined
const knownUriSize = computed(() => downloadRequests.value.reduce((sum, { uri }) => sum + (sizeOf(uri) ?? 0), 0))
const { singleUrl, filename, outputName, resolvingFilename, canResolveFilename, resolveFilename } = useFilenamePreview(
  form,
  () => props.show,
  previews,
  (text) => message.warning(text),
)
const singleSize = computed(() => (singleUrl.value ? sizeOf(singleUrl.value) : null))
const sizingSingle = computed(() => !!singleUrl.value && previews.isPreviewing(singleUrl.value))
// Site rules cap connections when the download is created; the field shows
// the number the download will really use (#719).
interface SiteConnectionCap {
  maxConnectionPerServer: number
  hostPattern: string
}
const siteCap = ref<SiteConnectionCap | null>(null)
let siteCapQuery = 0
let uncappedConnections: number | null = null
watch(
  firstRegularUri,
  async (uri) => {
    const query = ++siteCapQuery
    const cap = uri
      ? await invoke<SiteConnectionCap | null>('preview_site_rules', { uris: [uri] }).catch(() => null)
      : null
    if (query === siteCapQuery) siteCap.value = cap
  },
  { immediate: true },
)
watch(siteCap, (cap) => {
  if (cap && form.value.streamMaxConnections > cap.maxConnectionPerServer) {
    uncappedConnections ??= form.value.streamMaxConnections
    form.value.streamMaxConnections = cap.maxConnectionPerServer
  } else if (!cap && uncappedConnections !== null) {
    form.value.streamMaxConnections = uncappedConnections
    uncappedConnections = null
  }
})
const matchedUserAgentRule = computed(() =>
  findMatchingUserAgentRule({
    url: firstRegularUri.value,
    referer: form.value.referer,
    profiles: preferenceStore.config.userAgentProfiles,
    rules: preferenceStore.config.userAgentRules,
  }),
)
const userAgentSourceText = computed(() => {
  if (userAgentManuallyEdited.value) return t('task.ua-source-manual')
  const match = matchedUserAgentRule.value
  if (match && form.value.userAgent === match.profile.value)
    return t('task.ua-source-rule', { host: match.rule.hostPattern })
  if (appStore.pendingUserAgent && form.value.userAgent === appStore.pendingUserAgent)
    return t('task.ua-source-extension')
  return ''
})

function applyResolvedUserAgent() {
  if (userAgentManuallyEdited.value) return
  const resolved = resolveUserAgent({
    manualUserAgent: '',
    pluginUserAgent: appStore.pendingUserAgent,
    defaultUserAgent: preferenceStore.config.userAgent,
    url: firstRegularUri.value,
    referer: form.value.referer,
    profiles: preferenceStore.config.userAgentProfiles,
    rules: preferenceStore.config.userAgentRules,
  })
  form.value.userAgent = resolved.userAgent
}

// ── Computed batch accessors ────────────────────────────────────────

const batch = computed(() => appStore.pendingBatch)
const hasBatch = computed(() => batch.value.length > 0)
const fileItems = computed(() => batch.value.filter((i) => i.kind !== 'uri'))
const selectedItem = computed(() => fileItems.value[selectedBatchIndex.value] ?? null)
const selectedTorrentFiles = computed<BtFileSelectionItem[]>(() =>
  (selectedItem.value?.torrentMeta?.files ?? []).map((file) => {
    const pathParts = file.path.split(/[/\\]/)
    return {
      index: Number(file.index),
      name: pathParts[pathParts.length - 1] || file.path,
      path: file.path,
      length: Number(file.length),
    }
  }),
)
const selectedFileIndices = computed<number[]>({
  get: () => selectedItem.value?.selectedFileIndices ?? [],
  set: (indices) => {
    if (selectedItem.value) selectedItem.value.selectedFileIndices = indices
  },
})
const torrentItemsReady = computed(() =>
  fileItems.value.every((item) => item.inspectionState === 'ready' && Boolean(item.selectedFileIndices?.length)),
)
/** A checksum names one file, so it applies to a single regular download. */
const checksumAvailable = computed(() => {
  const uris = normalizeUriLines(form.value.uris)
  return activeTab.value === ADD_TASK_TYPE.URI && uris.length === 1 && !isMagnetUri(uris[0])
})
const checksumValid = computed(
  () => !checksumAvailable.value || !form.value.checksum?.trim() || parseChecksum(form.value.checksum) !== null,
)
const uriOptionsValid = computed(
  () =>
    !form.value.uris.trim() ||
    (areConfigFieldsValid({ streamMaxConnections: form.value.streamMaxConnections }) && checksumValid.value),
)
const canSubmit = computed(() => uriOptionsValid.value && torrentItemsReady.value && !webdavGuardError.value)

// Sync download settings with the latest preference every time the dialog
// opens. AddTask is kept mounted (`:show` not `v-if`), so form values would
// otherwise be stale if the user changes defaults in preferences.
watch(
  () => props.show,
  (visible) => {
    if (visible) {
      form.value.media = defaultMediaOptions(preferenceStore.config)
      if (rememberedDirectory.value) {
        form.value.dir = rememberedDirectory.value
      } else if (preferenceStore.config.fileCategoryEnabled) {
        form.value.dir = ''
      } else {
        form.value.dir = preferenceStore.config.dir || form.value.dir
      }
      form.value.streamMaxConnections = preferenceStore.config.streamMaxConnections
      syncDefaultTaskProxy()
      // Reset the manual-override flag each time the dialog opens
      dirUserModified.value = false

      syncPendingExternalMetadata()
    }
  },
)

watch(
  () => preferenceStore.config.proxy,
  () => {
    if (props.show) syncDefaultTaskProxy()
  },
  { deep: true },
)

watch(
  [
    firstRegularUri,
    () => form.value.referer,
    () => preferenceStore.config.userAgent,
    () => preferenceStore.config.userAgentProfiles,
    () => preferenceStore.config.userAgentRules,
  ],
  () => {
    if (props.show) applyResolvedUserAgent()
  },
  { deep: true },
)

/** Whether file classification is currently enabled in preferences. */
const categoryEnabled = computed(() => preferenceStore.config.fileCategoryEnabled && !rememberedDirectory.value)

/** Dynamic label: switches between original 'Save to' and 'Custom Path' based on classification state. */
const dirLabel = computed(() => (categoryEnabled.value ? t('task.task-custom-dir') : t('task.task-dir')))

async function resolveCategoryMatches(): Promise<Map<string, { label: string; directory: string }>> {
  const uris = normalizeUriLines(form.value.uris).filter((uri) => !isMagnetUri(uri))
  const outs = uris.length > 1 && form.value.out ? buildOuts(uris, form.value.out) : []
  const matched = new Map<string, { label: string; directory: string }>()

  for (const [index, uri] of uris.entries()) {
    const context = form.value.uriRequestContexts?.[uri]
    const category = await resolveDownloadCategory(
      mediaOutputHint(
        uri,
        outs[index] || form.value.out || announcedName(uri) || extractDecodedFilename(uri) || uri,
        form.value.media?.mode,
        form.value.media?.format,
      ),
      preferenceStore.config.fileCategories,
      preferenceStore.config.dir,
      {
        urls: [uri, context?.finalUrl ?? '', context?.url ?? '', context?.referer ?? ''],
      },
    )
    if (!category) continue
    const label = category.builtIn ? t(`preferences.${category.label}`) : category.label
    matched.set(category.directory, { label, directory: category.directory })
  }

  return matched
}

async function resolveSelectedTorrentCategory(): Promise<{ label: string; directory: string } | undefined> {
  const item = selectedItem.value
  if (!item?.torrentMeta) return undefined

  const selectedIndices = new Set(item.selectedFileIndices ?? [])
  const category = await resolveFileSetCategory(
    item.torrentMeta.files
      .filter((file) => selectedIndices.has(Number(file.index)) && Number(file.length) > 0)
      .map((file) => ({ path: file.path })),
    preferenceStore.config.fileCategories,
    preferenceStore.config.dir,
    { urls: [item.source] },
  )
  if (!category) return undefined

  return {
    label: category.builtIn ? t(`preferences.${category.label}`) : category.label,
    directory: category.directory,
  }
}

const categoryMatches = ref(new Map<string, { label: string; directory: string }>())
watch(
  () => [
    props.show,
    categoryEnabled.value,
    dirUserModified.value,
    activeTab.value,
    form.value.uris,
    form.value.out,
    form.value.media,
    form.value.uriRequestContexts,
    selectedItem.value,
    preferenceStore.config.fileCategories,
    preferenceStore.config.dir,
  ],
  async (_, __, onCleanup) => {
    let current = true
    onCleanup(() => {
      current = false
    })
    categoryMatches.value = new Map()
    if (!props.show || !categoryEnabled.value || dirUserModified.value) return
    try {
      let matches: Map<string, { label: string; directory: string }>
      if (activeTab.value === ADD_TASK_TYPE.TORRENT) {
        const category = await resolveSelectedTorrentCategory()
        matches = category ? new Map([[category.directory, category]]) : new Map()
      } else {
        matches = await resolveCategoryMatches()
      }
      if (current) categoryMatches.value = matches
    } catch (error) {
      logger.warn('AddTask.categoryPreview', getErrorMessage(error))
    }
  },
  { deep: true },
)

const categoryMatchPreview = computed(() => {
  const matched = categoryMatches.value
  if (matched.size !== 1) return undefined
  return matched.values().next().value
})

const displayedDir = computed(() => {
  if (dirUserModified.value || rememberedDirectory.value) return form.value.dir
  return categoryMatchPreview.value?.directory ?? form.value.dir
})

const space = useFreeSpace(
  displayedDir,
  computed(() => knownBatchSize(batch.value) + knownUriSize.value),
)

const categoryPreviewText = computed(() => {
  if (!categoryEnabled.value) return ''
  if (dirUserModified.value) return t('task.category-hint-overridden')

  if (activeTab.value === ADD_TASK_TYPE.TORRENT) {
    if (!selectedItem.value) return t('task.category-hint-active')
    const matched = categoryMatchPreview.value
    return matched ? t('task.category-match-single', { category: matched.label }) : t('task.category-match-none')
  }

  const uris = normalizeUriLines(form.value.uris).filter((uri) => !isMagnetUri(uri))
  if (uris.length === 0) return t('task.category-hint-active')

  const matched = categoryMatchPreview.value
  if (matched) return t('task.category-match-single', { category: matched.label })

  const matchedSize = categoryMatches.value.size
  if (matchedSize === 0) return t('task.category-match-none')
  if (matchedSize > 1) return t('task.category-match-multiple')
  return t('task.category-match-none')
})

/** Handles user manually editing the dir field. */
function onDirInput(value: string) {
  form.value.dir = value
  // Empty = user hasn't specified a custom path (auto-classification will handle it).
  // Non-empty = explicit user override, classification rules will be skipped.
  dirUserModified.value = value.trim().length > 0
}

// ── Lifecycle ───────────────────────────────────────────────────────

// A held browser download that was not confirmed in time went back to the
// browser; adding it now would download it twice.
function withdrawRequest(id: string) {
  draftRequestIds.delete(id)
  const before = batch.value.length
  appStore.pendingBatch = batch.value.filter((item) => item.browserContext?.requestId !== id)
  const contexts = form.value.uriRequestContexts ?? {}
  const withdrawn = new Set(Object.keys(contexts).filter((uri) => contexts[uri]?.requestId === id))
  if (withdrawn.size > 0) {
    form.value.uriRequestContexts = Object.fromEntries(Object.entries(contexts).filter(([uri]) => !withdrawn.has(uri)))
    form.value.uris = form.value.uris
      .split('\n')
      .filter((line) => !withdrawn.has(line.trim()))
      .join('\n')
  }
  if (withdrawn.size > 0 || appStore.pendingBatch.length !== before) message.info(t('task.browser-kept-download'))
}

let unlistenWithdrawn: UnlistenFn | null = null
onBeforeUnmount(() => unlistenWithdrawn?.())

async function syncWebDavTargets(resetToDefault: boolean): Promise<void> {
  try {
    const targets = await webdavStore.loadTargets()
    const def = preferenceStore.config.defaultWebDavTargetId || ''
    if (resetToDefault) {
      selectedWebDavTargetId.value = def && targets.some((item) => item.id === def) ? def : ''
    } else if (selectedWebDavTargetId.value && !targets.some((item) => item.id === selectedWebDavTargetId.value)) {
      selectedWebDavTargetId.value = ''
    }
  } catch {
    // Non-fatal: keep local folder destination available if WebDAV target list cannot be loaded.
  }
}

onMounted(async () => {
  void syncWebDavTargets(true)
  void buildInfo.load()
  void lan.refreshDevices()
  unlistenWithdrawn = await listen<{ id: string }>('downloads:handoff-expired', ({ payload }) =>
    withdrawRequest(payload.id),
  )
  if (!form.value.dir) {
    try {
      const resolvedDir = await resolveUserVisibleDownloadDir({ configuredDir: preferenceStore.config.dir })
      form.value.dir = resolvedDir.path
      logger.info('AddTask.dir', `resolved source=${resolvedDir.source} fallback=${resolvedDir.usedFallback}`)
    } catch (e) {
      logger.debug('AddTask.dir', e)
      form.value.dir = '~/Downloads'
    }
  }
})

// When dialog opens: resolve file items, flush URIs into textarea, auto-select tab
//
// Race-condition guard: the batch.length watcher may fire and drain pendingBatch
// BEFORE this async watcher finishes its clipboard read.  A simple `hasBatch`
// re-check fails because the batch is already empty by that point.  Instead we
// use a flag that the batch.length watcher sets synchronously whenever it writes
// to form.uris — the flag survives the drain and is visible after the await.
let batchDidWrite = false
// Keep receipt ownership even after editing/removing URLs or replacing their metadata.
const draftRequestIds = new Set<string>()
function rememberRequests(items: BatchItem[]) {
  for (const item of items) {
    const id = item.browserContext?.requestId
    if (id) draftRequestIds.add(id)
  }
}

/** Settles once the opened form holds what it was opened with. */
let opening: Promise<void> = Promise.resolve()

watch(
  () => props.show,
  (visible, _, onCleanup) => {
    opening = prepare(visible, onCleanup)
  },
  { immediate: true },
)

async function prepare(visible: boolean, onCleanup: (cleanup: () => void) => void) {
  let current = true
  onCleanup(() => {
    current = false
  })
  if (!visible) {
    batchDidWrite = false
    return
  }
  selectedBatchIndex.value = 0
  void syncWebDavTargets(true)

  if (hasBatch.value) {
    rememberRequests(batch.value)
    // The form opens on the tab for its items, before their files are read.
    switchTab(fileItems.value.length > 0 ? ADD_TASK_TYPE.TORRENT : ADD_TASK_TYPE.URI)
    // Resolve file-based items
    await localResolveUnresolvedItems()
    if (!current) return
    // Flush URI batch items into the editable textarea via normalized merge
    const uriItems = batch.value.filter((i) => i.kind === 'uri')
    if (uriItems.length > 0) {
      form.value.uris = mergeRawUriLines(
        form.value.uris,
        uriItems.map((i) => i.payload),
      )
      form.value.uriRequestContexts = {
        ...form.value.uriRequestContexts,
        ...Object.fromEntries(uriItems.flatMap((i) => (i.browserContext ? [[i.payload, i.browserContext]] : []))),
      }
      appStore.pendingBatch = batch.value.filter((i) => i.kind !== 'uri')
    }
  } else {
    // Only reset tab if batchWatcher hasn't already handled a programmatic
    // switch — otherwise we'd cause a rapid URI→TORRENT bounce that
    // confuses NTabs' animation direction.
    if (!batchDidWrite) switchTab(ADD_TASK_TYPE.URI)
    // No batch — check clipboard for URIs
    try {
      const { readText } = await import('@tauri-apps/plugin-clipboard-manager')
      const text = await readText()
      if (!current) return
      // Re-check: a deep-link/extension batch may have arrived and been
      // processed (and drained) during the async readText() gap.
      // `hasBatch` is unreliable here because batchWatcher drains
      // pendingBatch after writing — use the flag instead.
      if (batchDidWrite) return
      if (text && detectResource(text, preferenceStore.config.clipboard)) {
        // The main window must not offer this link again once it is here (#751).
        void invoke('clipboard_offer', { text }).catch(() => {})
        // Copied .torrent links open their file lists at once (#737).
        const lines = normalizeUriLines(text)
        if (preferenceStore.config.bittorrentEnabled && lines.length > 0 && lines.every(isRemoteTorrentSource)) {
          appStore.enqueueBatch(lines.map((url) => createBatchItem('torrent', url)))
        } else {
          form.value.uris = text.trim()
        }
      }
    } catch (e) {
      logger.debug('AddTask.readClipboard', e)
    }
  }
}

// Watch for new batch items added while dialog is already open (drag-drop, deep link).
// Merge incoming requests without dropping the current draft or its receipts.
watch(
  () => batch.value.length,
  async (newLen, oldLen) => {
    if (!props.show || newLen <= oldLen) return
    // Snapshot newly arrived items before any drain/resolve mutates the batch.
    rememberRequests(batch.value)
    const newlyArrived = batch.value.slice(oldLen)
    const uriItems = batch.value.filter((i) => i.kind === 'uri')
    if (uriItems.length > 0) {
      batchDidWrite = true
      form.value.uris = mergeRawUriLines(
        form.value.uris,
        uriItems.map((i) => i.payload),
      )
      form.value.uriRequestContexts = {
        ...form.value.uriRequestContexts,
        ...Object.fromEntries(uriItems.flatMap((i) => (i.browserContext ? [[i.payload, i.browserContext]] : []))),
      }
      syncPendingExternalMetadata()
      appStore.pendingBatch = batch.value.filter((i) => i.kind !== 'uri')
    }
    // Auto-switch tab SYNCHRONOUSLY (before any await) so NTabs computes
    // the correct slide direction in the same render tick.
    const hasNewFiles = newlyArrived.some((i) => i.kind !== 'uri')
    const hasNewUris = newlyArrived.some((i) => i.kind === 'uri')
    if (hasNewFiles) {
      switchTab(ADD_TASK_TYPE.TORRENT)
    } else if (hasNewUris) {
      switchTab(ADD_TASK_TYPE.URI)
    }
    // Resolve file metadata asynchronously (doesn't affect tab choice).
    await localResolveUnresolvedItems()
  },
)

// ── File resolution (delegated to useAddTaskFileOps) ────────────────

async function localResolveUnresolvedItems() {
  await resolveUnresolvedItems(batch.value, t, getDownloadProxy(preferenceStore.config.proxy))
}

async function chooseTorrentFile() {
  await chooseTorrentFileImpl({
    t,
    batch,
    fileItems,
    selectedBatchIndex,
    setPendingBatch: (items) => {
      appStore.pendingBatch = items
    },
    showWarning: (msg) => message.warning(msg),
  })
}

async function retryTorrent(item: BatchItem) {
  await retryTorrentInspection(item, t, getDownloadProxy(preferenceStore.config.proxy))
}

async function chooseDirectory() {
  try {
    const selected = isAndroid.value
      ? await chooseAndroidDirectory()
      : await openDialog({ directory: true, defaultPath: displayedDir.value || undefined })
    if (typeof selected === 'string' && selected.trim()) {
      form.value.dir = selected
      dirUserModified.value = selected.trim().length > 0
    }
  } catch (e) {
    logger.debug('AddTask.chooseDirectory', e)
  }
}

function onDirectorySelect(dir: string) {
  form.value.dir = dir
  dirUserModified.value = dir.trim().length > 0
}

function onUserAgentInput(value: string) {
  userAgentManuallyEdited.value = true
  form.value.userAgent = value
}

function selectUserAgentProfile(profile: UserAgentProfile) {
  userAgentManuallyEdited.value = true
  form.value.userAgent = profile.value
  preferenceStore.recordRecentUserAgentProfile(profile.id)
}

async function removeBatchItem(item: BatchItem) {
  if (submitting.value) return
  try {
    if (item.browserContext?.requestId) await invoke('cancel_download_request', { id: item.browserContext.requestId })
  } catch (error) {
    message.error(getErrorMessage(error))
    return
  }
  appStore.pendingBatch = batch.value.filter((i) => i !== item)
  selectedBatchIndex.value = Math.min(selectedBatchIndex.value, Math.max(0, fileItems.value.length - 1))
}

// ── Submit ───────────────────────────────────────────────────────────

async function handleClose(userDismiss = true) {
  if (submitting.value && userDismiss) return
  {
    const ids = new Set<string>(draftRequestIds)
    for (const id of [
      ...batch.value.map((item) => item.browserContext),
      ...Object.values(form.value.uriRequestContexts ?? {}),
    ].flatMap((context) => (context?.requestId ? [context.requestId] : [])))
      ids.add(id)
    try {
      await Promise.all([...ids].map((id) => invoke('cancel_download_request', { id })))
    } catch (error) {
      message.error(getErrorMessage(error))
      return
    }
  }
  draftRequestIds.clear()
  emit('close')
}

/** Empties the form for the next showing; the window does so once it is hidden. */
function reset() {
  Object.assign(form.value, {
    uris: '',
    out: '',
    userAgent: '',
    authorization: '',
    httpAuthUsername: '',
    httpAuthPassword: '',
    saveHttpAuth: true,
    referer: '',
    cookie: '',
    customProxyUsername: '',
    customProxyPassword: '',
    requestHeaders: [],
    uriRequestContexts: {},
    speedLimit: '',
    checksum: '',
  })
  targetDevice.value = 'local'
  const defWebDav = preferenceStore.config.defaultWebDavTargetId || ''
  selectedWebDavTargetId.value = defWebDav && webdavStore.targets.some((item) => item.id === defWebDav) ? defWebDav : ''
  syncDefaultTaskProxy()
  userAgentManuallyEdited.value = false
  submitting.value = false
  selectedBatchIndex.value = 0
  submitError.value = null
}

type DuplicateChoice = 'skip' | 'add' | 'cancel'

interface DuplicateSkipResult {
  /** URIs that must not be submitted. */
  skip: Set<string>
  /** Number of duplicate entries filtered before creation. */
  count: number
}

function askDuplicateChoice(duplicates: DuplicateTask[]): Promise<DuplicateChoice> {
  const shown = duplicates.slice(0, 5).map((task) => task.name)
  if (duplicates.length > shown.length)
    shown.push(t('task.duplicate-more', { count: duplicates.length - shown.length }))
  return new Promise((resolve) => {
    let settled = false
    const settle = (choice: DuplicateChoice) => {
      if (!settled) resolve(choice)
      settled = true
    }
    dialog.warning({
      title: t('task.duplicate-title'),
      content: `${t('task.duplicate-message', { count: duplicates.length })}\n${shown.join('\n')}`,
      contentStyle: { whiteSpace: 'pre-line', wordBreak: 'break-all' },
      positiveText: t('task.duplicate-skip'),
      negativeText: t('task.duplicate-add-anyway'),
      // The add-task window is a full-screen modal on Android (z-index 9999);
      // this keeps the confirmation above it and above engine banners.
      zIndex: 12000,
      autoFocus: false,
      onPositiveClick: () => settle('skip'),
      onNegativeClick: () => settle('add'),
      onClose: () => settle('cancel'),
      onMaskClick: () => settle('cancel'),
      onAfterLeave: () => settle('cancel'),
    })
  })
}

/** Counts repeated URI/option entries in the editable input. */
function duplicateInputCount(): number {
  const seen = new Set<string>()
  let duplicates = 0
  for (const entry of parseAria2Input(form.value.uris).entries) {
    const optionKey = JSON.stringify(entry.options)
    for (const uri of entry.uris) {
      const key = `${uri}\u0000${optionKey}`
      if (seen.has(key)) duplicates++
      else seen.add(key)
    }
  }
  return duplicates
}

/**
 * Filters duplicate sources before anything is created. Existing tasks and
 * repeated lines in the same paste are both skipped; torrrent batch items are
 * handled by the engine's own duplicate-add response.
 */
async function duplicatesToSkip(): Promise<DuplicateSkipResult | null> {
  const uris = normalizeUriLines(form.value.uris)
  const inputDuplicates = duplicateInputCount()
  if (uris.length === 0) return { skip: new Set(), count: inputDuplicates }
  let duplicates: DuplicateTask[]
  try {
    duplicates = await findDuplicateTasks(uris)
  } catch (error) {
    logger.warn('AddTask.duplicates', getErrorMessage(error))
    return { skip: new Set(), count: inputDuplicates }
  }
  if (duplicates.length === 0) return { skip: new Set(), count: inputDuplicates }
  const choice = await askDuplicateChoice(duplicates)
  if (choice === 'cancel') return null
  const shouldSkip = choice === 'skip'
  return {
    skip: new Set(shouldSkip ? duplicates.map((task) => task.uri) : []),
    count: inputDuplicates + (shouldSkip ? duplicates.length : 0),
  }
}

/** Sends every URI to the paired device; nothing is created locally. */
async function submitToDevice(deviceId: string): Promise<void> {
  const target = lan.devices.find((device) => device.id === deviceId)
  if (!target?.online) {
    message.warning(t('task.remote-target-offline'))
    submitting.value = false
    return
  }
  const uris = normalizeUriLines(form.value.uris)
  const singleName = uris.length === 1 ? outputName().trim() : ''
  for (const url of uris) {
    await lan.handoff(deviceId, url, singleName || null)
  }
  message.success(t('task.handoff-sent', { device: selectedDeviceName.value }))
  await handleClose(false)
  emit('submitted')
}

async function downloadResource(item: Resource) {
  if (submitting.value || hasBatch.value || form.value.uris.trim() || targetDevice.value !== 'local') return
  if (!isMagnetUri(item.url) && (item.type.toLowerCase() === 'torrent' || isRemoteTorrentSource(item.url))) {
    if (!preferenceStore.config.bittorrentEnabled) {
      message.error(t('task.bittorrent-disabled'))
      return
    }
    appStore.enqueueBatch([createBatchItem('torrent', item.url)])
    return
  }
  form.value.uris = item.url
  await handleSubmit()
}

async function handleSubmit() {
  if (submitting.value || !canSubmit.value) return
  submitting.value = true
  submitError.value = null

  try {
    // Validate custom proxy before building options
    if (form.value.proxyMode === 'manual' && form.value.customProxy) {
      if (!isValidAria2ProxyUrl(form.value.customProxy)) {
        message.error(t('preferences.invalid-proxy-url'), { closable: true })
        submitting.value = false
        return
      }
    }

    const outsideOut = invalidInputOut(form.value.uris)
    if (outsideOut !== undefined) {
      message.error(t('task.input-out-outside', { out: outsideOut }), { closable: true })
      submitting.value = false
      return
    }

    if (activeTab.value === ADD_TASK_TYPE.URI && targetDevice.value !== 'local') {
      await submitToDevice(targetDevice.value)
      return
    }

    if (
      !preferenceStore.config.bittorrentEnabled &&
      (fileItems.value.length > 0 || normalizeUriLines(form.value.uris).some(isMagnetUri))
    ) {
      message.error(t('task.bittorrent-disabled'), { closable: true })
      submitting.value = false
      return
    }

    const duplicateResult = await duplicatesToSkip()
    if (!duplicateResult) {
      submitting.value = false
      return
    }
    const skipped = duplicateResult.skip

    // When dir field is empty (user left it blank for auto-classification),
    // fall back to the global default dir so aria2 always has a valid path.
    const effectiveForm = {
      ...requestForm(),
      out: outputName(),
      checksum: checksumAvailable.value ? form.value.checksum : '',
    }
    const options = buildEngineOptions(effectiveForm)
    const fileCategory = {
      enabled: preferenceStore.config.fileCategoryEnabled && !dirUserModified.value && !rememberedDirectory.value,
      categories: preferenceStore.config.fileCategories,
      nameOf: announcedName,
    }
    let manualResult: ManualUriSubmitResult = { submittedTaskNames: [], magnetGids: [], magnetFailures: [] }

    if (isWebDavTargetSelected.value) {
      const check = validateWebDavUriInput(form.value.uris)
      if (!check.valid || !check.uri) {
        message.error(t('webdav.single-file-only-warning'), { closable: true })
        submitting.value = false
        return
      }
      const handoffRequestId = form.value.uriRequestContexts?.[check.uri]?.requestId
      await webdavStore.addUriToTarget([check.uri], options, selectedWebDavTargetId.value, handoffRequestId)
      if (handoffRequestId) {
        draftRequestIds.delete(handoffRequestId)
      }
      const displayName = outputName().trim() || extractDecodedFilename(check.uri) || check.uri
      manualResult.submittedTaskNames.push(displayName)
    } else {
      if (hasBatch.value) {
        await submitBatchItems(batch.value, options, taskStore, fileCategory)
      }
      if (form.value.uris.trim()) {
        manualResult = await submitManualUris(effectiveForm, taskStore, fileCategory, skipped)
      }
    }

    const failedCount = batch.value.filter((i) => i.status === 'failed').length + manualResult.magnetFailures.length
    if (failedCount > 0) {
      const failedItem = batch.value.find((item) => item.status === 'failed' && item.error)
      const magnetFailure = manualResult.magnetFailures[0]
      submitError.value = {
        raw: failedItem?.error || magnetFailure?.error || t('task.error-friendly-unknown'),
        url: failedItem?.source || magnetFailure?.uri || '',
      }
      message.warning(`${failedCount} ${t('task.failed') || 'failed'}`, { closable: true })
    } else {
      // ── Collect task names before the window closes and clears the form ──
      const taskNames: string[] = []
      for (const item of batch.value) {
        if (item.status === 'submitted') {
          taskNames.push(item.displayName)
        }
      }
      taskNames.push(...manualResult.submittedTaskNames)
      const allUris = normalizeUriLines(form.value.uris)
      const magnetUris = allUris.filter(isMagnetUri)
      for (let i = 0; i < manualResult.magnetGids.length; i++) {
        const dn = magnetUris[i] ? extractMagnetDisplayName(magnetUris[i]) : ''
        taskNames.push(dn || t('task.magnet-task'))
      }

      if (effectiveForm.saveHttpAuth && effectiveForm.httpAuthUsername.trim()) {
        const firstHttpUri = normalizeUriLines(effectiveForm.uris).find((uri) => /^https?:\/\//i.test(uri))
        if (firstHttpUri) {
          try {
            await httpAuthStore.saveCredential({
              url: firstHttpUri,
              username: effectiveForm.httpAuthUsername,
              password: effectiveForm.httpAuthPassword,
            })
            message.success(t('task.task-http-auth-saved'))
          } catch (err) {
            logger.warn('AddTask.httpAuth', `credential save failed: ${err}`)
          }
        }
      }

      if (duplicateResult.count > 0) {
        dialog.info({
          title: t('task.duplicate-skipped-title'),
          content: t('task.duplicate-skipped-message', { count: duplicateResult.count }),
          positiveText: t('app.close'),
          zIndex: 12000,
        })
      }
      const effectiveDir = effectiveForm.dir.trim()
      if (!isWebDavTargetSelected.value && dirUserModified.value && preferenceStore.config.rememberSaveLocation) {
        preferenceStore.updatePreference({ lastSaveLocation: effectiveDir })
        await preferenceStore.savePreference()
      }
      await handleClose(false)

      // Recent directories follow successful submissions.

      if (!isWebDavTargetSelected.value && effectiveDir) {
        preferenceStore.recordHistoryDirectory(effectiveDir)
      }

      // ── Start notification (aggregated) ────────────────────────
      handleTaskStart(taskNames, {
        messageInfo: message.info,
        t,
      })

      emit('submitted')
    }
  } catch (e: unknown) {
    const category = classifySubmitError(e)
    const errMsg = getErrorMessage(e, {
      fallback: t('task.error-unknown'),
      labels: { Aria2: t('task.error-aria2-next') },
    })
    logger.error('AddTask.submit', e)
    if (category === 'engine-not-ready') {
      message.error(t('app.engine-not-ready'), { closable: true })
    } else if (category === 'duplicate') {
      message.warning(errMsg, { closable: true })
    } else {
      submitError.value = { raw: errMsg, url: firstRegularUri.value || form.value.uris.trim().split(/\r?\n/)[0] || '' }
      message.error(errMsg, { closable: true })
    }
  } finally {
    submitting.value = false
  }
}

// The card takes its natural height, up to the cap the add window sets once it
// knows the screen. Until then it is not capped at all: the window measures it
// while hidden, when WebKitGTK reports a viewport of almost no height, so
// `100vh` would collapse it. A window without a margin also has the card fill it.
const cardStyle = {
  minHeight: 'var(--add-window-min-height, auto)',
  maxHeight: 'var(--add-window-max-height, none)',
  display: 'flex',
  flexDirection: 'column',
  borderRadius: '0',
  border: 'none',
  background: 'transparent',
}

defineExpose({ dismiss: () => handleClose(), reset, prepared: () => opening })
</script>

<template>
  <div class="add-task-window">
    <NCard
      class="add-task-card"
      :style="cardStyle"
      :content-style="{ flex: '1', minHeight: '0', overflowY: 'auto', overflowX: 'hidden' }"
      :segmented="{ footer: true }"
    >
      <NForm label-placement="left" label-width="110px">
        <NTabs
          ref="tabsRef"
          class="add-task-tabs"
          data-reveal="1"
          :value="activeTab"
          type="line"
          animated
          @update:value="activateTab"
        >
          <!-- ── URI Tab ──────────────────────────────────────── -->
          <NTabPane :name="ADD_TASK_TYPE.URI">
            <template #tab>
              <span class="add-task-tab">
                <NIcon :size="18"><LinkOutline /></NIcon>
                <span>{{ t('task.uri-task') || 'URL' }}</span>
              </span>
            </template>
            <div class="tab-pane-content">
              <AiSearch
                v-if="
                  props.show &&
                  preferenceStore.config.aiDownloadEnabled &&
                  targetDevice === 'local' &&
                  !hasBatch &&
                  !form.uris.trim() &&
                  !submitting
                "
                :dir="preferenceStore.config.dir"
                @download="downloadResource"
              />
              <NFormItem :show-label="false" style="margin-bottom: 0">
                <div class="uri-input-shell">
                  <NInput
                    v-model:value="form.uris"
                    class="uri-input"
                    type="textarea"
                    :rows="5"
                    :placeholder="t('task.uri-task-tips') || 'One URL per line'"
                  />
                  <div class="uri-input-toolbar">
                    <NButton size="small" quaternary :disabled="submitting" @click="pasteUrisFromClipboard">
                      <template #icon>
                        <NIcon><ClipboardOutline /></NIcon>
                      </template>
                      {{ t('task.paste') }}
                    </NButton>
                    <NButton size="small" quaternary :disabled="submitting || !form.uris" @click="clearUriInput">
                      <template #icon>
                        <NIcon><CloseCircleOutline /></NIcon>
                      </template>
                      {{ t('task.clear') }}
                    </NButton>
                    <NButton
                      v-if="mirrorMatchCount > 0"
                      size="small"
                      secondary
                      type="info"
                      :loading="probingMirror"
                      :disabled="submitting"
                      @click="switchUriToFastestMirror"
                    >
                      {{ t('mirror.switch-in-add-task') }}
                    </NButton>
                    <span v-if="uriTaskCount" class="uri-task-count">
                      {{ t('task.uri-task-count', { count: uriTaskCount }) }}
                    </span>
                  </div>
                </div>
              </NFormItem>
            </div>
          </NTabPane>

          <!-- ── Torrent Tab ─────────────────────────────────── -->
          <NTabPane :name="ADD_TASK_TYPE.TORRENT" :disabled="!preferenceStore.config.bittorrentEnabled">
            <template #tab>
              <span class="add-task-tab">
                <NIcon :size="18"><CloudUploadOutline /></NIcon>
                <span>{{ t('task.torrent-task') || 'Torrent' }}</span>
              </span>
            </template>
            <div v-motion-auto-animate="{ duration: 200, easing: 'ease-out' }" class="tab-pane-content">
              <!-- Torrent panel: animated batch list + file detail -->
              <div v-if="fileItems.length > 0" class="torrent-panel">
                <!-- Batch list with AutoAnimate transitions -->
                <div v-motion-auto-animate="{ duration: 200, easing: 'ease-out' }" class="batch-list">
                  <div
                    v-for="(item, idx) in fileItems"
                    :key="item.id"
                    class="batch-item"
                    :class="{ 'batch-item-selected': idx === selectedBatchIndex }"
                    @click="selectedBatchIndex = idx"
                  >
                    <div class="batch-item-main">
                      <NEllipsis :style="{ maxWidth: '100%', minWidth: 0, flex: 1 }">{{ item.displayName }}</NEllipsis>
                      <NSpace :size="4" align="center" :wrap="false">
                        <NTag type="info" size="small" :bordered="false">
                          {{ t('task.torrent-task') }}
                        </NTag>
                        <NButton quaternary size="tiny" @click.stop="removeBatchItem(item)">✕</NButton>
                      </NSpace>
                    </div>
                  </div>
                </div>

                <!-- Add more files button -->
                <NButton size="small" dashed block style="margin-top: 6px" @click="chooseTorrentFile">
                  <template #icon>
                    <NIcon><CloudUploadOutline /></NIcon>
                  </template>
                  {{ t('task.select-torrent') || 'Select torrent files' }}
                </NButton>

                <!-- Files read after the panel shows open beneath it instead of pushing it taller at once. -->
                <div
                  class="height-collapse"
                  :class="{
                    'height-collapse--open': selectedItem?.inspectionState === 'failed' || !!selectedItem?.torrentMeta,
                  }"
                >
                  <div class="height-collapse__inner">
                    <Transition name="content-fade" mode="out-in">
                      <div
                        v-if="selectedItem?.inspectionState === 'failed'"
                        :key="`${selectedItem.id}-failed`"
                        class="torrent-inspection-error"
                      >
                        <span>{{ selectedItem.error }}</span>
                        <NButton size="tiny" type="primary" ghost @click="retryTorrent(selectedItem)">
                          {{ t('app.retry') }}
                        </NButton>
                      </div>
                      <div
                        v-else-if="selectedItem?.torrentMeta"
                        :key="selectedItem.id"
                        class="torrent-inspection-result"
                      >
                        <BtFileSelector
                          v-model:selected-indices="selectedFileIndices"
                          :files="selectedTorrentFiles"
                          :max-height="180"
                        />
                      </div>
                    </Transition>
                  </div>
                </div>
              </div>

              <!-- Upload zone: shown when no torrents loaded -->
              <div v-if="fileItems.length === 0" class="torrent-upload-zone" @click="chooseTorrentFile">
                <NIcon :size="28" :depth="3"><CloudUploadOutline /></NIcon>
                <span class="torrent-upload-text">
                  {{ t('task.select-torrent') || 'Click to choose a local .torrent file' }}
                </span>
              </div>
            </div>
          </NTabPane>
        </NTabs>

        <NFormItem
          v-if="activeTab !== ADD_TASK_TYPE.TORRENT && buildInfo.info.lan"
          class="handoff-target"
          :label="t('task.handoff-target') + ':'"
        >
          <NSelect
            v-model:value="targetDevice"
            :options="deviceOptions"
            :render-label="renderDeviceLabel"
            :disabled="submitting"
            @update:show="onDeviceMenuToggle"
          />
        </NFormItem>

        <!-- ── Download settings: always visible ──────────────── -->
        <div class="download-settings" data-reveal="2">
          <NFormItem v-if="activeTab !== ADD_TASK_TYPE.TORRENT" :label="t('task.task-out') + ':'">
            <NInputGroup>
              <NInput v-model:value="filename" :placeholder="t('task.task-out-tips')" :autofocus="false">
                <template v-if="singleSize !== null || sizingSingle" #suffix>
                  <Transition name="content-fade" mode="out-in">
                    <NSpin v-if="sizingSingle" key="sizing" :size="12" class="filename-size" />
                    <span v-else-if="singleSize !== null" key="size" class="filename-size">{{
                      bytesToSize(singleSize)
                    }}</span>
                  </Transition>
                </template>
              </NInput>
              <NButton :disabled="!canResolveFilename || resolvingFilename" @click="resolveFilename">{{
                t('task.refresh-download')
              }}</NButton>
            </NInputGroup>
          </NFormItem>
          <NFormItem v-if="!remoteTarget && webdavStore.hasTargets" :label="t('webdav.destination-label') + ':'">
            <div style="width: 100%">
              <NSelect v-model:value="selectedWebDavTargetId" :options="webdavTargetOptions" :disabled="submitting" />
              <NAlert v-if="webdavGuardError" type="warning" class="space-alert" :show-icon="true">
                {{ webdavGuardError }}
              </NAlert>
            </div>
          </NFormItem>
          <NFormItem v-if="!remoteTarget && !isWebDavTargetSelected" :label="dirLabel + ':'">
            <div style="width: 100%">
              <NInputGroup>
                <NInput
                  :value="displayedDir"
                  style="flex: 1"
                  :placeholder="categoryEnabled ? t('task.category-dir-placeholder') : ''"
                  @update:value="onDirInput"
                />
                <NButton :title="t('app.choose-folder')" @click="chooseDirectory">
                  <template #icon>
                    <NIcon><FolderOpenOutline /></NIcon>
                  </template>
                </NButton>
                <DirectoryPopover @select="onDirectorySelect" />
              </NInputGroup>
              <div class="height-collapse" :class="{ 'height-collapse--open': !!categoryPreviewText }">
                <div class="height-collapse__inner">
                  <Transition name="category-hint" mode="out-in">
                    <div v-if="categoryPreviewText" :key="categoryPreviewText" class="category-hint-text">
                      ⓘ {{ categoryPreviewText }}
                    </div>
                  </Transition>
                </div>
              </div>
              <NAlert v-if="space.short.value" class="space-alert" type="error" :show-icon="true">
                {{ space.text.value }}
              </NAlert>
              <div v-else-if="space.text.value" class="space-hint">
                {{ space.text.value }}
              </div>
            </div>
          </NFormItem>
          <div v-else class="handoff-location-hint">
            <NIcon :size="16"><InformationCircleOutline /></NIcon>
            <span>{{ t('task.handoff-dir-hint', { device: selectedDeviceName }) }}</span>
          </div>
          <div v-if="remoteTarget" class="handoff-location-hint">
            <NIcon :size="16"><InformationCircleOutline /></NIcon>
            <span>{{ t('task.handoff-advanced-unavailable') }}</span>
          </div>
          <AdvancedOptions
            v-else
            v-model:show="showAdvanced"
            v-model:authorization="form.authorization"
            v-model:http-auth-username="form.httpAuthUsername"
            v-model:http-auth-password="form.httpAuthPassword"
            v-model:save-http-auth="form.saveHttpAuth"
            v-model:referer="form.referer"
            v-model:cookie="form.cookie"
            v-model:proxy-mode="form.proxyMode"
            v-model:custom-proxy="form.customProxy"
            v-model:custom-proxy-username="form.customProxyUsername"
            v-model:custom-proxy-password="form.customProxyPassword"
            v-model:speed-limit="form.speedLimit"
            v-model:checksum="form.checksum"
            :follows-system-proxy="defaultTaskProxyMode() === 'system'"
            :checksum-available="checksumAvailable"
            :source-url="firstRegularUri"
            :user-agent="form.userAgent"
            :user-agent-source="userAgentSourceText"
            :user-agent-profiles="preferenceStore.config.userAgentProfiles"
            :user-agent-rules="preferenceStore.config.userAgentRules"
            :recent-user-agent-profile-ids="preferenceStore.config.recentUserAgentProfileIds"
            :media-mode="activeTab === ADD_TASK_TYPE.URI ? form.media?.mode : undefined"
            @update:media-mode="
              (mode) => {
                if (form.media) form.media.mode = mode
              }
            "
            @update:user-agent="onUserAgentInput"
            @select-user-agent-profile="selectUserAgentProfile"
          >
            <template #connections>
              <NFormItem
                :label="t('task.task-connections') + ':'"
                v-bind="configFieldProps('streamMaxConnections', form.streamMaxConnections)"
              >
                <NInputNumber
                  v-model:value="form.streamMaxConnections"
                  :min="constraint('streamMaxConnections').min"
                  :max="siteCap?.maxConnectionPerServer ?? constraint('streamMaxConnections').max"
                  style="width: 120px"
                />
                <NText v-if="siteCap" depth="3" class="site-rule-note">
                  {{ t('task.ua-source-rule', { host: siteCap.hostPattern }) }}
                </NText>
              </NFormItem>
            </template>
          </AdvancedOptions>
        </div>
      </NForm>
      <FriendlyErrorNotice
        v-if="submitError"
        class="add-task-error"
        :raw="submitError.raw"
        :url="submitError.url"
        source="add-task"
      />
      <template #footer>
        <NSpace justify="end" data-reveal="3">
          <NButton @click="() => handleClose()">{{ t('app.cancel') }}</NButton>
          <NButton
            data-testid="submit-button"
            type="primary"
            :loading="submitting"
            :disabled="!canSubmit"
            @click="handleSubmit"
          >
            {{ t('task.create') }}
          </NButton>
        </NSpace>
      </template>
    </NCard>
  </div>
</template>

<style scoped>
.filename-size {
  margin-left: 10px;
  color: var(--m3-on-surface-variant);
  font-size: var(--font-size-sm);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.site-rule-note {
  margin-left: 12px;
  font-size: 12px;
}

.add-task-tabs {
  padding-top: 12px;
  overflow: visible;
}

.add-task-tabs :deep(.n-tabs-nav) {
  overflow: visible;
}

.uri-input-shell {
  display: flex;
  flex-direction: column;
  gap: 6px;
  width: 100%;
}

.uri-input-toolbar {
  display: flex;
  align-items: center;
  gap: 4px;
  min-height: 44px;
}

.uri-input-toolbar :deep(.n-button) {
  min-height: 44px;
}

.uri-task-count {
  margin-left: auto;
  color: var(--m3-on-surface-variant);
  font-size: var(--font-size-sm);
  font-variant-numeric: tabular-nums;
}

.add-task-tab {
  display: inline-flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  min-width: 72px;
  line-height: 1.15;
}

/* Fixed-height tab panes prevent jitter when switching tabs.
 * URI textarea rows=5 ≈ 138px — keep both panes at same min-height. */
.tab-pane-content {
  min-height: 150px;
}

.uri-input :deep(.n-input__textarea-el) {
  white-space: pre-wrap;
  overflow-wrap: normal;
  word-break: break-all;
  hyphens: none;
}

/* ── Torrent panel ────────────────────────────────────────────────── */
.torrent-panel {
  margin-bottom: 12px;
  padding: 12px;
  border-radius: var(--radius-md);
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-container-low);
}

/* ── Batch list ───────────────────────────────────────────────────── */
.batch-list {
  border-radius: var(--radius-sm);
  border: 1px solid var(--m3-outline-variant);
  overflow: hidden;
}

.torrent-inspection-result,
.torrent-inspection-error {
  margin-top: 8px;
}

.torrent-inspection-error {
  display: flex;
  min-height: 44px;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  color: var(--m3-error);
}

/* ── Upload zone (when no torrents) ───────────────────────────────── */
.torrent-upload-zone {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  min-height: 88px;
  padding: 12px;
  border: 1px dashed var(--m3-drop-zone-border);
  border-radius: var(--radius-md);
  cursor: pointer;
  transition: border-color 0.2s cubic-bezier(0.2, 0, 0, 1);
}
.torrent-upload-zone:hover {
  border-color: var(--m3-primary);
}
.torrent-upload-text {
  font-size: var(--font-size-sm);
  opacity: 0.6;
}

/* ── Download settings ────────────────────────────────────────────── */
.download-settings {
  margin-top: 4px;
}
</style>

<!-- Non-scoped: Vue Transition classes must NOT be scoped -->
<style>
/* ── Batch item base styles ───────────────────────────────────────── */
.batch-item {
  padding: 8px 12px;
  cursor: pointer;
  transition: background-color 0.15s;
}
.batch-item:hover {
  background: var(--m3-surface-container-high);
}
.batch-item-selected {
  background: var(--m3-surface-container-highest);
}
.batch-item + .batch-item {
  border-top: 1px solid var(--m3-outline-variant);
}
.batch-item-main {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

/* ── Phone layout: labels above fields give inputs the full width ── */
@media (max-width: 560px) {
  .add-task-card .n-form-item {
    display: flex;
    flex-direction: column;
    align-items: stretch;
  }
  .add-task-card .n-form-item-label {
    width: auto !important;
    padding-bottom: 4px;
    text-align: left;
  }
  .add-task-card .n-form-item-blank {
    width: 100%;
  }
  .add-task-card .n-form-item-label__text {
    white-space: normal;
  }
}

/* ── Content crossfade (file detail switching) ────────────────────── */
.content-fade-enter-active {
  transition: opacity 0.2s cubic-bezier(0.2, 0, 0, 1);
}
.content-fade-leave-active {
  transition: opacity 0.15s cubic-bezier(0.3, 0, 0.8, 0.15);
}
.content-fade-enter-from,
.content-fade-leave-to {
  opacity: 0;
}

/* ── Height collapse: content that appears opens up instead of popping in ── */
.height-collapse {
  display: grid;
  grid-template-rows: 0fr;
  transition: grid-template-rows 0.35s cubic-bezier(0.2, 0, 0, 1);
}
.height-collapse--open {
  grid-template-rows: 1fr;
}
.height-collapse__inner {
  overflow: hidden;
}

/* ── Category hint below dir field ────────────────────────────────── */
.category-hint-text,
.space-hint {
  font-size: var(--font-size-sm);
  color: var(--n-text-color-3);
  margin-top: 4px;
  padding-left: 2px;
}
.space-hint--short {
  color: var(--m3-warning);
}
.space-alert {
  margin-top: 8px;
}
.add-task-error {
  margin-top: 12px;
}
.category-hint-enter-active {
  transition:
    opacity 0.25s cubic-bezier(0.2, 0, 0, 1),
    transform 0.25s cubic-bezier(0.2, 0, 0, 1);
}
.category-hint-leave-active {
  transition:
    opacity 0.15s cubic-bezier(0.3, 0, 0.8, 0.15),
    transform 0.15s cubic-bezier(0.3, 0, 0.8, 0.15);
}
.category-hint-enter-from,
.category-hint-leave-to {
  opacity: 0;
  transform: translateY(-4px);
}

/* NSelect teleports its menu to body, so these styles stay unscoped. */
.handoff-location-hint {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 10px 12px;
  color: var(--m3-on-surface-variant);
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--radius-sm);
  font-size: 13px;
}
.handoff-location-hint .n-icon {
  flex: none;
  margin-top: 2px;
}
.device-option {
  display: grid;
  grid-template-columns: 34px minmax(0, 1fr) 10px;
  gap: 10px;
  align-items: center;
  min-height: 44px;
  padding: 4px 2px;
}
.device-option__icon {
  display: grid;
  width: 34px;
  height: 34px;
  place-items: center;
  color: var(--m3-on-surface-variant);
  background: var(--m3-surface-container-high);
  border-radius: 10px;
}
.device-option__copy {
  display: grid;
  gap: 1px;
  min-width: 0;
}
.device-option__name,
.device-option__meta {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.device-option__name {
  font-size: var(--font-size-sm);
}
.device-option__meta {
  color: var(--m3-on-surface-variant);
  font-size: 11px;
}
.device-option__dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--m3-outline);
}
.device-option__dot.online {
  background: color-mix(in srgb, var(--m3-primary) 62%, var(--m3-outline));
}
.device-option--offline {
  opacity: 0.58;
}
</style>
