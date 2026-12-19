import { ref } from 'vue'
import {
  readAndroidFloatOrbEnabled,
  readAndroidFloatOrbOverlayStatus,
  requestAndroidFloatOrbOverlayPermission,
  setAndroidFloatOrbEnabled,
} from './useAndroidNative'

const seen = 'rayload.orb.first-download'
const pending = 'rayload.orb.awaiting-overlay'
export function useOrbGuide() {
  const visible = ref(false)
  function created(android: boolean) {
    if (!android || localStorage.getItem(seen)) return
    localStorage.setItem(seen, '1')
    visible.value = !readAndroidFloatOrbEnabled()
  }
  function dismiss() {
    visible.value = false
  }
  function resume() {
    if (!localStorage.getItem(pending) || document.hidden) return
    localStorage.removeItem(pending)
    if (readAndroidFloatOrbOverlayStatus() === 'granted') {
      setAndroidFloatOrbEnabled(true)
      window.dispatchEvent(new Event('rayload-float-orb-changed'))
    }
  }
  function enable() {
    dismiss()
    localStorage.setItem(pending, '1')
    if (readAndroidFloatOrbOverlayStatus() === 'granted') resume()
    else requestAndroidFloatOrbOverlayPermission()
  }
  return { visible, created, dismiss, enable, resume }
}
