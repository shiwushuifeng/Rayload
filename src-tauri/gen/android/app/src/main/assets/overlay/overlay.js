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
  const countsBlock = document.getElementById('countsBlock')
  const currentBlock = document.getElementById('currentBlock')
  const historyBlock = document.getElementById('historyBlock')
  const quickActionsBlock = document.getElementById('quickActionsBlock')
  const taskListBlock = document.getElementById('taskListBlock')
  const state = {
    data: null,
    expanded: false,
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

  function statusText(data) {
    if (data.paused) return labels().paused
    if (data.active) return labels().downloading
    if (data.count > 0) return labels().waitingState
    return labels().idle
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
    const options = data.options && typeof data.options === 'object' ? data.options : {}

    applyTheme(data)

    capsule.classList.toggle('idle', idle)
    capsule.classList.toggle('is-collapsed', state.collapsed)
    capsule.classList.toggle('dock-left', state.collapsed && state.side === 'left')
    capsule.classList.toggle('dock-right', state.collapsed && state.side === 'right')
    text('capsuleDownload', formatSpeed(down))
    text('capsuleUpload', formatSpeed(up))
    text('collapsedDownload', formatSpeed(down))

    if (!state.expanded) {
      reportSize()
      return
    }

    const activeCount = number(data.activeCount, active ? 1 : 0)
    const waitingCount = number(data.waitingCount, data.paused ? count : 0)
    text('panelEyebrow', L.live)
    text('downloadLabel', L.download)
    text('uploadLabel', L.upload)
    text('activeLabel', L.active)
    text('waitingLabel', L.waiting)
    text('progressLabel', L.progress)
    text('heroDownload', formatSpeed(down))
    text('heroUpload', formatSpeed(up))
    text('activeValue', String(activeCount))
    text('waitingValue', String(waitingCount))
    text('progressValue', `${Math.round(progress)}%`)
    text('networkLabel', statusText(data))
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

    sessionBlock.hidden = options.showSession === false
    countsBlock.hidden = options.showCounts === false
    historyBlock.hidden = options.showHistory === false
    if (quickActionsBlock) quickActionsBlock.hidden = options.showQuickActions === false
    taskListBlock.hidden = options.showTaskList === false || tasks.length === 0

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
    state.collapsed = !!collapsed
    state.side = side === 'right' ? 'right' : 'left'
    state.expanded = false
    state.dragging = false
    state.moved = false
    document.body.classList.remove('expanded')
    state.lastWidth = 0
    state.lastHeight = 0
    render()
  }
  window.__rayloadReset = function () {
    state.expanded = false
    state.dragging = false
    state.moved = false
    state.collapsed = false
    state.side = 'left'
    document.body.classList.remove('expanded')
    state.lastWidth = 0
    state.lastHeight = 0
    render()
  }

  function tick() {
    const next = bridgeStatus()
    if (next) state.data = next
    render()
    window.setTimeout(tick, 500)
  }

  tick()
})()
