export interface Credentials {
  url: string
  saved?: boolean
  secret?: string
}

export type SourceProtocol = 'json' | 'github-release' | 'github-search' | 'mirrorz' | 'fdroid'

export interface Source extends Credentials {
  id: string
  name: string
  enabled: boolean
  protocol: SourceProtocol
}

export type ProviderId =
  | 'openai'
  | 'anthropic'
  | 'gemini'
  | 'deepseek'
  | 'alibaba'
  | 'openrouter'
  | 'siliconflow'
  | 'azure'
  | 'ollama'
  | 'custom'

export interface ProviderPreset {
  id: ProviderId
  label: string
  url: string
  modelHint: string
  requiresKey: boolean
  supportsModelsEndpoint: boolean
}

export const providerPresets: readonly ProviderPreset[] = [
  {
    id: 'openai',
    label: 'OpenAI',
    url: 'https://api.openai.com/v1',
    modelHint: 'gpt-4o-mini',
    requiresKey: true,
    supportsModelsEndpoint: true,
  },
  {
    id: 'anthropic',
    label: 'Anthropic',
    url: 'https://api.anthropic.com/v1',
    modelHint: 'claude-sonnet-4-5',
    requiresKey: true,
    supportsModelsEndpoint: true,
  },
  {
    id: 'gemini',
    label: 'Google Gemini (OpenAI Compatible)',
    url: 'https://generativelanguage.googleapis.com/v1beta/openai',
    modelHint: 'gemini-2.5-flash',
    requiresKey: true,
    supportsModelsEndpoint: true,
  },
  {
    id: 'deepseek',
    label: 'DeepSeek',
    url: 'https://api.deepseek.com/v1',
    modelHint: 'deepseek-chat',
    requiresKey: true,
    supportsModelsEndpoint: true,
  },
  {
    id: 'alibaba',
    label: 'Alibaba Cloud (DashScope)',
    url: 'https://dashscope.aliyuncs.com/compatible-mode/v1',
    modelHint: 'qwen-plus',
    requiresKey: true,
    supportsModelsEndpoint: true,
  },
  {
    id: 'openrouter',
    label: 'OpenRouter',
    url: 'https://openrouter.ai/api/v1',
    modelHint: 'openai/gpt-4o-mini',
    requiresKey: true,
    supportsModelsEndpoint: true,
  },
  {
    id: 'siliconflow',
    label: 'SiliconFlow',
    url: 'https://api.siliconflow.cn/v1',
    modelHint: 'Qwen/Qwen2.5-7B-Instruct',
    requiresKey: true,
    supportsModelsEndpoint: true,
  },
  {
    id: 'azure',
    label: 'Azure OpenAI',
    url: 'https://your-resource.openai.azure.com/openai/deployments/your-deployment',
    modelHint: 'deployment-name',
    requiresKey: true,
    supportsModelsEndpoint: false,
  },
  {
    id: 'ollama',
    label: 'Ollama (Local)',
    url: 'http://127.0.0.1:11434/v1',
    modelHint: 'qwen2.5:7b',
    requiresKey: false,
    supportsModelsEndpoint: true,
  },
  {
    id: 'custom',
    label: 'Custom OpenAI-Compatible',
    url: 'https://api.example.com/v1',
    modelHint: 'model-id',
    requiresKey: false,
    supportsModelsEndpoint: true,
  },
]

export interface BasicSourceTemplate {
  key: string
  name: string
  protocol: SourceProtocol
  url: string
}

export const basicSourceTemplates: readonly BasicSourceTemplate[] = [
  {
    key: 'rayload',
    name: 'Rayload · GitHub',
    protocol: 'github-release',
    url: 'shiwushuifeng/Rayload',
  },
  {
    key: 'mirrorz-ustc',
    name: 'USTC MirrorZ (中科大)',
    protocol: 'mirrorz',
    url: 'https://mirrors.ustc.edu.cn/static/json/mirrorz.json',
  },
  {
    key: 'mirrorz',
    name: 'TUNA MirrorZ (清华)',
    protocol: 'mirrorz',
    url: 'https://mirrors.tuna.tsinghua.edu.cn/static/status/mirrorz.json',
  },
  {
    key: 'fdroid',
    name: 'F-Droid Official',
    protocol: 'fdroid',
    url: 'https://search.f-droid.org/api/search_apps',
  },
  {
    key: 'github-search',
    name: 'GitHub Releases Search',
    protocol: 'github-search',
    url: 'https://api.github.com/search/repositories',
  },
]

export function buildPresetSourcesForRegion(region: 'cn' | 'global', isAndroid: boolean): Source[] {
  const keys =
    region === 'cn'
      ? isAndroid
        ? ['rayload', 'mirrorz-ustc', 'mirrorz', 'fdroid', 'github-search']
        : ['rayload', 'mirrorz-ustc', 'mirrorz', 'github-search']
      : isAndroid
        ? ['rayload', 'fdroid', 'mirrorz', 'github-search']
        : ['rayload', 'mirrorz', 'github-search']
  return keys
    .map((key) => basicSourceTemplates.find((t) => t.key === key))
    .filter((tpl): tpl is BasicSourceTemplate => Boolean(tpl))
    .map((tpl) => ({
      id: `preset-${tpl.key}`,
      name: tpl.name,
      protocol: tpl.protocol,
      enabled: true,
      url: tpl.url,
    }))
}

export function normalizeProvider(value: string): ProviderId | null {
  const provider = value === 'claude' ? 'anthropic' : value
  for (const preset of providerPresets) {
    if (preset.id === provider) return preset.id
  }
  return null
}

export function isLocalOrLanUrl(raw: string): boolean {
  try {
    const u = new URL(raw.trim())
    const h = u.hostname.toLowerCase()
    return (
      h === 'localhost' ||
      h.endsWith('.localhost') ||
      h.endsWith('.local') ||
      h === '127.0.0.1' ||
      h === '::1' ||
      h.startsWith('192.168.') ||
      h.startsWith('10.') ||
      /^172\.(1[6-9]|2\d|3[01])\./.test(h)
    )
  } catch {
    return false
  }
}

export function requiresApiKey(config: Pick<Settings, 'provider' | 'url'>): boolean {
  if (config.provider === 'ollama') return false
  if (config.provider === 'custom' && isLocalOrLanUrl(config.url)) return false
  const preset = providerPresets.find((p) => p.id === config.provider)
  return preset ? preset.requiresKey : true
}

export type ApprovalPolicy = 'always' | 'external-only' | 'off'

export interface Settings extends Credentials {
  provider: ProviderId
  model: string
  apiVersion?: string
  timeoutSec?: number
  requireApproval?: boolean
  approvalPolicy?: ApprovalPolicy
  trustedDomains?: string[]
  enableWebSearch?: boolean
  enablePluginSources?: boolean
  pluginSourceFiles?: string[]
  sources: Source[]
}

export interface Resource {
  name: string
  type: string
  url: string
  version: string
  description: string
  reason?: string
  thinking?: string
  size: number
  packageName: string
  filename: string
  source: string
  sourceTier?: 'basic' | 'plugin' | 'web'
  isPage?: boolean
}

interface Local {
  name: string
  version?: string
  packageName?: string
  size?: number
}

export interface Inventory {
  apps: Local[]
  files: Local[]
}

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

const clean = (v: unknown) => (typeof v === 'string' ? v.trim() : '')
const fold = (s: string) => s.normalize('NFKC').toLowerCase().trim()

export function parseIntent(raw: string) {
  const data: unknown = JSON.parse(raw.trim().replace(/^```(?:json)?|```$/gi, ''))
  if (!record(data) || (data.mode !== 'exact' && data.mode !== 'describe') || !Array.isArray(data.terms))
    throw Error('intent')
  const terms = data.terms
    .slice(0, 10)
    .map(clean)
    .filter((s) => s && s.length <= 150 && !/:\/\/|magnet:/i.test(s))
    .map(fold)
  if (!terms.length) throw Error('terms')
  return { exact: data.mode === 'exact', terms }
}

export function validDownload(value: string) {
  if (/[\s\\\p{Cc}]/u.test(value)) return false
  try {
    const url = new URL(value)
    if (/^magnet:\?/i.test(value))
      return url.searchParams
        .getAll('xt')
        .some((xt) => /^urn:(btih:([a-f0-9]{40}|[a-z2-7]{32})|btmh:1220[a-f0-9]{64})$/i.test(xt))
    return /^https?:\/\//i.test(value) && !!url.hostname && !url.username && !url.password
  } catch {
    return false
  }
}

export type TargetOs = 'android' | 'windows' | 'linux' | 'macos' | 'desktop'
export type TargetArch = 'arm64' | 'x86_64' | ''

export interface TargetPlatformInfo {
  os: TargetOs
  arch?: TargetArch
}

export type TargetPlatform = TargetPlatformInfo | 'android' | 'desktop'

export interface SourceAdapter {
  parse(raw: string, source: Source, platform?: TargetPlatform): Resource[]
}

function normalizeTargetPlatform(platform?: TargetPlatform): TargetPlatformInfo | null {
  if (!platform) return null
  if (typeof platform === 'string') return { os: platform, arch: '' }
  return platform
}

function matchesArchFilter(filename: string, arch?: TargetArch): boolean {
  if (!arch) return true
  const lower = filename.toLowerCase()
  const mentionsArm64 = /(?:^|[-_.])(arm64|aarch64)(?:[-_.]|$)/.test(lower)
  const mentionsX64 = /(?:^|[-_.])(x86_64|amd64|x64)(?:[-_.]|$)/.test(lower)
  if (arch === 'x86_64' && mentionsArm64 && !mentionsX64) return false
  if (arch === 'arm64' && mentionsX64 && !mentionsArm64) return false
  return true
}

function isOfficialRayloadSource(url: string): boolean {
  const normalized = url.trim().toLowerCase()
  return (
    normalized === 'shiwushuifeng/rayload' ||
    normalized === 'https://api.github.com/repos/shiwushuifeng/rayload/releases/latest'
  )
}

function parseRows(raw: string, source: Source, platform?: TargetPlatform): Resource[] {
  const document: unknown = JSON.parse(raw)
  const official = isOfficialRayloadSource(source.url)
  const target = normalizeTargetPlatform(platform)
  const rows: unknown =
    record(document) && Array.isArray(document.assets)
      ? document.assets.flatMap((asset: unknown) => {
          if (!record(asset)) return []
          const filename = clean(asset.name)
          const lowerName = filename.toLowerCase()
          const type = filename.split('.').pop()?.toLowerCase() || ''
          if (['sha256', 'sha512', 'sig', 'asc', 'txt'].includes(type)) return []
          if (official && target) {
            if (target.os === 'android' && type !== 'apk') return []
            if (target.os === 'windows') {
              if (!['exe', 'msi', 'zip'].includes(type)) return []
              if (lowerName.includes('linux') || lowerName.includes('android')) return []
              if (!matchesArchFilter(filename, target.arch)) return []
            } else if (target.os === 'linux') {
              if (!['gz', 'xz', 'appimage', 'deb', 'rpm'].includes(type)) return []
              if (lowerName.includes('windows') || lowerName.includes('android')) return []
              if (!matchesArchFilter(filename, target.arch)) return []
            } else if (target.os === 'macos') {
              if (!['dmg', 'zip', 'gz'].includes(type)) return []
              if (lowerName.includes('windows') || lowerName.includes('linux') || lowerName.includes('android')) return []
            } else if (target.os === 'desktop' && type === 'apk') {
              return []
            }
          }
          return [
            {
              name: filename,
              filename,
              type,
              version: document.tag_name,
              size: asset.size,
              description: clean(asset.label) || document.name,
              url: asset.browser_download_url,
              packageName:
                official && type === 'apk' && !/fdroid/i.test(filename) ? 'com.shiwushuifeng.rayload' : '',
            },
          ]
        })
      : document
  if (!Array.isArray(rows)) throw Error('catalog')
  return rows.flatMap((row: unknown) => {
    if (!record(row)) return []
    const name = clean(row.name),
      type = clean(row.type) || 'file',
      url = clean(row.url)
    if (!name || !validDownload(url)) return []
    let filename = clean(row.filename)
    if (!filename && /^http/i.test(url)) {
      try {
        filename = decodeURIComponent(new URL(url).pathname.split('/').pop() || '')
      } catch {
        return []
      }
    }
    return [
      {
        name,
        type,
        url,
        filename,
        description: clean(row.description),
        packageName: clean(row.packageName),
        version: clean(row.version),
        size: typeof row.size === 'number' && row.size > 0 ? row.size : 0,
        source: clean(row.source) || source.name,
        sourceTier: 'basic' as const,
      },
    ]
  })
}

const sharedAdapter: SourceAdapter = { parse: parseRows }

export const adapters: Record<SourceProtocol, SourceAdapter> = {
  json: sharedAdapter,
  'github-release': sharedAdapter,
  'github-search': sharedAdapter,
  mirrorz: sharedAdapter,
  fdroid: sharedAdapter,
}

export function matchLocal(item: Resource, inventory: Inventory) {
  const app = item.packageName
    ? inventory.apps.find((a) => a.packageName === item.packageName)
    : /^(apk|app|software)$/i.test(item.type)
      ? inventory.apps.find((a) => fold(a.name) === fold(item.name))
      : undefined
  return (
    app ??
    inventory.files.find(
      (f) => [item.filename, item.name].some((n) => fold(n) === fold(f.name)) && (!item.size || item.size === f.size),
    )
  )
}

function tierPriority(tier?: Resource['sourceTier']): number {
  if (tier === 'basic' || !tier) return 0
  if (tier === 'plugin') return 1
  return 2
}

export function mergeResults(groups: Resource[][], intent: ReturnType<typeof parseIntent>) {
  const seen = new Set<string>()
  return groups
    .flatMap((group) =>
      group
        .map((item) => {
          const names = [item.name, item.packageName, item.filename].map(fold)
          const text = fold([item.type, item.description, item.source, ...names].join(' '))
          const score = intent.terms.reduce(
            (n, q) =>
              n +
              (names.includes(q)
                ? 100
                : intent.exact
                  ? names.some((s) => s.includes(q))
                    ? 1
                    : 0
                  : text.includes(q)
                    ? 1
                    : 0),
            0,
          )
          return { item, score }
        })
        .filter((r) => r.score),
    )
    .sort((a, b) => tierPriority(a.item.sourceTier) - tierPriority(b.item.sourceTier) || b.score - a.score)
    .filter(({ item }) => {
      const identity = JSON.stringify([fold(item.name), fold(item.type), item.version, item.size])
      if (seen.has(identity) || seen.has(item.url)) return false
      seen.add(identity)
      seen.add(item.url)
      return true
    })
    .map((r) => r.item)
}
