import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const mockInvoke = vi.hoisted(() => vi.fn())
const mockListen = vi.hoisted(() => vi.fn())

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }))
vi.mock('@tauri-apps/api/event', () => ({ listen: mockListen }))

import { parseWebTransferQr, useWebTransferStore } from '../webTransfer'

describe('useWebTransferStore', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    mockInvoke.mockReset()
    mockListen.mockReset().mockResolvedValue(() => {})
  })

  it('parses valid transfer#code QR URLs and rejects invalid payloads', () => {
    expect(parseWebTransferQr('http://192.168.1.42:8080/transfer#code=ab12cd34')).toEqual({
      address: 'http://192.168.1.42:8080',
      code: 'AB12CD34',
    })
    expect(parseWebTransferQr('http://[fe80::1]:6767/transfer/#code=XYZ98765')).toEqual({
      address: 'http://[fe80::1]:6767',
      code: 'XYZ98765',
    })
    expect(parseWebTransferQr('{"type":"rayload-lan"}')).toBeNull()
    expect(parseWebTransferQr('http://192.168.1.42:6767/transfer')).toBeNull()
  })

  it('manages service toggle, code refresh, session revocation, and local file actions', async () => {
    const store = useWebTransferStore()
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'web_transfer_set_enabled') {
        return {
          enabled: true,
          port: 7777,
          addresses: ['http://192.168.1.10:7777/transfer'],
          pairingCode: 'ABCD2345',
          expiresAt: Date.now() + 600_000,
          activeSessions: 1,
          receiveDir: '/downloads/WebTransfer',
          activeUploads: [],
        }
      }
      if (cmd === 'web_transfer_list_files') {
        return [{ id: 'f1', name: 'movie.mp4', size: 1024, source: 'task' }]
      }
      if (cmd === 'web_transfer_refresh_code') {
        return {
          enabled: true,
          port: 7777,
          addresses: ['http://192.168.1.10:7777/transfer'],
          pairingCode: 'EFGH6789',
          expiresAt: Date.now() + 600_000,
          activeSessions: 1,
          receiveDir: '/downloads/WebTransfer',
          activeUploads: [],
        }
      }
      if (cmd === 'web_transfer_revoke_sessions') {
        return {
          enabled: true,
          port: 7777,
          addresses: ['http://192.168.1.10:7777/transfer'],
          pairingCode: 'EFGH6789',
          expiresAt: Date.now() + 600_000,
          activeSessions: 0,
          receiveDir: '/downloads/WebTransfer',
          activeUploads: [],
        }
      }
      if (cmd === 'web_transfer_import_files') {
        return [{ id: 'f2', name: 'note.txt', size: 12, source: 'received' }]
      }
      return undefined
    })

    await store.setEnabled(true)
    expect(store.status.enabled).toBe(true)
    expect(store.status.port).toBe(7777)
    expect(store.files).toHaveLength(1)

    await store.refreshCode()
    expect(store.status.pairingCode).toBe('EFGH6789')

    await store.revokeSessions()
    expect(store.status.activeSessions).toBe(0)

    await store.importFiles(['/tmp/note.txt'])
    expect(mockInvoke).toHaveBeenCalledWith('web_transfer_import_files', { paths: ['/tmp/note.txt'] })

    await store.deleteReceived('f2')
    expect(mockInvoke).toHaveBeenCalledWith('web_transfer_delete_received', { id: 'f2' })
  })

  it('connects to a remote Web Transfer peer, uploads, downloads, and disconnects', async () => {
    const store = useWebTransferStore()
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'web_transfer_remote_connect') {
        return {
          sessionId: 'sess-1',
          baseUrl: 'http://192.168.1.25:6767',
          files: [{ id: 'rf1', name: 'remote.zip', size: 2048, source: 'received' }],
        }
      }
      if (cmd === 'web_transfer_remote_files') {
        return [{ id: 'rf1', name: 'remote.zip', size: 2048, source: 'received' }]
      }
      if (cmd === 'web_transfer_remote_download') {
        return '/downloads/WebTransfer/remote.zip'
      }
      if (cmd === 'web_transfer_list_files') {
        return [{ id: 'f-local', name: 'remote.zip', size: 2048, source: 'received' }]
      }
      return undefined
    })

    await store.connectRemote('192.168.1.25:6767', 'ABCD2345')
    expect(store.remoteSession?.sessionId).toBe('sess-1')
    expect(store.remoteSession?.files).toHaveLength(1)

    await store.uploadToRemote('/tmp/send.bin')
    expect(mockInvoke).toHaveBeenCalledWith('web_transfer_remote_upload', {
      sessionId: 'sess-1',
      path: '/tmp/send.bin',
    })

    const saved = await store.downloadFromRemote('rf1', 'remote.zip')
    expect(saved).toBe('/downloads/WebTransfer/remote.zip')

    await store.disconnectRemote()
    expect(store.remoteSession).toBeNull()
    expect(mockInvoke).toHaveBeenCalledWith('web_transfer_remote_disconnect', { sessionId: 'sess-1' })
  })
})
