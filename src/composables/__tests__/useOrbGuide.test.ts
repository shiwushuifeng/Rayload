import { beforeEach, expect, it, vi } from 'vitest'
import { useOrbGuide } from '../useOrbGuide'
import * as native from '../useAndroidNative'
vi.mock('../useAndroidNative', () => ({
  readAndroidFloatOrbEnabled: vi.fn(),
  readAndroidFloatOrbOverlayStatus: vi.fn(),
  requestAndroidFloatOrbOverlayPermission: vi.fn(),
  setAndroidFloatOrbEnabled: vi.fn(),
}))
beforeEach(() => {
  localStorage.clear()
  vi.resetAllMocks()
})
it('dismisses once across restarts', () => {
  const guide = useOrbGuide()
  guide.created(true)
  expect(guide.visible.value).toBe(true)
  guide.dismiss()
  const again = useOrbGuide()
  again.created(true)
  expect(again.visible.value).toBe(false)
  expect(native.setAndroidFloatOrbEnabled).not.toHaveBeenCalled()
})
it('skips desktop and enabled overlays', () => {
  const guide = useOrbGuide()
  guide.created(false)
  expect(guide.visible.value).toBe(false)
  vi.mocked(native.readAndroidFloatOrbEnabled).mockReturnValue(true)
  guide.created(true)
  expect(guide.visible.value).toBe(false)
})
it('enables after the permission return only once', () => {
  const guide = useOrbGuide()
  guide.created(true)
  guide.enable()
  expect(native.requestAndroidFloatOrbOverlayPermission).toHaveBeenCalledOnce()
  expect(native.setAndroidFloatOrbEnabled).not.toHaveBeenCalled()
  vi.mocked(native.readAndroidFloatOrbOverlayStatus).mockReturnValue('granted')
  guide.resume()
  guide.resume()
  expect(native.setAndroidFloatOrbEnabled).toHaveBeenCalledOnce()
})
it('starts directly with permission', () => {
  vi.mocked(native.readAndroidFloatOrbOverlayStatus).mockReturnValue('granted')
  const guide = useOrbGuide()
  guide.created(true)
  guide.enable()
  expect(native.setAndroidFloatOrbEnabled).toHaveBeenCalledWith(true)
})
