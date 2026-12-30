/** Persisted visibility for destinations in the compact bottom navigation. */
import { computed, reactive } from 'vue'

export const NAVIGATION_ITEM_KEYS = [
  'all',
  'progress',
  'failed',
  'completed',
  'keep-awake',
  'statistics',
  'lan-devices',
  'web-transfer',
  'ai-download',
  'plugins',
  'trash',
  'about',
] as const

export type NavigationItemKey = (typeof NAVIGATION_ITEM_KEYS)[number]
export type NavigationVisibility = Record<NavigationItemKey, boolean>

// v4 enables AI Download in the default compact bottom bar alongside All, Keep awake, Web transfer and About.
const STORAGE_KEY = 'rayload.bottom-navigation.visibility.v4'
const LEGACY_STORAGE_KEY = 'rayload.bottom-navigation.visibility.v3'

function createDefaults(): NavigationVisibility {
  return {
    all: true,
    progress: false,
    failed: false,
    completed: false,
    'keep-awake': true,
    statistics: false,
    'lan-devices': false,
    'web-transfer': true,
    'ai-download': true,
    plugins: false,
    trash: false,
    about: true,
  }
}

const visibility = reactive<NavigationVisibility>(createDefaults())
let hydrated = false

function persist(): void {
  if (typeof window === 'undefined') return
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(visibility))
  } catch {
    // Keep the in-memory configuration when storage is unavailable.
  }
}

function hydrate(): void {
  if (hydrated) return
  hydrated = true
  if (typeof window === 'undefined') return

  try {
    const raw = window.localStorage.getItem(STORAGE_KEY)
    const saved = JSON.parse(raw ?? window.localStorage.getItem(LEGACY_STORAGE_KEY) ?? 'null') as unknown
    if (!saved || typeof saved !== 'object' || Array.isArray(saved)) return
    for (const key of NAVIGATION_ITEM_KEYS) {
      const value = (saved as Record<string, unknown>)[key]
      if (typeof value === 'boolean') visibility[key] = value
    }
    if (!raw) {
      // Migrating from v3: turn on the new AI Download destination by default.
      visibility['ai-download'] = true
      persist()
    }
  } catch {
    // Invalid or unavailable storage falls back to all destinations visible.
  }
}

export function useNavigationVisibility() {
  hydrate()

  const visibleItems = computed(() => NAVIGATION_ITEM_KEYS.filter((key) => visibility[key]))

  function isItemVisible(key: NavigationItemKey): boolean {
    hydrate()
    return visibility[key]
  }

  function setItemVisible(key: NavigationItemKey, visible: boolean): void {
    hydrate()
    visibility[key] = visible
    persist()
  }

  function resetItems(): void {
    hydrate()
    Object.assign(visibility, createDefaults())
    persist()
  }

  return {
    visibility,
    visibleItems,
    isItemVisible,
    setItemVisible,
    resetItems,
  }
}
