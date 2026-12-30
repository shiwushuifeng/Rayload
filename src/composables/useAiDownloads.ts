import { invoke } from '@tauri-apps/api/core'
import { arch as osArch } from '@tauri-apps/plugin-os'
import { getRayloadNativeBridge } from './useAndroidNative'
import { usePlatform } from './usePlatform'
import {
  adapters,
  matchLocal,
  mergeResults,
  normalizeProvider,
  parseIntent,
  requiresApiKey,
  validDownload,
  type Settings,
  type Source,
  type Inventory,
  type Resource,
  type TargetArch,
  type TargetOs,
  type TargetPlatformInfo,
} from '@shared/utils/aiDownloads'

export interface AiTestResult {
  ok: boolean
  latencyMs: number
  modelCount?: number
  message: string
}

export interface AiSourceTestResult {
  ok: boolean
  latencyMs: number
  count: number
  message: string
}

export interface AiPluginSourceInfo {
  file: string
  id: string
  name: string
  runtime: string
  description: string
}

export interface AiCandidateVerification {
  reachable: boolean
  status: number
  latencyMs: number
  finalUrl: string
  finalHost: string
  isHttps: boolean
  contentType: string
  contentLength: number
  filename: string
  isHtmlPage: boolean
  isExecutable: boolean
  error?: string
}

interface PluginListEntry {
  file: string
  id: string
  name: string
  runtime?: string
  description?: string
}

interface PluginResolveResult {
  url?: string
  filename?: string
  name?: string
  description?: string
  size?: number
  version?: string
  items?: Array<{
    url?: string
    name?: string
    filename?: string
    type?: string
    version?: string
    description?: string
    size?: number
  }>
}

/**
 * Unified AI request dispatcher:
 * - All LLM, config vault, test, model discovery, and basic source calls go
 *   through the shared Rust `ai_download_request` command (works on both
 *   Desktop and Android via `PlatformSecretVault` + `reqwest`).
 * - For `op: 'local'` on Android, uses the native bridge when available so
 *   installed Android apps (`PackageManager`) are included in local detection.
 */
export async function aiRequest(request: Record<string, unknown>): Promise<string> {
  if (request.op === 'local') {
    const bridge = getRayloadNativeBridge()
    if (bridge?.startAiRequest && bridge.pollAiRequest) {
      try {
        const id = bridge.startAiRequest(JSON.stringify(request))
        const deadline = Date.now() + 15000
        while (Date.now() < deadline) {
          await new Promise((resolve) => setTimeout(resolve, 100))
          const reply = bridge.pollAiRequest(id)
          if (reply) {
            const response: { data?: string | null } = JSON.parse(reply)
            if (typeof response.data === 'string') return response.data
            break
          }
        }
      } catch {
        // Fall back to Rust local file scan below.
      }
    }
  }
  return invoke<string>('ai_download_request', { request })
}

export async function loadSettings(): Promise<Settings> {
  const settings: Settings = JSON.parse(await aiRequest({ op: 'load' }))
  const provider = normalizeProvider(settings.provider)
  if (provider) settings.provider = provider
  if (!settings.approvalPolicy) {
    settings.approvalPolicy = settings.requireApproval === false ? 'off' : 'always'
  }
  settings.requireApproval = settings.approvalPolicy !== 'off'
  if (settings.enableWebSearch === undefined) settings.enableWebSearch = true
  if (settings.enablePluginSources === undefined) settings.enablePluginSources = true
  if (!Array.isArray(settings.trustedDomains)) settings.trustedDomains = []
  if (!Array.isArray(settings.pluginSourceFiles)) settings.pluginSourceFiles = []
  if (!Array.isArray(settings.sources)) settings.sources = []
  return settings
}

export async function trustAiDomain(domain: string): Promise<void> {
  await aiRequest({ op: 'trust_domain', domain })
}

export async function verifyAiCandidate(url: string): Promise<AiCandidateVerification> {
  const raw = await aiRequest({ op: 'verify_candidate', url })
  return JSON.parse(raw) as AiCandidateVerification
}

export async function saveSettings(config: Settings): Promise<void> {
  await aiRequest({ op: 'save', config })
}

export async function testAiConnection(config?: Settings): Promise<AiTestResult> {
  const raw = await aiRequest(config ? { op: 'test', config } : { op: 'test' })
  return JSON.parse(raw) as AiTestResult
}

export async function fetchAiModels(config?: Settings): Promise<string[]> {
  const raw = await aiRequest(config ? { op: 'models', config } : { op: 'models' })
  const parsed = JSON.parse(raw) as unknown
  return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === 'string') : []
}

export async function testAiSource(source: Source): Promise<AiSourceTestResult> {
  const raw = await aiRequest({ op: 'test_source', source })
  return JSON.parse(raw) as AiSourceTestResult
}

export async function listInstalledPluginSources(): Promise<AiPluginSourceInfo[]> {
  try {
    const entries = await invoke<PluginListEntry[]>('plugin_list')
    return entries.map((e) => ({
      file: e.file,
      id: e.id,
      name: e.name || e.id,
      runtime: e.runtime || 'rule',
      description: e.description || '',
    }))
  } catch {
    return []
  }
}

async function queryPluginSources(
  config: Settings,
  rawQuery: string,
  terms: string[],
): Promise<Resource[]> {
  if (config.enablePluginSources === false) return []
  const installed = await listInstalledPluginSources()
  if (!installed.length) return []
  const allowlist = config.pluginSourceFiles ?? []
  const selected = allowlist.length > 0 ? installed.filter((p) => allowlist.includes(p.file)) : installed
  if (!selected.length) return []

  const settled = await Promise.allSettled(
    selected.map(async (plugin): Promise<Resource[]> => {
      const targetUrl = /^https?:\/\//i.test(rawQuery)
        ? rawQuery
        : `https://ai.rayload.local/search?q=${encodeURIComponent(terms[0] || rawQuery)}`
      const resolved = await invoke<PluginResolveResult>('plugin_resolve', {
        file: plugin.file,
        url: targetUrl,
        variables: { query: rawQuery, terms: terms.join(',') },
      })
      const out: Resource[] = []
      const pushCandidate = (
        url: string | undefined,
        name: string | undefined,
        filename: string | undefined,
        type: string | undefined,
        version: string | undefined,
        description: string | undefined,
        size: number | undefined,
      ) => {
        if (!url || !validDownload(url)) return
        const resolvedFilename =
          filename?.trim() ||
          (() => {
            try {
              return decodeURIComponent(new URL(url).pathname.split('/').pop() || '')
            } catch {
              return ''
            }
          })()
        const ext = type?.trim() || resolvedFilename.split('.').pop()?.toLowerCase() || 'file'
        out.push({
          name: name?.trim() || resolvedFilename || plugin.name,
          filename: resolvedFilename,
          type: ext,
          url,
          version: version?.trim() || '',
          description: description?.trim() || plugin.description,
          size: typeof size === 'number' && size > 0 ? size : 0,
          packageName: '',
          source: plugin.name,
          sourceTier: 'plugin',
        })
      }
      if (Array.isArray(resolved.items)) {
        for (const item of resolved.items) {
          pushCandidate(
            item.url,
            item.name,
            item.filename,
            item.type,
            item.version,
            item.description,
            item.size,
          )
        }
      } else if (resolved.url) {
        pushCandidate(
          resolved.url,
          resolved.name,
          resolved.filename,
          undefined,
          resolved.version,
          resolved.description,
          resolved.size,
        )
      }
      return out
    }),
  )
  return settled.flatMap((r) => (r.status === 'fulfilled' ? r.value : []))
}

function detectTargetPlatform(): TargetPlatformInfo {
  const { platform } = usePlatform()
  const rawOs = platform.value
  const os: TargetOs =
    rawOs === 'android' || rawOs === 'windows' || rawOs === 'linux' || rawOs === 'macos' ? rawOs : 'desktop'
  let arch: TargetArch = ''
  try {
    const rawArch = osArch().toLowerCase()
    if (rawArch === 'aarch64' || rawArch === 'arm64') arch = 'arm64'
    else if (rawArch === 'x86_64' || rawArch === 'amd64' || rawArch === 'x64') arch = 'x86_64'
  } catch {
    // Arch detection unavailable in test/SSR context.
  }
  return { os, arch }
}

async function queryWebSearch(
  config: Settings,
  rawQuery: string,
  terms: string[],
  target: TargetPlatformInfo,
): Promise<Resource[]> {
  if (config.enableWebSearch === false) return []
  try {
    const platformLabel = target.arch ? `${target.os} (${target.arch})` : target.os
    const raw = await aiRequest({ op: 'web_search', text: rawQuery, terms, platform: platformLabel })
    const parsed = JSON.parse(raw) as unknown
    if (!Array.isArray(parsed)) return []
    const out: Resource[] = []
    for (const row of parsed) {
      if (!row || typeof row !== 'object') continue
      const r = row as Record<string, unknown>
      const url = typeof r.url === 'string' ? r.url.trim() : ''
      const name = typeof r.name === 'string' ? r.name.trim() : ''
      if (!url || !name || !validDownload(url)) continue
      const filename =
        (typeof r.filename === 'string' && r.filename.trim()) ||
        (() => {
          try {
            return decodeURIComponent(new URL(url).pathname.split('/').pop() || '')
          } catch {
            return ''
          }
        })()
      const type =
        (typeof r.type === 'string' && r.type.trim()) || filename.split('.').pop()?.toLowerCase() || 'file'
      out.push({
        name,
        filename,
        type,
        url,
        version: typeof r.version === 'string' ? r.version.trim() : '',
        description: typeof r.description === 'string' ? r.description.trim() : '',
        reason: typeof r.reason === 'string' ? r.reason.trim() : '',
        thinking: typeof r.thinking === 'string' ? r.thinking.trim() : '',
        size: typeof r.size === 'number' && r.size > 0 ? r.size : 0,
        packageName: '',
        source: 'AI Web Search',
        sourceTier: 'web',
        isPage: Boolean(r.isPage) || type === 'page',
      })
    }
    return out
  } catch {
    return []
  }
}

export async function searchResources(text: string, dir: string) {
  const config = await loadSettings()
  const sources = config.sources.filter((s) => s.enabled)
  const hasPlugins = config.enablePluginSources !== false
  const hasWeb = config.enableWebSearch !== false
  const keyOk = !requiresApiKey(config) || Boolean(config.saved)
  if (!keyOk || !config.model.trim() || (!sources.length && !hasPlugins && !hasWeb)) throw Error('setup')

  const intent = await aiRequest({ op: 'model', text }).then(parseIntent)
  const target = detectTargetPlatform()

  const [inventory, basicGroups, pluginItems, webItems] = await Promise.all([
    aiRequest({ op: 'local', dir })
      .then((raw): Inventory => JSON.parse(raw))
      .catch(() => null),
    Promise.allSettled(
      sources.map(async (source) =>
        adapters[source.protocol].parse(
          await aiRequest({ op: 'source', id: source.id, terms: intent.terms }),
          source,
          target,
        ),
      ),
    ),
    queryPluginSources(config, text, intent.terms),
    queryWebSearch(config, text, intent.terms, target),
  ])

  const fulfilledBasic = basicGroups.flatMap((g) => (g.status === 'fulfilled' ? [g.value] : []))
  const allGroups: Resource[][] = [...fulfilledBasic]
  if (pluginItems.length > 0) allGroups.push(pluginItems)
  if (webItems.length > 0) allGroups.push(webItems)
  const merged = mergeResults(allGroups, intent)
  // Keep verified web-search items even if wording differs from strict token match
  const seenUrls = new Set(merged.map((i) => i.url))
  const results = [...merged, ...webItems.filter((w) => !seenUrls.has(w.url))]
  return {
    exact: intent.exact,
    partial: basicGroups.some((g) => g.status === 'rejected'),
    approvalPolicy: config.approvalPolicy ?? 'always',
    trustedDomains: config.trustedDomains ?? [],
    thinking: webItems.find((w) => w.thinking)?.thinking || '',
    items: results.map((item) => ({ ...item, local: inventory ? matchLocal(item, inventory) : null })),
  }
}
