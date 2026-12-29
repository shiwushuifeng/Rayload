import { describe, it, expect } from 'vitest'
import {
  parseIntent,
  validDownload,
  adapters,
  mergeResults,
  matchLocal,
  normalizeProvider,
  providerPresets,
  requiresApiKey,
} from '../aiDownloads'

const source = {
  name: 'primary',
  enabled: true,
  id: '1',
  url: 'https://catalog.test/index.json',
  protocol: 'json' as const,
}
const [apk] = adapters.json.parse(
  JSON.stringify([
    {
      name: 'Reader',
      type: 'apk',
      packageName: 'org.reader',
      url: 'https://cdn.test/reader.apk',
      size: 42,
      description: 'Open PDFs',
    },
  ]),
  source,
)

describe('AI download catalog', () => {
  it('offers the expanded provider presets, local Ollama support, and migrates legacy Claude', () => {
    expect(providerPresets.map((preset) => preset.id)).toEqual([
      'openai',
      'anthropic',
      'gemini',
      'deepseek',
      'alibaba',
      'openrouter',
      'siliconflow',
      'azure',
      'ollama',
      'custom',
    ])
    expect(providerPresets.find((p) => p.id === 'deepseek')?.url).toBe('https://api.deepseek.com/v1')
    expect(providerPresets.find((p) => p.id === 'ollama')?.requiresKey).toBe(false)
    expect(requiresApiKey({ provider: 'ollama', url: 'http://127.0.0.1:11434/v1' })).toBe(false)
    expect(requiresApiKey({ provider: 'custom', url: 'http://192.168.1.10:11434/v1' })).toBe(false)
    expect(requiresApiKey({ provider: 'deepseek', url: 'https://api.deepseek.com/v1' })).toBe(true)
    expect(normalizeProvider('claude')).toBe('anthropic')
    expect(normalizeProvider('anthropic')).toBe('anthropic')
    expect(normalizeProvider('deepseek')).toBe('deepseek')
    expect(normalizeProvider('missing')).toBeNull()
  })

  it('accepts only structured terms and ignores suggested links', () => {
    expect(parseIntent('{"mode":"exact","terms":[" Reader "],"url":"https://model.test"}')).toEqual({
      exact: true,
      terms: ['reader'],
    })
    expect(() => parseIntent('{"mode":"describe","terms":["https://model.test"]}')).toThrow()
    expect(() => parseIntent('{"mode":"other","terms":["x"]}')).toThrow()
  })

  it('ranks within each source, keeps first mirror, and enforces strict exact matching', () => {
    const mirror = { ...apk, url: 'https://mirror.test/a.apk', source: 'secondary' }
    expect(mergeResults([[apk], [mirror]], { exact: false, terms: ['pdf'] })).toEqual([apk])
    expect(mergeResults([[apk]], { exact: true, terms: ['pdf'] })).toEqual([])
  })

  it('maps installed versions by package and files by name and size', () => {
    const app = { name: 'Reader Pro', packageName: 'org.reader', version: '2' }
    expect(matchLocal(apk, { apps: [app], files: [] })).toEqual(app)
    expect(matchLocal(apk, { apps: [], files: [{ name: 'reader.apk', size: 41 }] })).toBeUndefined()
    expect(matchLocal(apk, { apps: [], files: [{ name: 'reader.apk', size: 42 }] })).toBeDefined()
  })

  it('rejects unsafe or malformed downloads', () => {
    for (const url of [
      'javascript:alert(1)',
      'file:///data',
      'https://user:pass@test/',
      'magnet:?xt=x',
      'https://cdn.test/a\nhttps://cdn.test/b',
    ])
      expect(validDownload(url)).toBe(false)
    expect(validDownload('magnet:?xt=urn:btih:' + 'a'.repeat(40))).toBe(true)
    expect(validDownload('http://test/a.torrent')).toBe(true)
  })

  it('filters official Rayload release assets by OS and architecture', () => {
    const officialSource = {
      id: 'official',
      name: 'Rayload · GitHub',
      enabled: true,
      protocol: 'github-release' as const,
      url: 'shiwushuifeng/Rayload',
    }
    const releaseJson = JSON.stringify({
      tag_name: 'v1.0.6-beta.1',
      assets: [
        { name: 'Rayload-1.0.6-beta.1-android-arm64-v8a.apk', browser_download_url: 'https://cdn.test/app.apk' },
        { name: 'Rayload-1.0.6-beta.1-windows-x86_64-setup.exe', browser_download_url: 'https://cdn.test/win-x64.exe' },
        { name: 'Rayload-1.0.6-beta.1-windows-arm64-portable.zip', browser_download_url: 'https://cdn.test/win-arm64.zip' },
        { name: 'rayload-cli-v1.0.6-beta.1-linux-x86_64.tar.gz', browser_download_url: 'https://cdn.test/cli-linux.tar.gz' },
      ],
    })

    expect(
      adapters['github-release'].parse(releaseJson, officialSource, { os: 'android', arch: 'arm64' }).map((i) => i.filename),
    ).toEqual(['Rayload-1.0.6-beta.1-android-arm64-v8a.apk'])

    expect(
      adapters['github-release'].parse(releaseJson, officialSource, { os: 'windows', arch: 'x86_64' }).map((i) => i.filename),
    ).toEqual(['Rayload-1.0.6-beta.1-windows-x86_64-setup.exe'])

    expect(
      adapters['github-release'].parse(releaseJson, officialSource, { os: 'windows', arch: 'arm64' }).map((i) => i.filename),
    ).toEqual(['Rayload-1.0.6-beta.1-windows-arm64-portable.zip'])

    expect(
      adapters['github-release'].parse(releaseJson, officialSource, { os: 'linux', arch: 'x86_64' }).map((i) => i.filename),
    ).toEqual(['rayload-cli-v1.0.6-beta.1-linux-x86_64.tar.gz'])
  })
})

it('uses release asset URLs and keeps distinct builds', () => {
  const assets = ['arm64', 'x86_64'].map((abi) => ({
    name: 'Rayload-' + abi + '.apk',
    browser_download_url: 'https://cdn.test/' + abi + '.apk',
  }))
  const rows = adapters.json.parse(JSON.stringify({ tag_name: 'v1', assets }), source)
  expect(mergeResults([rows], { exact: true, terms: ['rayload'] }).map((item) => item.url)).toEqual(
    assets.map((asset) => asset.browser_download_url),
  )
})
