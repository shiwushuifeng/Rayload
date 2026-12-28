import { invoke } from '@tauri-apps/api/core'
import { getRayloadNativeBridge } from './useAndroidNative'
import {
  adapters,
  matchLocal,
  mergeResults,
  normalizeProvider,
  parseIntent,
  type Settings,
  type Inventory,
} from '@shared/utils/aiDownloads'

export async function aiRequest(request: object) {
  const bridge = getRayloadNativeBridge()
  if (bridge?.startAiRequest && bridge.pollAiRequest) {
    const id = bridge.startAiRequest(JSON.stringify(request))
    const deadline = Date.now() + 30000
    while (Date.now() < deadline) {
      await new Promise((resolve) => setTimeout(resolve, 100))
      const reply = bridge.pollAiRequest(id)
      if (reply) {
        const response: { data?: string | null } = JSON.parse(reply)
        if (typeof response.data !== 'string') throw Error('request')
        return response.data
      }
    }
    throw Error('timeout')
  }
  return invoke<string>('ai_download_request', { request })
}
export async function loadSettings(): Promise<Settings> {
  const settings: Settings = JSON.parse(await aiRequest({ op: 'load' }))
  // Older builds stored the Claude option as "claude"; Anthropic is the
  // provider name that replaced it.
  const provider = normalizeProvider(settings.provider)
  if (provider) settings.provider = provider
  return settings
}
export async function searchResources(text: string, dir: string) {
  const config = await loadSettings()
  const sources = config.sources.filter((s) => s.enabled)
  if (!config.saved || !config.model || !sources.length) throw Error('setup')
  const [intent, inventory, groups] = await Promise.all([
    aiRequest({ op: 'model', text }).then(parseIntent),
    aiRequest({ op: 'local', dir })
      .then((raw): Inventory => JSON.parse(raw))
      .catch(() => null),
    Promise.allSettled(
      sources.map(async (source) =>
        adapters[source.protocol].parse(await aiRequest({ op: 'source', id: source.id }), source),
      ),
    ),
  ])
  const results = mergeResults(
    groups.flatMap((g) => (g.status === 'fulfilled' ? [g.value] : [])),
    intent,
  )
  return {
    exact: intent.exact,
    partial: groups.some((g) => g.status === 'rejected'),
    items: results.map((item) => ({ ...item, local: inventory ? matchLocal(item, inventory) : null })),
  }
}
