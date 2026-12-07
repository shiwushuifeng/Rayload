/**
 * @fileoverview Non-reactive Uint8Array storage, virtual-scroll math, and
 * 100ms-throttled Canvas 2D renderer for large BitTorrent/ED2K piece maps.
 */
import type { AppColorTokens } from '@shared/utils/colorScheme'

export const PIECE_RENDER_INTERVAL_MS = 100

const LEVEL_MASK = 0x07
const GLOW_BIT = 0x80
const HEX_COLOR_RE = /^#[0-9a-fA-F]{6}$/

/** Exact number of completed pieces (0..4) for each 4-bit hex nibble. */
const NIBBLE_POPCOUNT = new Uint8Array([0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4])

export interface PiecePalette {
  fills: readonly [string, string, string, string, string]
  stroke: string
  glow: string
}

export interface PieceGridLayout {
  atomWidth: number
  atomHeight: number
  atomGutter: number
  atomRadius: number
}

export interface PieceGridMetrics {
  cols: number
  totalRows: number
  stepX: number
  stepY: number
  canvasCssWidth: number
  totalContentHeight: number
  viewportHeight: number
}

export interface VisibleRowRange {
  clampedScrollTop: number
  startRow: number
  endRow: number
}

export interface SyncBitfieldResult {
  changed: boolean
  lengthChanged: boolean
  cellCount: number
}

export interface PieceGridRenderTarget {
  getCanvas: () => HTMLCanvasElement | null | undefined
  getScrollTop: () => number
  getMetrics: () => PieceGridMetrics
  getLayout: () => PieceGridLayout
  getPalette: () => PiecePalette
}

export interface PieceGridController {
  syncBitfield: (bitfield: string, markNewlyActivated: boolean) => SyncBitfieldResult
  updatePiece: (index: number, level: number) => boolean
  clearGlowFlags: () => boolean
  hasDirty: () => boolean
  markDirty: () => void
  isRunning: () => boolean
  getCellCount: () => number
  getLastDrawnScrollTop: () => number
  drawOnce: (force?: boolean) => boolean
  startLoop: () => void
  stopLoop: (flushFinalFrame: boolean) => void
  dispose: () => void
}

/** Parses one hex character's UTF-16 code unit into a 0..4 completion level. */
export function parseHexNibbleLevel(charCode: number): number {
  if (charCode >= 48 && charCode <= 57) return NIBBLE_POPCOUNT[charCode - 48]
  if (charCode >= 97 && charCode <= 102) return NIBBLE_POPCOUNT[charCode - 87]
  if (charCode >= 65 && charCode <= 70) return NIBBLE_POPCOUNT[charCode - 55]
  return 0
}

/** Linearly interpolates two #RRGGBB hex colors for Canvas 2D fill styles. */
export function mixHex(a: string, b: string, t: number): string {
  const safeA = HEX_COLOR_RE.test(a) ? a : '#000000'
  const safeB = HEX_COLOR_RE.test(b) ? b : '#000000'
  const clamped = Math.max(0, Math.min(1, t))
  const rA = parseInt(safeA.slice(1, 3), 16)
  const gA = parseInt(safeA.slice(3, 5), 16)
  const bA = parseInt(safeA.slice(5, 7), 16)
  const rB = parseInt(safeB.slice(1, 3), 16)
  const gB = parseInt(safeB.slice(3, 5), 16)
  const bB = parseInt(safeB.slice(5, 7), 16)
  const r = Math.round(rA + (rB - rA) * clamped)
  const g = Math.round(gA + (gB - gA) * clamped)
  const bl = Math.round(bA + (bB - bA) * clamped)
  return `#${r.toString(16).padStart(2, '0')}${g.toString(16).padStart(2, '0')}${bl.toString(16).padStart(2, '0')}`
}

/** Precomputes the 5-level piece gradient and stroke colors from M3 tokens. */
export function buildPiecePalette(tokens: AppColorTokens): PiecePalette {
  const surface = tokens.surfaceContainer
  const success = tokens.statusSuccess
  return {
    fills: [
      surface,
      mixHex(surface, success, 0.25),
      mixHex(surface, success, 0.5),
      mixHex(surface, success, 0.75),
      success,
    ],
    stroke: tokens.outlineVariant,
    glow: success,
  }
}

/** Computes virtual grid column count, full spacer height, and sticky viewport height. */
export function computeGridMetrics(
  cellCount: number,
  containerWidth: number,
  maxViewportHeight: number,
  layout: Pick<PieceGridLayout, 'atomWidth' | 'atomHeight' | 'atomGutter'>,
): PieceGridMetrics {
  const atomW = Math.max(1, layout.atomWidth)
  const atomH = Math.max(1, layout.atomHeight)
  const gutter = Math.max(0, layout.atomGutter)
  const stepX = atomW + gutter
  const stepY = atomH + gutter
  const effectiveWidth = Math.max(containerWidth, atomW)
  const cols = Math.max(1, Math.floor((effectiveWidth + gutter) / stepX))
  const totalRows = cellCount > 0 ? Math.ceil(cellCount / cols) : 0
  const canvasCssWidth = totalRows > 0 ? (cols - 1) * stepX + atomW : 0
  const totalContentHeight = totalRows > 0 ? (totalRows - 1) * stepY + atomH : 0
  const viewportHeight = totalRows > 0 ? Math.min(totalContentHeight, Math.max(atomH, maxViewportHeight)) : 0

  return {
    cols,
    totalRows,
    stepX,
    stepY,
    canvasCssWidth,
    totalContentHeight,
    viewportHeight,
  }
}

/** Computes the clamped scroll offset and inclusive [startRow, endRow] visible range. */
export function computeVisibleRows(
  scrollTop: number,
  metrics: Pick<PieceGridMetrics, 'totalRows' | 'stepY' | 'viewportHeight' | 'totalContentHeight'>,
): VisibleRowRange {
  if (metrics.totalRows <= 0 || metrics.viewportHeight <= 0) {
    return { clampedScrollTop: 0, startRow: 0, endRow: -1 }
  }
  const maxScrollTop = Math.max(0, metrics.totalContentHeight - metrics.viewportHeight)
  const rawScroll = Number.isFinite(scrollTop) ? scrollTop : 0
  const clampedScrollTop = Math.max(0, Math.min(rawScroll, maxScrollTop))
  const startRow = Math.max(0, Math.floor(clampedScrollTop / metrics.stepY))
  const endRow = Math.min(metrics.totalRows - 1, Math.ceil((clampedScrollTop + metrics.viewportHeight) / metrics.stepY))
  return { clampedScrollTop, startRow, endRow }
}

function appendRoundedRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  const radius = Math.max(0, Math.min(r, w / 2, h / 2))
  if (radius === 0) {
    ctx.rect(x, y, w, h)
    return
  }
  ctx.moveTo(x + radius, y)
  ctx.lineTo(x + w - radius, y)
  ctx.arcTo(x + w, y, x + w, y + radius, radius)
  ctx.lineTo(x + w, y + h - radius)
  ctx.arcTo(x + w, y + h, x + w - radius, y + h, radius)
  ctx.lineTo(x + radius, y + h)
  ctx.arcTo(x, y + h, x, y + h - radius, radius)
  ctx.lineTo(x, y + radius)
  ctx.arcTo(x, y, x + radius, y, radius)
  ctx.closePath()
}

function appendBuckets(
  ctx: CanvasRenderingContext2D,
  coords: number[],
  atomWidth: number,
  atomHeight: number,
  atomRadius: number,
) {
  for (let i = 0; i < coords.length; i += 2) {
    appendRoundedRect(ctx, coords[i], coords[i + 1], atomWidth, atomHeight, atomRadius)
  }
}

/**
 * Creates a non-reactive piece-grid state & Canvas render controller.
 * Piece states live inside a flat Uint8Array outside Vue reactivity so
 * frequent network progress callbacks never trigger component re-renders.
 */
export function createPieceGridController(target: PieceGridRenderTarget): PieceGridController {
  let pieceStates = new Uint8Array(0)
  let lastBitfield = ''
  let isDirty = false
  let hasGlow = false
  let hasPaintedGlow = false
  let running = false
  let rafId: number | null = null
  let lastCheckTime = 0
  let lastDrawnScrollTop = -1

  // Reusable per-frame coordinate buckets ([x0, y0, x1, y1, ...]) to avoid GC churn.
  const levelBuckets: [number[], number[], number[], number[], number[]] = [[], [], [], [], []]
  const glowBucket: number[] = []

  function syncBitfield(bitfield: string, markNewlyActivated: boolean): SyncBitfieldResult {
    const next = bitfield || ''
    if (next === lastBitfield) {
      return { changed: false, lengthChanged: false, cellCount: pieceStates.length }
    }

    const len = next.length
    const lengthChanged = len !== pieceStates.length
    if (lengthChanged) {
      pieceStates = new Uint8Array(len)
      for (let i = 0; i < len; i++) {
        pieceStates[i] = parseHexNibbleLevel(next.charCodeAt(i))
      }
      hasGlow = false
      hasPaintedGlow = false
      isDirty = true
      lastBitfield = next
      lastDrawnScrollTop = -1
      return { changed: true, lengthChanged: true, cellCount: len }
    }

    let levelChanged = false
    for (let i = 0; i < len; i++) {
      const level = parseHexNibbleLevel(next.charCodeAt(i))
      const prev = pieceStates[i]
      const prevLevel = prev & LEVEL_MASK
      if (prevLevel !== level) {
        levelChanged = true
        if (markNewlyActivated && prevLevel === 0 && level > 0) {
          pieceStates[i] = level | GLOW_BIT
          hasGlow = true
        } else {
          pieceStates[i] = level
        }
      }
    }

    lastBitfield = next
    if (levelChanged) {
      isDirty = true
    }
    return { changed: levelChanged, lengthChanged: false, cellCount: len }
  }

  function updatePiece(index: number, level: number): boolean {
    if (!Number.isInteger(index) || index < 0 || index >= pieceStates.length) return false
    const clampedLevel = Math.max(0, Math.min(4, Math.floor(Number.isFinite(level) ? level : 0)))
    const prev = pieceStates[index]
    const prevLevel = prev & LEVEL_MASK
    if (prevLevel === clampedLevel) return false
    if (prevLevel === 0 && clampedLevel > 0) {
      pieceStates[index] = clampedLevel | GLOW_BIT
      hasGlow = true
    } else {
      pieceStates[index] = clampedLevel
    }
    lastBitfield = ''
    isDirty = true
    return true
  }

  function clearGlowFlags(): boolean {
    if (!hasGlow) return false
    let cleared = false
    for (let i = 0; i < pieceStates.length; i++) {
      if ((pieceStates[i] & GLOW_BIT) !== 0) {
        pieceStates[i] &= LEVEL_MASK
        cleared = true
      }
    }
    hasGlow = false
    if (cleared) isDirty = true
    return cleared
  }

  function paintVisible(): boolean {
    const canvas = target.getCanvas()
    const metrics = target.getMetrics()
    if (!canvas || pieceStates.length === 0 || metrics.totalRows === 0 || metrics.viewportHeight <= 0) {
      return false
    }

    const dpr = typeof window !== 'undefined' && window.devicePixelRatio ? window.devicePixelRatio : 1
    const backingW = Math.max(1, Math.round(metrics.canvasCssWidth * dpr))
    const backingH = Math.max(1, Math.round(metrics.viewportHeight * dpr))
    const cssW = `${metrics.canvasCssWidth}px`
    const cssH = `${metrics.viewportHeight}px`

    if (canvas.width !== backingW) canvas.width = backingW
    if (canvas.height !== backingH) canvas.height = backingH
    if (canvas.style.width !== cssW) canvas.style.width = cssW
    if (canvas.style.height !== cssH) canvas.style.height = cssH

    const ctx = canvas.getContext('2d')
    if (!ctx) return false

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, metrics.canvasCssWidth, metrics.viewportHeight)

    const { clampedScrollTop, startRow, endRow } = computeVisibleRows(target.getScrollTop(), metrics)
    lastDrawnScrollTop = clampedScrollTop
    if (endRow < startRow) {
      hasPaintedGlow = false
      return true
    }

    const layout = target.getLayout()
    const palette = target.getPalette()
    const { cols, stepX, stepY } = metrics
    const cellCount = pieceStates.length

    for (let level = 0; level < 5; level++) levelBuckets[level].length = 0
    glowBucket.length = 0

    for (let row = startRow; row <= endRow; row++) {
      const y = row * stepY - clampedScrollTop
      const rowStart = row * cols
      const rowEnd = Math.min(cellCount, rowStart + cols)
      for (let i = rowStart; i < rowEnd; i++) {
        const x = (i - rowStart) * stepX
        const raw = pieceStates[i]
        const level = raw & LEVEL_MASK
        levelBuckets[level].push(x, y)
        if ((raw & GLOW_BIT) !== 0) {
          glowBucket.push(x, y)
          pieceStates[i] = level
        }
      }
    }

    for (let level = 0; level < 5; level++) {
      const coords = levelBuckets[level]
      if (coords.length === 0) continue
      ctx.fillStyle = palette.fills[level]
      ctx.globalAlpha = level > 0 ? 1.0 : 0.5
      ctx.beginPath()
      appendBuckets(ctx, coords, layout.atomWidth, layout.atomHeight, layout.atomRadius)
      ctx.fill()
    }

    ctx.strokeStyle = palette.stroke
    ctx.lineWidth = 0.5

    if (levelBuckets[0].length > 0) {
      ctx.globalAlpha = 0.3
      ctx.beginPath()
      appendBuckets(ctx, levelBuckets[0], layout.atomWidth, layout.atomHeight, layout.atomRadius)
      ctx.stroke()
    }

    let hasActiveStroke = false
    for (let level = 1; level < 5; level++) {
      if (levelBuckets[level].length > 0) {
        hasActiveStroke = true
        break
      }
    }
    if (hasActiveStroke) {
      ctx.globalAlpha = 0.6
      ctx.beginPath()
      for (let level = 1; level < 5; level++) {
        if (levelBuckets[level].length > 0) {
          appendBuckets(ctx, levelBuckets[level], layout.atomWidth, layout.atomHeight, layout.atomRadius)
        }
      }
      ctx.stroke()
    }

    if (glowBucket.length > 0) {
      ctx.fillStyle = palette.glow
      ctx.globalAlpha = 0.3
      ctx.beginPath()
      appendBuckets(ctx, glowBucket, layout.atomWidth, layout.atomHeight, layout.atomRadius)
      ctx.fill()
      hasPaintedGlow = true
    } else {
      hasPaintedGlow = false
    }

    ctx.globalAlpha = 1.0
    isDirty = false
    return true
  }

  function drawOnce(force = false): boolean {
    const canvas = target.getCanvas()
    const metrics = target.getMetrics()
    if (!canvas || pieceStates.length === 0 || metrics.totalRows === 0 || metrics.viewportHeight <= 0) {
      return false
    }
    if (!force && !isDirty) {
      const dpr = typeof window !== 'undefined' && window.devicePixelRatio ? window.devicePixelRatio : 1
      const backingW = Math.max(1, Math.round(metrics.canvasCssWidth * dpr))
      const backingH = Math.max(1, Math.round(metrics.viewportHeight * dpr))
      const { clampedScrollTop } = computeVisibleRows(target.getScrollTop(), metrics)
      if (clampedScrollTop === lastDrawnScrollTop && canvas.width === backingW && canvas.height === backingH) {
        return false
      }
    }
    return paintVisible()
  }

  function tick(timestamp: number) {
    rafId = null
    if (!running) return
    const now = typeof timestamp === 'number' ? timestamp : performance.now()
    if (now - lastCheckTime >= PIECE_RENDER_INTERVAL_MS) {
      lastCheckTime = now
      if (isDirty) {
        paintVisible()
      }
    }
    if (running) {
      rafId = requestAnimationFrame(tick)
    }
  }

  function startLoop() {
    if (running || pieceStates.length === 0) return
    running = true
    if (isDirty) {
      paintVisible()
    }
    lastCheckTime = performance.now()
    rafId = requestAnimationFrame(tick)
  }

  function stopLoop(flushFinalFrame: boolean) {
    running = false
    if (rafId !== null) {
      cancelAnimationFrame(rafId)
      rafId = null
    }
    if (flushFinalFrame) {
      const hadGlow = clearGlowFlags()
      if (hadGlow || hasPaintedGlow || isDirty) {
        isDirty = true
        paintVisible()
      }
    }
  }

  function dispose() {
    stopLoop(false)
    pieceStates = new Uint8Array(0)
    lastBitfield = ''
    isDirty = false
    hasGlow = false
    hasPaintedGlow = false
    lastDrawnScrollTop = -1
    for (let level = 0; level < 5; level++) levelBuckets[level].length = 0
    glowBucket.length = 0
  }

  return {
    syncBitfield,
    updatePiece,
    clearGlowFlags,
    hasDirty: () => isDirty,
    markDirty: () => {
      isDirty = true
    },
    isRunning: () => running,
    getCellCount: () => pieceStates.length,
    getLastDrawnScrollTop: () => lastDrawnScrollTop,
    drawOnce,
    startLoop,
    stopLoop,
    dispose,
  }
}
