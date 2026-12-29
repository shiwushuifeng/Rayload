/**
 * @fileoverview Centralized platform capability flags for Android vs Desktop (Windows/macOS/Linux).
 *
 * UI views and preference sections should read capabilities from this composable
 * instead of scattering ad-hoc `isAndroid` / `isWindows` / `isLinux` checks.
 */
import { computed, type ComputedRef } from 'vue'
import { usePlatform } from './usePlatform'

export interface PlatformCapabilities {
  isAndroid: ComputedRef<boolean>
  isWindows: ComputedRef<boolean>
  isMac: ComputedRef<boolean>
  isLinux: ComputedRef<boolean>
  isDesktop: ComputedRef<boolean>
  /** System tray, close-to-tray, lightweight mode, and exit confirmation dialog. */
  supportsTray: ComputedRef<boolean>
  /** OS login autostart toggle. */
  supportsAutostart: ComputedRef<boolean>
  /** Desktop WebView zoom control. */
  supportsWindowZoom: ComputedRef<boolean>
  /** Desktop Tauri floating speed window. */
  supportsDesktopFloatWindow: ComputedRef<boolean>
  /** Android native SYSTEM_ALERT_WINDOW floating orb overlay. */
  supportsAndroidFloatOrb: ComputedRef<boolean>
  /** Android launcher icon alias switcher. */
  supportsAndroidAppIcon: ComputedRef<boolean>
  /** Android permission center & foreground service controls. */
  supportsAndroidPermissions: ComputedRef<boolean>
  /** Android SAF document tree picker. */
  supportsSafPicker: ComputedRef<boolean>
  /** Desktop "Open config folder" file-manager action. */
  supportsOpenConfigFolder: ComputedRef<boolean>
  /** OS system proxy detection & bypass rules. */
  supportsSystemProxy: ComputedRef<boolean>
  /** macOS Dock badge speed indicator. */
  supportsDockBadge: ComputedRef<boolean>
  /** macOS/Linux tray speedometer text. */
  supportsTraySpeedometer: ComputedRef<boolean>
  /** Linux GPU hardware acceleration toggle. */
  supportsLinuxGpuToggle: ComputedRef<boolean>
  /** `falloc` file allocation (unsupported on Windows). */
  supportsFalloc: ComputedRef<boolean>
  /** Editable Aria2 RPC listen port (fixed on Android). */
  supportsEditableRpcPort: ComputedRef<boolean>
  /** Mobile task card action bar layout selector (fit / compact / scroll). */
  supportsMobileActionBarMode: ComputedRef<boolean>
}

export function usePlatformCapabilities(): PlatformCapabilities {
  const { isAndroid, isWindows, isMac, isLinux } = usePlatform()
  const isDesktop = computed(() => !isAndroid.value)

  return {
    isAndroid,
    isWindows,
    isMac,
    isLinux,
    isDesktop,
    supportsTray: isDesktop,
    supportsAutostart: isDesktop,
    supportsWindowZoom: isDesktop,
    supportsDesktopFloatWindow: isDesktop,
    supportsAndroidFloatOrb: isAndroid,
    supportsAndroidAppIcon: isAndroid,
    supportsAndroidPermissions: isAndroid,
    supportsSafPicker: isAndroid,
    supportsOpenConfigFolder: isDesktop,
    supportsSystemProxy: isDesktop,
    supportsDockBadge: isMac,
    supportsTraySpeedometer: computed(() => isMac.value || isLinux.value),
    supportsLinuxGpuToggle: isLinux,
    supportsFalloc: computed(() => !isWindows.value),
    supportsEditableRpcPort: isDesktop,
    supportsMobileActionBarMode: isAndroid,
  }
}
