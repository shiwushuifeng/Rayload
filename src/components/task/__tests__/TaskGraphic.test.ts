/** @fileoverview Tests for TaskGraphic virtual-scroll Canvas, Uint8Array state isolation, and lifecycle. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { nextTick, ref } from 'vue'
import TaskGraphic from '../TaskGraphic.vue'
import { buildPiecePalette, parseHexNibbleLevel } from '@/composables/usePieceGridRenderer'
import type { AppColorTokens } from '@shared/utils/colorScheme'

const theme = vi.hoisted(() => ({ getTokens: vi.fn() }))
vi.mock('@/composables/useColorScheme', () => ({ useAppColorTokens: theme.getTokens }))
vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string) => key,
  }),
}))

interface DrawOp {
  op: 'fill' | 'stroke'
  fillStyle: string
  strokeStyle: string
  globalAlpha: number
  rects: number
}

let nowMs = 1000
let nextFrame = 0
let resizeCallback: (() => void) | null = null
const frames = new Map<number, FrameRequestCallback>()
const disconnectMock = vi.fn()
const cleanups: (() => void)[] = []

let currentSubpaths = 0
let opsHistory: DrawOp[] = []
let clearRectCount = 0

const mockCtx = {
  fillStyle: '',
  strokeStyle: '',
  globalAlpha: 1,
  lineWidth: 1,
  setTransform: vi.fn(),
  clearRect: vi.fn(() => {
    clearRectCount++
  }),
  beginPath: vi.fn(() => {
    currentSubpaths = 0
  }),
  moveTo: vi.fn(() => {
    currentSubpaths++
  }),
  lineTo: vi.fn(),
  arcTo: vi.fn(),
  closePath: vi.fn(),
  rect: vi.fn(() => {
    currentSubpaths++
  }),
  fill: vi.fn(() => {
    opsHistory.push({
      op: 'fill',
      fillStyle: mockCtx.fillStyle,
      strokeStyle: mockCtx.strokeStyle,
      globalAlpha: mockCtx.globalAlpha,
      rects: currentSubpaths,
    })
  }),
  stroke: vi.fn(() => {
    opsHistory.push({
      op: 'stroke',
      fillStyle: mockCtx.fillStyle,
      strokeStyle: mockCtx.strokeStyle,
      globalAlpha: mockCtx.globalAlpha,
      rects: currentSubpaths,
    })
  }),
}

const TOKENS = {
  surfaceContainer: '#eae4e8',
  statusSuccess: '#0a6d36',
  outlineVariant: '#ccc4cf',
} as unknown as AppColorTokens

function flushFrame(atMs: number) {
  nowMs = atMs
  const queued = [...frames.entries()]
  frames.clear()
  for (const [, cb] of queued) cb(atMs)
}

function lastFrameOps(): DrawOp[] {
  return opsHistory
}

function resetDrawLogs() {
  opsHistory = []
  clearRectCount = 0
  currentSubpaths = 0
  mockCtx.setTransform.mockClear()
  mockCtx.clearRect.mockClear()
}

function mountGraphic(props: { bitfield?: string; active?: boolean; maxHeight?: number } = {}) {
  const wrapper = mount(TaskGraphic, { props })
  cleanups.push(() => wrapper.unmount())
  return wrapper
}

beforeEach(() => {
  vi.clearAllMocks()
  resetDrawLogs()
  frames.clear()
  nextFrame = 0
  nowMs = 1000
  resizeCallback = null
  theme.getTokens.mockReturnValue(ref(TOKENS))
  vi.spyOn(performance, 'now').mockImplementation(() => nowMs)
  vi.stubGlobal('devicePixelRatio', 1)
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
    frames.set(++nextFrame, cb)
    return nextFrame
  })
  vi.stubGlobal('cancelAnimationFrame', (id: number) => {
    frames.delete(id)
  })
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(cb: () => void) {
        resizeCallback = cb
      }
      observe() {}
      disconnect = disconnectMock
    },
  )
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(mockCtx as unknown as CanvasRenderingContext2D)
})

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('TaskGraphic', () => {
  it('renders empty state with no canvas or rAF for 0 pieces', () => {
    const wrapper = mountGraphic({ bitfield: '', active: true })
    expect(wrapper.find('canvas').exists()).toBe(false)
    expect(wrapper.find('.no-bitfield').text()).toBe('task.piece-map-empty')
    expect(frames.size).toBe(0)
    expect(clearRectCount).toBe(0)
  })

  it('handles a single incomplete row cleanly', () => {
    const wrapper = mountGraphic({ bitfield: 'f0a', active: false })
    const viewport = wrapper.get('.task-graphic-viewport').element as HTMLElement
    const spacer = wrapper.get('.task-graphic-spacer').element as HTMLElement

    expect(viewport.style.height).toBe('8px')
    expect(spacer.style.height).toBe('8px')
    expect(clearRectCount).toBe(1)

    const totalFillRects = lastFrameOps()
      .filter((op) => op.op === 'fill')
      .reduce((sum, op) => sum + op.rects, 0)
    expect(totalFillRects).toBe(3)
    expect(frames.size).toBe(0)
  })

  it('maps 4-bit hex nibbles to the 5-level palette and handles malformed chars safely', () => {
    expect(parseHexNibbleLevel('0'.charCodeAt(0))).toBe(0)
    expect(parseHexNibbleLevel('1'.charCodeAt(0))).toBe(1)
    expect(parseHexNibbleLevel('3'.charCodeAt(0))).toBe(2)
    expect(parseHexNibbleLevel('7'.charCodeAt(0))).toBe(3)
    expect(parseHexNibbleLevel('f'.charCodeAt(0))).toBe(4)
    expect(parseHexNibbleLevel('F'.charCodeAt(0))).toBe(4)
    expect(parseHexNibbleLevel('z'.charCodeAt(0))).toBe(0)

    const palette = buildPiecePalette(TOKENS)
    mountGraphic({ bitfield: '0137fz', active: false })
    const fills = lastFrameOps().filter((op) => op.op === 'fill')
    expect(fills.map((op) => [op.fillStyle.toLowerCase(), op.rects])).toEqual([
      [palette.fills[0].toLowerCase(), 2],
      [palette.fills[1].toLowerCase(), 1],
      [palette.fills[2].toLowerCase(), 1],
      [palette.fills[3].toLowerCase(), 1],
      [palette.fills[4].toLowerCase(), 1],
    ])
  })

  it('virtualizes 10,000+ pieces and only draws visible rows on initial paint and scroll', async () => {
    const wrapper = mountGraphic({ bitfield: '0'.repeat(10000), active: false, maxHeight: 220 })
    const viewport = wrapper.get('.task-graphic-viewport')
    const spacer = wrapper.get('.task-graphic-spacer').element as HTMLElement
    const canvas = wrapper.get('canvas').element as HTMLCanvasElement

    // 300px default container width -> 30 columns -> 334 rows -> total height 3338px, capped viewport 220px.
    expect(spacer.style.height).toBe('3338px')
    expect((viewport.element as HTMLElement).style.height).toBe('220px')
    expect(canvas.height).toBe(220)

    const initialFillRects = lastFrameOps()
      .filter((op) => op.op === 'fill')
      .reduce((sum, op) => sum + op.rects, 0)
    // 23 visible rows * 30 cols = 690 cells (far less than 10,000).
    expect(initialFillRects).toBe(690)

    resetDrawLogs()
    viewport.element.scrollTop = 1000
    await viewport.trigger('scroll')

    expect(clearRectCount).toBe(1)
    const scrolledFillRects = lastFrameOps()
      .filter((op) => op.op === 'fill')
      .reduce((sum, op) => sum + op.rects, 0)
    expect(scrolledFillRects).toBe(690)
    expect(frames.size).toBe(0)
  })

  it('adapts to high devicePixelRatio without compounding transform or reallocating unchanged buffers', () => {
    vi.stubGlobal('devicePixelRatio', 2)
    const wrapper = mountGraphic({ bitfield: 'ff00ff', active: false })
    const canvas = wrapper.get('canvas').element as HTMLCanvasElement
    expect(canvas.width).toBe(298 * 2)
    expect(canvas.height).toBe(8 * 2)
    expect(mockCtx.setTransform).toHaveBeenLastCalledWith(2, 0, 0, 2, 0, 0)

    const widthSetter = vi.spyOn(canvas, 'width', 'set')
    const heightSetter = vi.spyOn(canvas, 'height', 'set')

    // Trigger resize without changing dimensions -> no buffer reallocation.
    resizeCallback?.()
    expect(widthSetter).not.toHaveBeenCalled()
    expect(heightSetter).not.toHaveBeenCalled()
  })

  it('throttles active rAF drawing to 100ms and skips clean ticks', async () => {
    const wrapper = mountGraphic({ bitfield: '0000', active: true })
    expect(clearRectCount).toBe(1)
    expect(frames.size).toBe(1)

    await wrapper.setProps({ bitfield: 'f000' })
    await wrapper.setProps({ bitfield: 'ff00' })

    // Ticks before 100ms must not redraw.
    flushFrame(1040)
    flushFrame(1080)
    expect(clearRectCount).toBe(1)

    // Tick at >= 100ms redraws once and paints the one-shot glow overlay.
    opsHistory = []
    flushFrame(1100)
    expect(clearRectCount).toBe(2)
    expect(opsHistory.some((op) => op.op === 'fill' && op.globalAlpha === 0.3 && op.rects === 2)).toBe(true)

    // Subsequent tick with no dirty data skips drawing.
    flushFrame(1250)
    expect(clearRectCount).toBe(2)
  })

  it('registers passive scroll listener, stops rAF on pause/complete, flushes final clean frame, and cleans up on unmount', async () => {
    const addSpy = vi.spyOn(HTMLElement.prototype, 'addEventListener')
    const removeSpy = vi.spyOn(HTMLElement.prototype, 'removeEventListener')

    const wrapper = mountGraphic({ bitfield: '0000', active: true })
    const scrollAddCall = addSpy.mock.calls.find(([event]) => event === 'scroll')
    expect(scrollAddCall?.[2]).toEqual({ passive: true })

    // Update bitfield without waiting 100ms, then mark inactive (completed/paused).
    await wrapper.setProps({ bitfield: 'ffff' })
    opsHistory = []
    await wrapper.setProps({ active: false })
    await nextTick()

    expect(frames.size).toBe(0)
    expect(clearRectCount).toBe(2)
    // Final static frame clears transient glow overlays.
    expect(opsHistory.some((op) => op.op === 'fill' && op.globalAlpha === 0.3)).toBe(false)

    // Unmount cleans up listeners and ResizeObserver.
    wrapper.unmount()
    expect(removeSpy.mock.calls.some(([event]) => event === 'scroll')).toBe(true)
    expect(disconnectMock).toHaveBeenCalledTimes(1)
  })
})
