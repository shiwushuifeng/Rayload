/* Rayload floating Speedometer overlay.
 *
 * Mirrors the in-app v1.0.1 Speedometer capsule, its 100dp edge-docked speed
 * chip, and its centered status panel. Loaded by the native Android WebView
 * outside Tauri and synced with the app's live M3 light/dark palette.
 */
(function () {
  'use strict'

  const bridge = window.RayloadOverlay || null
  const capsule = document.getElementById('capsule')
  const panel = document.getElementById('panel')
  const taskProgress = document.getElementById('taskProgress')
  const taskList = document.getElementById('taskList')
  const sessionBlock = document.getElementById('sessionBlock')
  const countsAndQualityBlock = document.getElementById('countsAndQualityBlock')
  const activeCell = document.getElementById('activeCell')
  const waitingCell = document.getElementById('waitingCell')
  const progressCell = document.getElementById('progressCell')
  const qualityCell = document.getElementById('qualityCell')
  const currentBlock = document.getElementById('currentBlock')
  const historyBlock = document.getElementById('historyBlock')
  const lanDevicesBlock = document.getElementById('lanDevicesBlock')
  const lanPeersList = document.getElementById('lanPeersList')
  const lanPeersEmpty = document.getElementById('lanPeersEmpty')
  const quickActionsBlock = document.getElementById('quickActionsBlock')
  const speedLimitBlock = document.getElementById('speedLimitBlock')
  const taskListBlock = document.getElementById('taskListBlock')
  const engineActionsBlock = document.getElementById('engineActionsBlock')
  const state = {
    data: null,
    optimisticPatch: null,
    optimisticUntil: 0,
    expanded: false,
    limitExpanded: false,
    restarting: false,
    dragging: false,
    moved: false,
    downX: 0,
    downY: 0,
    lastScreenX: 0,
    lastScreenY: 0,
    lastWidth: 0,
    lastHeight: 0,
    collapsed: false,
    side: 'left',
  }

  const PALETTE_MAP = [
    ['surface', '--m3-surface'],
    ['surfaceContainerLowest', '--m3-surface-container-lowest'],
    ['surfaceContainerLow', '--m3-surface-container-low'],
    ['surfaceContainer', '--m3-surface-container'],
    ['surfaceContainerHigh', '--m3-surface-container-high'],
    ['surfaceContainerHighest', '--m3-surface-container-highest'],
    ['onSurface', '--m3-on-surface'],
    ['onSurfaceVariant', '--m3-on-surface-variant'],
    ['outline', '--m3-outline'],
    ['outlineVariant', '--m3-outline-variant'],
    ['primary', '--m3-primary'],
    ['onPrimary', '--m3-on-primary'],
    ['tertiary', '--m3-tertiary'],
    ['error', '--m3-error'],
    ['statusSuccess', '--m3-status-success'],
    ['statusWaiting', '--m3-status-waiting'],
  ]

  const EN = {
    live: 'LIVE STATUS',
    download: 'Download',
    upload: 'Upload',
    active: 'Active',
    waiting: 'Waiting',
    progress: 'Overall progress',
    pauseAll: 'Pause all',
    resumeAll: 'Resume all',
    open: 'Open Rayload',
    openShort: 'Open',
    close: 'Close',
    current: 'Current task',
    etaLeft: 'left',
    idle: 'Idle',
    paused: 'Paused',
    waitingState: 'Waiting',
    downloading: 'Downloading',
    downloaded: 'downloaded',
    remaining: 'remaining',
    today: 'Today',
    total: 'Total',
    completed: 'Completed',
    online: 'Online',
    offline: 'Offline',
    wifi: 'Wi-Fi',
    cellular: 'Mobile',
    connection: 'Connection',
    qualityIdle: 'Idle',
    qualityExcellent: 'Excellent',
    qualityGood: 'Good',
    qualityFair: 'Fair',
    qualityWeak: 'Weak',
    lanDevices: 'LAN devices',
    lanNone: 'No online devices',
    lanTasks: 'tasks',
    speedLimit: 'Speed limit',
    schedule: 'Scheduled limit',
    shutdown: 'Shutdown when complete',
    restartEngine: 'Restart engine',
    restartingEngine: 'Restarting...',
  }
  const ZH = {
    live: '实时状态',
    download: '下载',
    upload: '上传',
    active: '活动中',
    waiting: '等待中',
    progress: '总进度',
    pauseAll: '全部暂停',
    resumeAll: '全部继续',
    open: '打开 Rayload',
    openShort: '打开',
    close: '关闭',
    current: '当前任务',
    etaLeft: '剩余',
    idle: '空闲',
    paused: '已暂停',
    waitingState: '等待中',
    downloading: '下载中',
    downloaded: '已下载',
    remaining: '剩余',
    today: '今日',
    total: '累计',
    completed: '已完成',
    online: '在线',
    offline: '离线',
    wifi: 'Wi-Fi',
    cellular: '移动网络',
    connection: '连接评估',
    qualityIdle: '空闲',
    qualityExcellent: '极佳',
    qualityGood: '良好',
    qualityFair: '一般',
    qualityWeak: '较慢',
    lanDevices: '局域网设备',
    lanNone: '暂无在线设备',
    lanTasks: '个任务',
    speedLimit: '速度限制',
    schedule: '定时限速',
    shutdown: '完成后自动关机',
    restartEngine: '重启下载引擎',
    restartingEngine: '正在重启...',
  }

  function text(id, value) {
    const element = document.getElementById(id)
    if (element && element.textContent !== value) element.textContent = value
  }

  function number(value, fallback) {
    const parsed = Number(value)
    return Number.isFinite(parsed) ? parsed : fallback
  }

  function bytesToParts(bytes) {
    const value = Math.max(0, Number(bytes) || 0)
    const kb = 1024
    const mb = kb * 1024
    const gb = mb * 1024
    if (value >= gb) return [value / gb, 'G']
    if (value >= mb) return [value / mb, 'M']
    if (value >= kb) return [value / kb, 'K']
    return [value, 'B']
  }

  function formatSpeed(bytes) {
    const [value, unit] = bytesToParts(bytes)
    const rounded = value >= 100 || unit === 'B' ? Math.round(value) : value.toFixed(1)
    return `${rounded} ${unit}`
  }

  function formatBytes(bytes) {
    const [value, unit] = bytesToParts(bytes)
    const rounded = value >= 100 || unit === 'B' ? Math.round(value) : value.toFixed(1)
    return `${rounded} ${unit}`
  }

  function formatRemaining(seconds) {
    const total = Math.max(0, Number(seconds) || 0)
    if (total <= 0) return '--'
    const hours = Math.floor(total / 3600)
    const minutes = Math.floor((total % 3600) / 60)
    const rest = Math.floor(total % 60)
    return hours > 0
      ? `${hours}:${String(minutes).padStart(2, '0')}:${String(rest).padStart(2, '0')}`
      : `${minutes}:${String(rest).padStart(2, '0')}`
  }

  function labels() {
    const zh =
      String((state.data && state.data.locale) || navigator.language || '')
        .toLowerCase()
        .indexOf('zh') === 0
    return zh ? ZH : EN
  }

  function formatLimitBadge(value) {
    const raw = String(value || '').trim().toUpperCase()
    if (!raw || raw === '0') return '∞'
    const match = /^(\d+\.?\d*)([KMG])$/.exec(raw)
    if (!match) return '∞'
    const num = Number(match[1])
    const unit = match[2]
    if (!Number.isFinite(num) || num <= 0) return '∞'
    if (unit === 'K' && num >= 1024 && num % 1024 === 0) return `${num / 1024} M/s`
    if (unit === 'M' && num >= 1024 && num % 1024 === 0) return `${num / 1024} G/s`
    return `${num} ${unit}/s`
  }

  function updateNetworkStatus(L) {
    const online = navigator.onLine !== false
    const conn = navigator.connection || navigator.mozConnection || navigator.webkitConnection
    const type = (conn && (conn.type || conn.effectiveType)) || ''
    let label = L.online
    if (!online) {
      label = L.offline
    } else if (type === 'wifi') {
      label = L.wifi
    } else if (['cellular', 'slow-2g', '2g', '3g', '4g'].indexOf(type) >= 0) {
      label = type === 'cellular' ? L.cellular : `${L.cellular} · ${type.toUpperCase()}`
    }
    const pill = document.getElementById('networkPill')
    if (pill) pill.classList.toggle('is-offline', !online)
    text('networkLabel', label)
    return online
  }

  function resolveConnectionQuality(online, activeCount, downloadSpeed, L) {
    if (!online) return { label: L.offline, tone: 'error', level: 0 }
    if (activeCount === 0) return { label: L.qualityIdle, tone: 'muted', level: 0 }
    if (downloadSpeed >= 2 * 1024 * 1024) return { label: L.qualityExcellent, tone: 'success', level: 4 }
    if (downloadSpeed >= 512 * 1024) return { label: L.qualityGood, tone: 'success', level: 3 }
    if (downloadSpeed > 0) return { label: L.qualityFair, tone: 'waiting', level: 2 }
    return { label: L.qualityWeak, tone: 'error', level: 1 }
  }

  function setToggleState(el, checked) {
    if (!el) return
    el.classList.toggle('is-on', !!checked)
    el.setAttribute('aria-pressed', checked ? 'true' : 'false')
  }

  function applyTheme(data) {
    const rootStyle = document.documentElement.style
    const palette = data.palette && typeof data.palette === 'object' ? data.palette : null
    if (palette) {
      for (let i = 0; i < PALETTE_MAP.length; i += 1) {
        const key = PALETTE_MAP[i][0]
        const cssVar = PALETTE_MAP[i][1]
        const value = palette[key]
        if (typeof value === 'string' && value.length > 0 && value.length <= 64) {
          rootStyle.setProperty(cssVar, value)
        }
      }
    }
    if (typeof data.accent === 'string' && /^#[0-9a-fA-F]{6}$/.test(data.accent)) {
      rootStyle.setProperty('--m3-primary', data.accent)
    }
  }

  function render() {
    const data = state.data || {}
    const L = labels()
    const down = number(data.downloadSpeed, 0)
    const up = number(data.uploadSpeed, 0)
    const active = !!data.active
    const count = number(data.count, 0)
    const progress = number(data.progress, 0)
    const tasks = Array.isArray(data.tasks) ? data.tasks : []
    const idle = !active && !data.paused && count === 0
    const limited = !!data.speedLimitEnabled
    const dlLimit = String(data.downloadLimit || '0').trim().toUpperCase() || '0'
    const ulLimit = String(data.uploadLimit || '0').trim().toUpperCase() || '0'
    const options = data.options && typeof data.options === 'object' ? data.options : {}

    applyTheme(data)

    capsule.classList.toggle('idle', idle)
    capsule.classList.toggle('limited', limited)
    capsule.classList.toggle('is-collapsed', state.collapsed)
    capsule.classList.toggle('dock-left', state.collapsed && state.side === 'left')
    capsule.classList.toggle('dock-right', state.collapsed && state.side === 'right')
    text('capsuleDownload', formatSpeed(down))
    text('capsuleUpload', formatSpeed(up))
    text('collapsedDownload', formatSpeed(down))
    const dlBadgeEl = document.getElementById('capsuleDownloadLimit')
    const ulBadgeEl = document.getElementById('capsuleUploadLimit')
    const dlBadgeText = limited ? formatLimitBadge(dlLimit) : '∞'
    const ulBadgeText = limited ? formatLimitBadge(ulLimit) : '∞'
    if (dlBadgeEl) {
      dlBadgeEl.textContent = dlBadgeText
      dlBadgeEl.classList.toggle('limit-inf', dlBadgeText === '∞')
    }
    if (ulBadgeEl) {
      ulBadgeEl.textContent = ulBadgeText
      ulBadgeEl.classList.toggle('limit-inf', ulBadgeText === '∞')
    }

    if (!state.expanded) {
      reportSize()
      return
    }

    const activeCount = number(data.activeCount, active ? 1 : 0)
    const waitingCount = number(data.waitingCount, data.paused ? count : 0)
    const online = updateNetworkStatus(L)
    text('panelEyebrow', L.live)
    text('downloadLabel', L.download)
    text('uploadLabel', L.upload)
    text('activeLabel', L.active)
    text('waitingLabel', L.waiting)
    text('progressLabel', L.progress)
    text('qualityLabel', L.connection)
    text('heroDownload', formatSpeed(down))
    text('heroUpload', formatSpeed(up))
    text('activeValue', String(activeCount))
    text('waitingValue', String(waitingCount))
    text('progressValue', `${Math.round(progress)}%`)
    text('pauseAll', L.pauseAll)
    text('resumeAll', L.resumeAll)
    text('openAppLabel', L.openShort)
    const openBtn = document.getElementById('openApp')
    if (openBtn && openBtn.getAttribute('aria-label') !== L.open) openBtn.setAttribute('aria-label', L.open)
    text('closePanel', '×')
    text('sessionDownloaded', formatBytes(data.downloaded))
    text('sessionRemaining', formatBytes(data.remaining))
    text('downloadedLabel', L.downloaded)
    text('remainingLabel', L.remaining)
    text('historyTodayLabel', L.today)
    text('historyTotalLabel', L.total)
    text('historyTasksLabel', L.completed)
    text('historyToday', formatBytes(data.historyTodayBytes))
    text('historyTotal', formatBytes(data.historyTotalBytes))
    text('historyTasks', String(number(data.historyTasks, 0)))

    const quality = resolveConnectionQuality(online, activeCount, down, L)
    const qualityWrap = document.getElementById('qualityValueWrap')
    if (qualityWrap) qualityWrap.className = `quality-value quality-${quality.tone}`
    const qualityBars = document.getElementById('qualityBars')
    if (qualityBars) {
      for (let idx = 0; idx < qualityBars.children.length; idx += 1) {
        qualityBars.children[idx].classList.toggle('on', idx < quality.level)
      }
    }
    text('qualityLabelText', quality.label)

    const pauseAllBtn = document.getElementById('pauseAll')
    const resumeAllBtn = document.getElementById('resumeAll')
    const hasPausable =
      activeCount > 0 ||
      tasks.some(function (task) {
        return task.status === 'active' || task.status === 'waiting'
      }) ||
      (count > 0 && !data.paused)
    const hasResumable =
      !!data.paused ||
      tasks.some(function (task) {
        return task.status === 'paused'
      }) ||
      waitingCount > 0
    if (pauseAllBtn) pauseAllBtn.disabled = !hasPausable
    if (resumeAllBtn) resumeAllBtn.disabled = !hasResumable

    const showCounts = options.showCounts !== false
    const showQuality = options.showConnectionQuality !== false
    sessionBlock.hidden = options.showSession === false
    countsAndQualityBlock.hidden = !showCounts && !showQuality
    if (activeCell) activeCell.hidden = !showCounts
    if (waitingCell) waitingCell.hidden = !showCounts
    if (progressCell) progressCell.hidden = !showCounts
    if (qualityCell) qualityCell.hidden = !showQuality
    historyBlock.hidden = options.showHistory === false
    lanDevicesBlock.hidden = options.showLanDevices === false
    if (quickActionsBlock) quickActionsBlock.hidden = options.showQuickActions === false
    speedLimitBlock.hidden = options.showSpeedLimit === false
    taskListBlock.hidden = options.showTaskList === false || tasks.length === 0
    engineActionsBlock.hidden = options.showEngineActions === false

    text('lanDevicesLabel', L.lanDevices)
    text('lanPeersEmpty', L.lanNone)
    renderLanPeers(Array.isArray(data.lanPeers) ? data.lanPeers : [], L)

    text('speedLimitTitle', L.speedLimit)
    text('dlPresetLabel', L.download)
    text('ulPresetLabel', L.upload)
    text('scheduleLabel', L.schedule)
    text(
      'limitSummary',
      limited ? `↓ ${formatLimitBadge(dlLimit)} ↑ ${formatLimitBadge(ulLimit)}` : '↓ ∞ ↑ ∞',
    )
    setToggleState(document.getElementById('limitToggleBtn'), limited)
    setToggleState(document.getElementById('scheduleToggleBtn'), !!data.speedScheduleEnabled)
    const limitBody = document.getElementById('limitCardBody')
    const limitHead = document.getElementById('limitCardHead')
    const limitChevron = document.getElementById('limitChevron')
    if (limitBody) limitBody.hidden = !state.limitExpanded
    if (limitHead) limitHead.setAttribute('aria-expanded', state.limitExpanded ? 'true' : 'false')
    if (limitChevron) limitChevron.classList.toggle('is-open', state.limitExpanded)
    document.querySelectorAll('.limit-chip').forEach(function (chip) {
      const dir = chip.getAttribute('data-dir')
      const val = String(chip.getAttribute('data-limit') || '').toUpperCase()
      const currentVal = dir === 'dl' ? dlLimit : ulLimit
      chip.classList.toggle('is-selected', currentVal === val)
    })

    text('shutdownLabel', L.shutdown)
    setToggleState(document.getElementById('shutdownToggleBtn'), !!data.shutdownWhenComplete)
    const restartBtn = document.getElementById('restartEngineBtn')
    if (restartBtn) {
      restartBtn.disabled = state.restarting
      restartBtn.textContent = state.restarting ? L.restartingEngine : L.restartEngine
    }

    document.documentElement.style.setProperty(
      '--panel-scale',
      String(Math.max(0.6, Math.min(1, number(data.panelScale, 1)))),
    )

    const first = tasks[0]
    const showCurrent = !!first && options.showCurrent !== false
    currentBlock.hidden = !showCurrent
    if (showCurrent) {
      taskProgress.hidden = false
      text('taskName', first.name || first.gid || L.current)
      text(
        'taskMeta',
        `${Math.round(number(first.progress, 0))}% · ${formatRemaining(first.eta)} ${L.etaLeft}`,
      )
      const bar = document.getElementById('taskProgressBar')
      if (bar) bar.style.width = `${Math.max(0, Math.min(100, number(first.progress, 0)))}%`
    } else {
      taskProgress.hidden = true
    }

    renderTasks(tasks)
  }

  function createTaskRow(gid) {
    const row = document.createElement('div')
    row.className = 'task-row'
    row.dataset.gid = gid
    const name = document.createElement('span')
    name.className = 'task-row-name'
    const meta = document.createElement('span')
    meta.className = 'task-row-meta'
    const action = document.createElement('button')
    action.type = 'button'
    action.addEventListener('click', function (event) {
      event.stopPropagation()
      const command = action.dataset.command
      const targetGid = action.dataset.gid
      if (command && targetGid) bridgeCommand(command, [targetGid])
    })
    row.append(name, meta, action)
    return row
  }

  function renderLanPeers(peers, L) {
    text('lanPeersCount', String(peers.length))
    if (!lanPeersList || !lanPeersEmpty) return
    lanPeersList.hidden = peers.length === 0
    lanPeersEmpty.hidden = peers.length > 0
    if (peers.length === 0) {
      if (lanPeersList.childElementCount > 0) lanPeersList.replaceChildren()
      return
    }
    const rows = peers.slice(0, 4).map(function (peer) {
      const row = document.createElement('div')
      row.className = 'lan-peers__row'
      const dot = document.createElement('span')
      dot.className = 'lan-peer-dot'
      const name = document.createElement('strong')
      name.textContent = peer.name || peer.id || 'Peer'
      const speed = document.createElement('span')
      speed.textContent = `${formatSpeed(peer.downloadSpeed)}/s`
      const tasksEl = document.createElement('span')
      tasksEl.textContent = `${number(peer.activeTasks, 0)} ${L.lanTasks}`
      row.append(dot, name, speed, tasksEl)
      return row
    })
    lanPeersList.replaceChildren.apply(lanPeersList, rows)
  }

  function renderTasks(tasks) {
    if (!taskList) return
    const visible = tasks.slice(0, 3)
    taskList.hidden = visible.length === 0
    if (visible.length === 0) {
      if (taskList.childElementCount > 0) taskList.replaceChildren()
      return
    }
    const existing = new Map()
    Array.from(taskList.children).forEach(function (child) {
      if (child.dataset && child.dataset.gid) existing.set(child.dataset.gid, child)
    })
    const desired = visible.map(function (task) {
      const gid = String(task.gid || '')
      const row = existing.get(gid) || createTaskRow(gid)
      existing.delete(gid)
      const name = row.children[0]
      const meta = row.children[1]
      const action = row.children[2]
      const label = task.name || gid || 'Task'
      const progressText = `${Math.round(number(task.progress, 0))}%`
      const isPaused = task.status === 'paused'
      const command = isPaused ? 'resume' : 'pause'
      const ariaLabel = isPaused ? 'Resume' : 'Pause'
      const glyph = isPaused ? '▶' : 'Ⅱ'
      if (name.textContent !== label) name.textContent = label
      if (meta.textContent !== progressText) meta.textContent = progressText
      if (action.dataset.command !== command) action.dataset.command = command
      if (action.dataset.gid !== gid) action.dataset.gid = gid
      if (action.getAttribute('aria-label') !== ariaLabel) action.setAttribute('aria-label', ariaLabel)
      if (action.textContent !== glyph) action.textContent = glyph
      return row
    })
    existing.forEach(function (stale) {
      stale.remove()
    })
    desired.forEach(function (row, index) {
      const current = taskList.children[index]
      if (current !== row) taskList.insertBefore(row, current || null)
    })
  }

  function bridgeStatus() {
    if (!bridge || typeof bridge.status !== 'function') return null
    try {
      const raw = bridge.status()
      return raw ? JSON.parse(raw) : null
    } catch (_) {
      return null
    }
  }

  function bridgeCommandAction(action, payload) {
    if (!bridge || typeof bridge.commandAction !== 'function') return
    try {
      bridge.commandAction(action, payload ? JSON.stringify(payload) : '{}')
    } catch (_) {
      /* bridge unavailable during teardown */
    }
  }

  function bridgeCommand(action, gids) {
    if (!bridge || typeof bridge.command !== 'function') return
    try {
      bridge.command(action, JSON.stringify(gids || []))
    } catch (_) {
      /* bridge unavailable during teardown */
    }
  }

  function reportSize() {
    if (state.expanded || state.collapsed) return
    const rect = capsule.getBoundingClientRect()
    const width = Math.ceil(rect.width)
    const height = Math.ceil(rect.height)
    if (width <= 0 || height <= 0) return
    if (Math.abs(width - state.lastWidth) < 1 && Math.abs(height - state.lastHeight) < 1) return
    state.lastWidth = width
    state.lastHeight = height
    if (bridge && typeof bridge.setSize === 'function') {
      try {
        bridge.setSize(width, height)
      } catch (_) {
        /* ignore */
      }
    }
  }

  function openPanel() {
    if (state.expanded) return
    state.expanded = true
    render()
    document.body.classList.add('expanded')
    if (bridge && typeof bridge.setExpanded === 'function') bridge.setExpanded(true)
  }

  function closePanel() {
    if (!state.expanded) return
    state.expanded = false
    document.body.classList.remove('expanded')
    if (bridge && typeof bridge.setExpanded === 'function') bridge.setExpanded(false)
    state.lastWidth = 0
    state.lastHeight = 0
    requestAnimationFrame(reportSize)
  }

  function togglePanel() {
    if (state.expanded) closePanel()
    else openPanel()
  }

  capsule.addEventListener('pointerdown', function (event) {
    if (state.expanded) return
    if (bridge && typeof bridge.dragStart === 'function') {
      try {
        bridge.dragStart()
      } catch (_) {
        /* ignore */
      }
    }
    state.dragging = true
    state.moved = false
    state.downX = event.clientX
    state.downY = event.clientY
    state.lastScreenX = event.screenX
    state.lastScreenY = event.screenY
    capsule.setPointerCapture(event.pointerId)
  })

  capsule.addEventListener('pointermove', function (event) {
    if (!state.dragging) return
    const dx = event.screenX - state.lastScreenX
    const dy = event.screenY - state.lastScreenY
    if (Math.abs(event.clientX - state.downX) > 3 || Math.abs(event.clientY - state.downY) > 3) {
      state.moved = true
    }
    if (state.moved) {
      state.lastScreenX = event.screenX
      state.lastScreenY = event.screenY
      if (bridge && typeof bridge.dragBy === 'function') {
        try {
          bridge.dragBy(dx, dy)
        } catch (_) {
          /* ignore */
        }
      }
    }
  })

  capsule.addEventListener('pointerup', function () {
    state.dragging = false
    if (bridge && typeof bridge.dragEnd === 'function') {
      try {
        bridge.dragEnd()
      } catch (_) {
        /* ignore */
      }
    }
  })

  capsule.addEventListener('pointercancel', function () {
    if (!state.dragging) return
    state.dragging = false
    state.moved = false
    if (bridge && typeof bridge.dragEnd === 'function') {
      try {
        bridge.dragEnd()
      } catch (_) {
        /* ignore */
      }
    }
  })

  capsule.addEventListener('click', function (event) {
    event.preventDefault()
    if (state.moved) {
      state.moved = false
      return
    }
    togglePanel()
  })

  document.addEventListener(
    'pointerdown',
    function (event) {
      if (!state.expanded) return
      if (panel.contains(event.target) || capsule.contains(event.target)) return
      closePanel()
    },
    true,
  )
  document.getElementById('closePanel').addEventListener('click', closePanel)
  document.getElementById('pauseAll').addEventListener('click', function () {
    bridgeCommand('pause', [])
  })
  document.getElementById('resumeAll').addEventListener('click', function () {
    bridgeCommand('resume', [])
  })
  function applyOptimisticPatch(patch) {
    state.optimisticPatch = Object.assign({}, state.optimisticPatch || {}, patch)
    state.optimisticUntil = Date.now() + 1400
    if (state.data) {
      Object.assign(state.data, state.optimisticPatch)
      render()
    }
  }

  document.getElementById('limitCardHead').addEventListener('click', function () {
    state.limitExpanded = !state.limitExpanded
    render()
  })
  document.getElementById('limitToggleBtn').addEventListener('click', function (event) {
    event.stopPropagation()
    const nextEnabled = !(state.data && state.data.speedLimitEnabled)
    const patch = { speedLimitEnabled: nextEnabled }
    if (
      nextEnabled &&
      (!state.data ||
        ((!state.data.downloadLimit || state.data.downloadLimit === '0') &&
          (!state.data.uploadLimit || state.data.uploadLimit === '0')))
    ) {
      patch.downloadLimit = '2M'
    }
    applyOptimisticPatch(patch)
    bridgeCommandAction('toggle_limit')
  })
  document.getElementById('scheduleToggleBtn').addEventListener('click', function () {
    applyOptimisticPatch({ speedScheduleEnabled: !(state.data && state.data.speedScheduleEnabled) })
    bridgeCommandAction('toggle_schedule')
  })
  document.getElementById('shutdownToggleBtn').addEventListener('click', function () {
    applyOptimisticPatch({ shutdownWhenComplete: !(state.data && state.data.shutdownWhenComplete) })
    bridgeCommandAction('toggle_shutdown')
  })
  document.getElementById('restartEngineBtn').addEventListener('click', function () {
    if (state.restarting) return
    state.restarting = true
    render()
    bridgeCommandAction('restart_engine')
    window.setTimeout(function () {
      state.restarting = false
      render()
    }, 3500)
  })
  document.querySelectorAll('.limit-chip').forEach(function (chip) {
    chip.addEventListener('click', function () {
      const dir = chip.getAttribute('data-dir')
      const value = chip.getAttribute('data-limit') || '0'
      const currentDl = (state.data && state.data.downloadLimit) || '0'
      const currentUl = (state.data && state.data.uploadLimit) || '0'
      const nextDl = dir === 'dl' ? value : currentDl
      const nextUl = dir === 'ul' ? value : currentUl
      applyOptimisticPatch({
        downloadLimit: nextDl,
        uploadLimit: nextUl,
        speedLimitEnabled: nextDl !== '0' || nextUl !== '0',
      })
      bridgeCommandAction('set_limit', { downloadLimit: nextDl, uploadLimit: nextUl })
    })
  })
  document.getElementById('openApp').addEventListener('click', function () {
    closePanel()
    if (bridge && typeof bridge.openApp === 'function') {
      try {
        bridge.openApp()
      } catch (_) {
        /* ignore */
      }
    }
  })

  window.addEventListener('resize', function () {
    state.lastWidth = 0
    state.lastHeight = 0
    reportSize()
  })

  window.__rayloadCollapse = closePanel
  window.__rayloadSetCollapsed = function (collapsed, side) {
    const nextCollapsed = !!collapsed
    const wasExpanded = state.expanded
    state.collapsed = nextCollapsed
    state.side = side === 'right' ? 'right' : 'left'
    state.expanded = false
    if (nextCollapsed) {
      state.dragging = false
      state.moved = false
    }
    document.body.classList.remove('expanded')
    state.lastWidth = 0
    state.lastHeight = 0
    if (wasExpanded && bridge && typeof bridge.setExpanded === 'function') {
      try {
        bridge.setExpanded(false)
      } catch (_) {
        /* ignore */
      }
    }
    render()
  }
  window.__rayloadReset = function () {
    const wasExpanded = state.expanded
    state.expanded = false
    state.dragging = false
    state.moved = false
    state.collapsed = false
    state.side = 'left'
    document.body.classList.remove('expanded')
    state.lastWidth = 0
    state.lastHeight = 0
    if (wasExpanded && bridge && typeof bridge.setExpanded === 'function') {
      try {
        bridge.setExpanded(false)
      } catch (_) {
        /* ignore */
      }
    }
    render()
  }

  function tick() {
    const next = bridgeStatus()
    if (next) {
      if (state.optimisticPatch && Date.now() < state.optimisticUntil) {
        Object.assign(next, state.optimisticPatch)
      } else {
        state.optimisticPatch = null
      }
      state.data = next
    }
    render()
    window.setTimeout(tick, 500)
  }

  tick()
})()
