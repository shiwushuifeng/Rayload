/** Typed access to the Android WebView bridge used by Rayload's native shell. */

export type AndroidPermissionStatus = 'granted' | 'denied' | 'unavailable'

interface RayloadNativeBridge {
  startAiRequest?(raw: string): string
  pollAiRequest?(id: string): string
  lightTap(): void
  chooseDirectory(): void
  shareFile(path: string): boolean
  openFile(path: string): boolean
  installPackage(path: string): boolean
  setAppIcon(style: 'purple' | 'gold' | 'blue' | 'teal'): boolean
  storagePermissionStatus(): string
  requestStoragePermission(): void
  notificationPermissionStatus(): string
  requestNotificationPermission(): void
  localNetworkPermissionStatus(): string
  requestLocalNetworkPermission(): void
  openAppSettings?(): boolean
  batteryOptimizationStatus(): string
  requestBatteryOptimizationExemption(): void
  installPermissionStatus(): string
  requestInstallPermission(): void
  clipboardPermissionStatus(): string
  requestClipboardPermission(): void
  localIpAddress(): string
  floatOrbEnabled(): boolean
  floatOrbOverlayStatus(): string
  requestFloatOrbOverlayPermission(): void
  setFloatOrbEnabled(enabled: boolean): boolean
  floatOrbOptions(): string
  setFloatOrbOptions(raw: string): boolean
  floatOrbPanelScale(): number
  setFloatOrbPanelScale(scale: number): boolean
  floatOrbTheme(): string
  setFloatOrbTheme(color: string): boolean
  setFloatOrbPalette?(raw: string): boolean
  setEngineCredentials(port: number, secret: string): void
  setEnginePaused(paused: boolean): void
  setEngineNotificationQuiet(quiet: boolean): void
  setKeepScreenOn(enabled: boolean): void
  restartApp(): void
  consumeNewDownloadRequest?(): boolean
}

declare global {
  interface Window {
    RayloadNative?: RayloadNativeBridge
  }
}

interface DirectorySelectionDetail {
  path?: string
  message?: string
}

function normalizeStatus(value: string | undefined): AndroidPermissionStatus {
  return value === 'granted' || value === 'denied' ? value : 'unavailable'
}

export function getRayloadNativeBridge(): RayloadNativeBridge | null {
  return typeof window === 'undefined' ? null : (window.RayloadNative ?? null)
}

export function readAndroidPermissionStatuses(): Record<
  'storage' | 'notification' | 'local-network' | 'battery' | 'install' | 'clipboard',
  AndroidPermissionStatus
> {
  const bridge = getRayloadNativeBridge()
  if (!bridge) {
    return {
      storage: 'unavailable',
      notification: 'unavailable',
      'local-network': 'unavailable',
      battery: 'unavailable',
      install: 'unavailable',
      clipboard: 'unavailable',
    }
  }
  const read = (status: () => string): AndroidPermissionStatus => {
    try {
      return normalizeStatus(status())
    } catch {
      return 'unavailable'
    }
  }
  return {
    storage: read(() => bridge.storagePermissionStatus()),
    notification: read(() => bridge.notificationPermissionStatus()),
    'local-network': read(() => bridge.localNetworkPermissionStatus()),
    battery: read(() => bridge.batteryOptimizationStatus()),
    install: read(() => bridge.installPermissionStatus()),
    clipboard: read(() => bridge.clipboardPermissionStatus()),
  }
}

export function requestAndroidStoragePermission(): void {
  getRayloadNativeBridge()?.requestStoragePermission()
}

export function requestAndroidNotificationPermission(): void {
  getRayloadNativeBridge()?.requestNotificationPermission()
}

/** Android 17 runtime grant required for LAN discovery and peer connections. */
export function readAndroidLocalNetworkPermissionStatus(): AndroidPermissionStatus {
  try {
    return normalizeStatus(getRayloadNativeBridge()?.localNetworkPermissionStatus())
  } catch {
    return 'unavailable'
  }
}

export function requestAndroidLocalNetworkPermission(): void {
  getRayloadNativeBridge()?.requestLocalNetworkPermission()
}

export function openAndroidAppSettings(): boolean {
  try {
    return Boolean(getRayloadNativeBridge()?.openAppSettings?.())
  } catch {
    return false
  }
}

export function requestAndroidBatteryOptimizationExemption(): void {
  getRayloadNativeBridge()?.requestBatteryOptimizationExemption()
}

/** Shows the native consent dialog for foreground-only clipboard link detection. */
export function requestAndroidClipboardPermission(): void {
  getRayloadNativeBridge()?.requestClipboardPermission()
}

/** Opens the system screen that allows this app to install unknown APK files. */
export function requestAndroidInstallPermission(): void {
  getRayloadNativeBridge()?.requestInstallPermission()
}

/** Returns the active Wi-Fi/Ethernet IPv4 address, or an empty string. */
export function readAndroidLocalIp(): string {
  return getRayloadNativeBridge()?.localIpAddress() ?? ''
}

/** Android-only download orb; false on desktop and in the demo. */
export function readAndroidFloatOrbEnabled(): boolean {
  try {
    return getRayloadNativeBridge()?.floatOrbEnabled() ?? false
  } catch {
    return false
  }
}

/** `granted` only after the user allows "display over other apps". */
export function readAndroidFloatOrbOverlayStatus(): AndroidPermissionStatus {
  try {
    return normalizeStatus(getRayloadNativeBridge()?.floatOrbOverlayStatus())
  } catch {
    return 'unavailable'
  }
}

/** Opens the system overlay-permission screen for Rayload. */
export function requestAndroidFloatOrbOverlayPermission(): void {
  getRayloadNativeBridge()?.requestFloatOrbOverlayPermission()
}

/**
 * Persists the switch and starts/stops the native overlay service.
 * Returns false when the system grant is still missing.
 */
export function setAndroidFloatOrbEnabled(enabled: boolean): boolean {
  try {
    return getRayloadNativeBridge()?.setFloatOrbEnabled(enabled) ?? false
  } catch {
    return false
  }
}

export interface AndroidFloatOrbOptions {
  showSession: boolean
  showCounts: boolean
  showConnectionQuality: boolean
  showCurrent: boolean
  showHistory: boolean
  showTaskList: boolean
  showQuickActions: boolean
  showLanDevices: boolean
  showSpeedLimit: boolean
  showEngineActions: boolean
}

export const DEFAULT_ANDROID_FLOAT_ORB_OPTIONS: AndroidFloatOrbOptions = {
  showSession: true,
  showCounts: true,
  showConnectionQuality: true,
  showCurrent: true,
  showHistory: true,
  showTaskList: true,
  showQuickActions: true,
  showLanDevices: true,
  showSpeedLimit: true,
  showEngineActions: true,
}

/** Reads the native panel visibility switches, falling back to all-on. */
export function readAndroidFloatOrbOptions(): AndroidFloatOrbOptions {
  try {
    const raw = getRayloadNativeBridge()?.floatOrbOptions()
    if (!raw) return { ...DEFAULT_ANDROID_FLOAT_ORB_OPTIONS }
    const parsed = JSON.parse(raw) as Partial<AndroidFloatOrbOptions>
    return {
      showSession: parsed.showSession !== false,
      showCounts: parsed.showCounts !== false,
      showConnectionQuality: parsed.showConnectionQuality !== false,
      showCurrent: parsed.showCurrent !== false,
      showHistory: parsed.showHistory !== false,
      showTaskList: parsed.showTaskList !== false,
      showQuickActions: parsed.showQuickActions !== false,
      showLanDevices: parsed.showLanDevices !== false,
      showSpeedLimit: parsed.showSpeedLimit !== false,
      showEngineActions: parsed.showEngineActions !== false,
    }
  } catch {
    return { ...DEFAULT_ANDROID_FLOAT_ORB_OPTIONS }
  }
}

/** Persists the switches in the orb's own SharedPreferences. */
export function setAndroidFloatOrbOptions(options: AndroidFloatOrbOptions): boolean {
  try {
    return getRayloadNativeBridge()?.setFloatOrbOptions(JSON.stringify(options)) ?? false
  } catch {
    return false
  }
}

/** Panel scale, clamped by the native side (defaults to 100%). */
export function readAndroidFloatOrbPanelScale(): number {
  try {
    const scale = getRayloadNativeBridge()?.floatOrbPanelScale()
    return typeof scale === 'number' && Number.isFinite(scale) ? Math.min(1, Math.max(0.6, scale)) : 1
  } catch {
    return 1
  }
}

export function setAndroidFloatOrbPanelScale(scale: number): boolean {
  try {
    return getRayloadNativeBridge()?.setFloatOrbPanelScale(scale) ?? false
  } catch {
    return false
  }
}

/** Mirrors the in-app M3 primary color so the overlay indicator follows the theme. */
export function syncAndroidFloatOrbTheme(color: string): boolean {
  try {
    return getRayloadNativeBridge()?.setFloatOrbTheme(color) ?? false
  } catch {
    return false
  }
}

/** Mirrors the full M3 light/dark surface and accent palette into the native overlay. */
export function syncAndroidFloatOrbPalette(palette: Record<string, string>): boolean {
  try {
    return getRayloadNativeBridge()?.setFloatOrbPalette?.(JSON.stringify(palette)) ?? false
  } catch {
    return false
  }
}

/** Shares the local aria2 RPC endpoint with the Android foreground service. */
export function syncAndroidEngineCredentials(port: number, secret: string): void {
  getRayloadNativeBridge()?.setEngineCredentials(port, secret)
}

/** Mirrors the global pause state into the foreground notification actions. */
export function setAndroidEnginePaused(paused: boolean): void {
  getRayloadNativeBridge()?.setEnginePaused(paused)
}

/** Switches the foreground-service notification between normal and minimal modes. */
export function syncAndroidNotificationMode(keepAlive: boolean): void {
  getRayloadNativeBridge()?.setEngineNotificationQuiet(!keepAlive)
}

/** Keeps the Android window awake while the full-screen download dashboard is open. */
export function setAndroidKeepScreenOn(enabled: boolean): void {
  getRayloadNativeBridge()?.setKeepScreenOn(enabled)
}

/** Restarts the Android host activity in a fresh process. */
export function restartAndroidApp(): void {
  getRayloadNativeBridge()?.restartApp()
}

export function shareAndroidFile(path: string): boolean {
  return getRayloadNativeBridge()?.shareFile(path) ?? false
}

/** Launches an Android ACTION_VIEW intent for a local file through FileProvider. */
export function openAndroidFile(path: string): boolean {
  return getRayloadNativeBridge()?.openFile(path) ?? false
}

/** Opens the system package installer for a downloaded APK. */
export function installAndroidPackage(path: string): boolean {
  return getRayloadNativeBridge()?.installPackage(path) ?? false
}

export function setAndroidAppIcon(style: 'purple' | 'gold' | 'blue' | 'teal'): boolean {
  return getRayloadNativeBridge()?.setAppIcon(style) ?? false
}

/** Opens Android's DocumentsUI tree picker and resolves the selected filesystem path. */
export function chooseAndroidDirectory(): Promise<string | null> {
  const bridge = getRayloadNativeBridge()
  if (!bridge) return Promise.resolve(null)

  return new Promise((resolve) => {
    let settled = false
    const cleanup = () => {
      window.removeEventListener('rayload-directory-selected', onSelected)
      window.removeEventListener('rayload-directory-selection-cancelled', onCancelled)
      window.removeEventListener('rayload-directory-selection-failed', onFailed)
    }
    const settle = (value: string | null) => {
      if (settled) return
      settled = true
      cleanup()
      resolve(value)
    }
    const onSelected = (event: Event) => {
      const detail = (event as CustomEvent<DirectorySelectionDetail>).detail
      settle(detail?.path?.trim() || null)
    }
    const onCancelled = () => settle(null)
    const onFailed = () => settle(null)

    window.addEventListener('rayload-directory-selected', onSelected)
    window.addEventListener('rayload-directory-selection-cancelled', onCancelled)
    window.addEventListener('rayload-directory-selection-failed', onFailed)
    bridge.chooseDirectory()
  })
}
