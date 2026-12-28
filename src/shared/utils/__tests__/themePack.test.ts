import { describe, expect, it } from 'vitest'
import {
  THEME_PACK_SCHEMA,
  parseThemePackJson,
  resolveRadiusTokens,
  sanitizeSavedCustomThemes,
  serializeThemePack,
  validateThemePack,
} from '../themePack'
import { hydrateAppConfig } from '../configHydration'
import { buildAppColorTokens, buildColorSchemeTheme, resolveColorScheme } from '../colorScheme'

describe('themePack', () => {
  it('validates, serializes, and parses a rayload-theme-v1 pack', () => {
    const json = serializeThemePack({
      id: 'midnight-gold',
      name: 'Midnight Gold',
      author: 'Rayload',
      seed: '#f59e0b',
      variant: 'content',
      surfaceStyle: 'amoled',
      radiusScale: 'rounded',
      appearance: 'dark',
    })
    const parsed = parseThemePackJson(json)
    expect(parsed).toEqual({
      schema: THEME_PACK_SCHEMA,
      id: 'midnight-gold',
      name: 'Midnight Gold',
      author: 'Rayload',
      seed: '#F59E0B',
      variant: 'content',
      surfaceStyle: 'amoled',
      radiusScale: 'rounded',
      appearance: 'dark',
    })
  })

  it('rejects CSS injection, invalid hex colors, unknown schemas, and oversized payloads', () => {
    expect(() =>
      validateThemePack({
        schema: 'unknown-v0',
        name: 'Bad',
        seed: '#123456',
      }),
    ).toThrow(/schema/i)

    expect(() =>
      validateThemePack({
        schema: THEME_PACK_SCHEMA,
        name: 'CSS Injection',
        seed: '#123456; background: url(javascript:alert(1))',
      }),
    ).toThrow(/hex/i)

    expect(() =>
      validateThemePack({
        schema: THEME_PACK_SCHEMA,
        name: 'Bad surface',
        seed: '#2563EB',
        surfaceStyle: 'expression(alert(1))',
      }),
    ).toThrow(/surfaceStyle/i)

    expect(() => parseThemePackJson('x'.repeat(20_000))).toThrow(/16 KB/i)
  })

  it('drops invalid entries when hydrating saved custom themes', () => {
    const hydrated = sanitizeSavedCustomThemes([
      {
        id: 'ok-1',
        name: 'Ocean',
        seed: '#0ea5e9',
        variant: 'tonal',
        surfaceStyle: 'standard',
        radiusScale: 'default',
      },
      { id: 'bad', name: 'Broken', seed: 'not-a-hex' },
    ])
    expect(hydrated).toHaveLength(1)
    expect(hydrated[0].seed).toBe('#0EA5E9')
  })

  it('resolves safe radius presets', () => {
    expect(resolveRadiusTokens('compact').lg).toBe('8px')
    expect(resolveRadiusTokens('default').lg).toBe('12px')
    expect(resolveRadiusTokens('rounded').lg).toBe('16px')
  })

  it('hydrates taskActionBarMode with fit default and repairs unknown values', () => {
    const def = hydrateAppConfig({})
    expect(def.config.taskActionBarMode).toBe('fit')

    const valid = hydrateAppConfig({ taskActionBarMode: 'compact' })
    expect(valid.config.taskActionBarMode).toBe('compact')

    const repaired = hydrateAppConfig({ taskActionBarMode: 'invalid' as never })
    expect(repaired.config.taskActionBarMode).toBe('fit')
    expect(repaired.repairs).toContain('taskActionBarMode')
  })

  it('preserves a muted seed in the content palette while the source palette boosts chroma', () => {
    const base = { ...resolveColorScheme('rayburst', undefined), seed: '#808080' }
    const tonalTokens = buildAppColorTokens(buildColorSchemeTheme({ ...base, variant: 'source' }), false, 'standard')
    const contentTokens = buildAppColorTokens(buildColorSchemeTheme({ ...base, variant: 'content' }), false, 'standard')
    expect(tonalTokens.primary.color).not.toBe(contentTokens.primary.color)
  })

  it('uses black surfaces in AMOLED dark mode', () => {
    const base = resolveColorScheme('rayburst', undefined)
    const amoledDark = buildAppColorTokens(buildColorSchemeTheme({ ...base, variant: 'source' }), true, 'amoled')
    expect(amoledDark.surface).toBe('#000000')
  })
})
