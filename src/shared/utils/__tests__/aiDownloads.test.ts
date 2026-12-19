import { describe, it, expect } from 'vitest'
import {
  parseIntent,
  validDownload,
  adapters,
  mergeResults,
  matchLocal,
  normalizeProvider,
  providerPresets,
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
  it('offers the common A providers and migrates the legacy Claude option', () => {
    expect(providerPresets.map((preset) => preset.id)).toEqual(['anthropic', 'azure', 'alibaba', 'openai'])
    expect(providerPresets.map((preset) => preset.url)).toEqual([
      'https://api.anthropic.com/v1',
      'https://your-resource.openai.azure.com/openai/deployments/your-deployment',
      'https://dashscope.aliyuncs.com/compatible-mode/v1',
      'https://api.openai.com/v1',
    ])
    expect(normalizeProvider('claude')).toBe('anthropic')
    expect(normalizeProvider('anthropic')).toBe('anthropic')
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
  it('ranks within each source and keeps the first mirror', () => {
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
