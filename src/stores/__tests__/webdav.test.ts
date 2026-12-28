import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useWebDavStore, validateWebDavUriInput, type WebDavTargetSummary } from '../webdav'

const invokeMock = vi.fn()
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}))

describe('validateWebDavUriInput', () => {
  it('accepts single HTTP, HTTPS, and FTP URLs', () => {
    expect(validateWebDavUriInput('https://example.com/archive.zip')).toEqual({
      valid: true,
      uri: 'https://example.com/archive.zip',
    })
    expect(validateWebDavUriInput('  http://files.local/movie.mkv  ')).toEqual({
      valid: true,
      uri: 'http://files.local/movie.mkv',
    })
    expect(validateWebDavUriInput('ftp://ftp.example.org/pub/readme.txt')).toEqual({
      valid: true,
      uri: 'ftp://ftp.example.org/pub/readme.txt',
    })
  })

  it('rejects multi-line URIs, magnet, ed2k, torrent, and metalink inputs', () => {
    expect(validateWebDavUriInput('')).toEqual({ valid: false, reason: 'empty' })
    expect(validateWebDavUriInput('https://a.com/1.bin\nhttps://a.com/2.bin')).toEqual({
      valid: false,
      reason: 'multi-uri',
    })
    expect(validateWebDavUriInput('magnet:?xt=urn:btih:abcdef')).toEqual({
      valid: false,
      reason: 'multi-file-unsupported',
    })
    expect(validateWebDavUriInput('ed2k://|file|a|1|hash|/')).toEqual({
      valid: false,
      reason: 'multi-file-unsupported',
    })
    expect(validateWebDavUriInput('https://example.com/ubuntu.torrent')).toEqual({
      valid: false,
      reason: 'multi-file-unsupported',
    })
    expect(validateWebDavUriInput('https://example.com/file.metalink')).toEqual({
      valid: false,
      reason: 'multi-file-unsupported',
    })
    expect(validateWebDavUriInput('https://example.com/file.meta4')).toEqual({
      valid: false,
      reason: 'multi-file-unsupported',
    })
    expect(validateWebDavUriInput('thunder://QUFodHRwOi8vZXhhbXBsZS5jb20vYS56aXBaWg==')).toEqual({
      valid: false,
      reason: 'multi-file-unsupported',
    })
    expect(validateWebDavUriInput('# comment line\n\nhttps://example.com/ok.bin')).toEqual({
      valid: true,
      uri: 'https://example.com/ok.bin',
    })
    expect(validateWebDavUriInput('not a url')).toEqual({
      valid: false,
      reason: 'invalid-uri',
    })
  })
})

describe('useWebDavStore', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    invokeMock.mockReset()
  })

  it('loads, saves, and deletes targets', async () => {
    const target: WebDavTargetSummary = {
      id: 'dav-1',
      name: 'Home NAS',
      baseUrl: 'https://nas.local:5006/dav',
      remoteDir: '/downloads',
      username: 'alice',
      hasPassword: true,
      verifyTls: true,
      createdAt: '2026-12-21T00:00:00Z',
      updatedAt: '2026-12-21T00:00:00Z',
    }
    invokeMock.mockResolvedValueOnce([target])
    const store = useWebDavStore()
    await store.loadTargets()
    expect(store.targets).toHaveLength(1)
    expect(store.hasTargets).toBe(true)

    const updated = { ...target, name: 'Office NAS' }
    invokeMock.mockResolvedValueOnce(updated)
    await store.saveTarget({
      id: 'dav-1',
      name: 'Office NAS',
      baseUrl: target.baseUrl,
      remoteDir: target.remoteDir,
      username: target.username,
      verifyTls: true,
    })
    expect(store.targets[0].name).toBe('Office NAS')

    invokeMock.mockResolvedValueOnce(true)
    await store.deleteTarget('dav-1')
    expect(store.targets).toHaveLength(0)
  })

  it('tracks upload state updates and removes cancelled uploads', () => {
    const store = useWebDavStore()
    store.applyUploadUpdate({
      gid: 'gid-1',
      targetId: 'dav-1',
      targetName: 'Home NAS',
      remoteDir: '/downloads',
      stagingPath: '/tmp/gid-1/file.zip',
      localSize: 1000,
      uploadedBytes: 500,
      state: 'uploading',
      updatedAt: '2026-12-21T00:00:00Z',
    })
    expect(store.getUpload('gid-1')?.state).toBe('uploading')
    expect(store.getUpload('gid-1')?.uploadedBytes).toBe(500)

    store.applyUploadUpdate({ gid: 'gid-1', state: 'cancelled' })
    expect(store.getUpload('gid-1')).toBeUndefined()
  })

  it('forwards requestId on addUriToTarget and handles retry and cancel commands', async () => {
    const store = useWebDavStore()
    invokeMock.mockResolvedValueOnce('gid-handoff')
    const gid = await store.addUriToTarget(['https://example.com/file.iso'], {}, 'dav-1', 'req-42')
    expect(gid).toBe('gid-handoff')
    expect(invokeMock).toHaveBeenCalledWith('webdav_add_uri', {
      uris: ['https://example.com/file.iso'],
      options: {},
      targetId: 'dav-1',
      requestId: 'req-42',
    })

    invokeMock.mockResolvedValueOnce(undefined)
    await store.retryUpload('gid-handoff')
    expect(invokeMock).toHaveBeenCalledWith('webdav_retry_upload', { gid: 'gid-handoff' })

    store.applyUploadUpdate({ gid: 'gid-handoff', state: 'failed' })
    invokeMock.mockResolvedValueOnce(undefined)
    await store.cancelUpload('gid-handoff')
    expect(invokeMock).toHaveBeenCalledWith('webdav_cancel_upload', { gid: 'gid-handoff' })
    expect(store.getUpload('gid-handoff')).toBeUndefined()
  })
})
