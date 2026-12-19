export interface Credentials {
  url: string
  saved?: boolean
  secret?: string
}
export interface Source extends Credentials {
  id: string
  name: string
  enabled: boolean
  protocol: 'json'
}
export type ProviderId = 'openai' | 'anthropic' | 'azure' | 'alibaba'
export interface ProviderPreset {
  id: ProviderId
  label: string
  url: string
  modelHint: string
}
export const providerPresets: readonly ProviderPreset[] = [
  {
    id: 'anthropic',
    label: 'Anthropic',
    url: 'https://api.anthropic.com/v1',
    modelHint: 'claude-sonnet-4-5',
  },
  {
    id: 'azure',
    label: 'Azure OpenAI',
    url: 'https://your-resource.openai.azure.com/openai/deployments/your-deployment',
    modelHint: 'deployment name',
  },
  {
    id: 'alibaba',
    label: 'Alibaba Cloud (DashScope)',
    url: 'https://dashscope.aliyuncs.com/compatible-mode/v1',
    modelHint: 'qwen-plus',
  },
  { id: 'openai', label: 'OpenAI', url: 'https://api.openai.com/v1', modelHint: 'gpt-4o-mini' },
]
export function normalizeProvider(value: string): ProviderId | null {
  const provider = value === 'claude' ? 'anthropic' : value
  for (const preset of providerPresets) {
    if (preset.id === provider) return preset.id
  }
  return null
}
export interface Settings extends Credentials {
  provider: ProviderId
  model: string
  sources: Source[]
}
export interface Resource {
  name: string
  type: string
  url: string
  version: string
  description: string
  size: number
  packageName: string
  filename: string
  source: string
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
export interface SourceAdapter {
  parse(raw: string, source: Source): Resource[]
}
export const adapters: Record<Source['protocol'], SourceAdapter> = {
  json: {
    parse(raw, source) {
      const document: unknown = JSON.parse(raw)
      // GitHub release metadata is also a JSON catalog. Keep asset URLs verbatim.
      const rows: unknown =
        record(document) && Array.isArray(document.assets)
          ? document.assets.flatMap((asset: unknown) => {
              if (!record(asset)) return []
              const filename = clean(asset.name)
              const type = filename.split('.').pop()?.toLowerCase()
              const official = source.url === 'https://api.github.com/repos/shiwushuifeng/Rayload/releases/latest'
              if (official && type !== 'apk') return []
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
          type = clean(row.type),
          url = clean(row.url)
        if (!name || !type || !validDownload(url)) return []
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
            source: source.name,
          },
        ]
      })
    },
  },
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
export function mergeResults(groups: Resource[][], intent: ReturnType<typeof parseIntent>) {
  const seen = new Set<string>()
  return groups
    .flatMap((group) =>
      group
        .map((item) => {
          const names = [item.name, item.packageName, item.filename].map(fold)
          const text = fold([item.type, item.description, ...names].join(' '))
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
        .filter((r) => r.score)
        .sort((a, b) => b.score - a.score),
    )
    .filter(({ item }) => {
      const identity = JSON.stringify([fold(item.name), fold(item.type), item.version, item.size])
      if (seen.has(identity) || seen.has(item.url)) return false
      seen.add(identity)
      seen.add(item.url)
      return true
    })
    .map((r) => r.item)
}
