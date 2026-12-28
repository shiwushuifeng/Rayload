/**
 * @fileoverview Strict, injection-safe custom theme pack schema (`rayload-theme-v1`)
 * and design-system shape/surface token resolvers.
 *
 * Security: Theme packs contain ONLY allow-listed structured values (validated hex
 * seed color, enum variants, short plain-text metadata). Arbitrary CSS strings are
 * never accepted or interpolated into stylesheets.
 */
import { normalizeCustomColorScheme } from '@shared/utils/colorSchemeConfig'

export const THEME_PACK_SCHEMA = 'rayload-theme-v1' as const
export const MAX_THEME_PACK_BYTES = 16 * 1024
export const MAX_SAVED_CUSTOM_THEMES = 24

export type ThemePaletteVariant = 'tonal' | 'content'
export type ThemeSurfaceStyle = 'standard' | 'high-contrast' | 'amoled'
export type ThemeRadiusScale = 'compact' | 'default' | 'rounded'
export type ThemeAppearancePreference = 'auto' | 'light' | 'dark'

export const THEME_PALETTE_VARIANTS: readonly ThemePaletteVariant[] = ['tonal', 'content']
export const THEME_SURFACE_STYLES: readonly ThemeSurfaceStyle[] = ['standard', 'high-contrast', 'amoled']
export const THEME_RADIUS_SCALES: readonly ThemeRadiusScale[] = ['compact', 'default', 'rounded']
export const THEME_APPEARANCE_PREFERENCES: readonly ThemeAppearancePreference[] = ['auto', 'light', 'dark']

export interface SavedCustomTheme {
  id: string
  name: string
  author?: string
  seed: string
  variant: ThemePaletteVariant
  surfaceStyle: ThemeSurfaceStyle
  radiusScale: ThemeRadiusScale
  appearance?: ThemeAppearancePreference
}

export interface ThemePack extends SavedCustomTheme {
  schema: typeof THEME_PACK_SCHEMA
}

export interface RadiusTokenSet {
  xs: string
  sm: string
  md: string
  lg: string
  xl: string
  '2xl': string
  naiveBase: string
}

const STRICT_HEX_RE = /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/
const SAFE_ID_RE = /^[a-z0-9_-]{1,48}$/
const CONTROL_CHARS_RE = /[\u0000-\u001F\u007F]/g

const RADIUS_PRESETS: Record<ThemeRadiusScale, RadiusTokenSet> = {
  compact: {
    xs: '2px',
    sm: '4px',
    md: '6px',
    lg: '8px',
    xl: '12px',
    '2xl': '16px',
    naiveBase: '4px',
  },
  default: {
    xs: '4px',
    sm: '6px',
    md: '8px',
    lg: '12px',
    xl: '16px',
    '2xl': '20px',
    naiveBase: '6px',
  },
  rounded: {
    xs: '6px',
    sm: '8px',
    md: '12px',
    lg: '16px',
    xl: '20px',
    '2xl': '24px',
    naiveBase: '10px',
  },
}

export function resolveRadiusTokens(scale: ThemeRadiusScale | undefined): RadiusTokenSet {
  if (scale && scale in RADIUS_PRESETS) {
    return RADIUS_PRESETS[scale]
  }
  return RADIUS_PRESETS.default
}

export function sanitizeThemeText(raw: unknown, maxLen: number): string {
  if (typeof raw !== 'string') return ''
  return raw.replace(CONTROL_CHARS_RE, '').trim().slice(0, maxLen)
}

export function slugifyThemeId(raw: string): string {
  const cleaned = raw
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 40)
  return cleaned || `theme-${Date.now().toString(36)}`
}

export function isThemePaletteVariant(value: unknown): value is ThemePaletteVariant {
  return typeof value === 'string' && (THEME_PALETTE_VARIANTS as readonly string[]).includes(value)
}

export function isThemeSurfaceStyle(value: unknown): value is ThemeSurfaceStyle {
  return typeof value === 'string' && (THEME_SURFACE_STYLES as readonly string[]).includes(value)
}

export function isThemeRadiusScale(value: unknown): value is ThemeRadiusScale {
  return typeof value === 'string' && (THEME_RADIUS_SCALES as readonly string[]).includes(value)
}

export function isThemeAppearancePreference(value: unknown): value is ThemeAppearancePreference {
  return typeof value === 'string' && (THEME_APPEARANCE_PREFERENCES as readonly string[]).includes(value)
}

/**
 * Strictly validates an untrusted JSON object as a `rayload-theme-v1` theme pack.
 * Throws an Error with a clear reason if any field is invalid.
 */
export function validateThemePack(raw: unknown): ThemePack {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    throw new Error('Theme pack must be a JSON object')
  }
  const obj = raw as Record<string, unknown>

  if (obj.schema !== THEME_PACK_SCHEMA) {
    throw new Error(`Unsupported theme schema (expected "${THEME_PACK_SCHEMA}")`)
  }

  const name = sanitizeThemeText(obj.name, 40)
  if (!name) {
    throw new Error('Theme name is required')
  }

  if (typeof obj.seed !== 'string' || !STRICT_HEX_RE.test(obj.seed.trim())) {
    throw new Error('Theme seed must be a valid #RGB or #RRGGBB hex color')
  }
  const seed = normalizeCustomColorScheme(obj.seed)

  const variant: ThemePaletteVariant =
    obj.variant === undefined
      ? 'tonal'
      : isThemePaletteVariant(obj.variant)
        ? obj.variant
        : (() => {
            throw new Error('Invalid theme variant (expected "tonal" or "content")')
          })()

  const surfaceStyle: ThemeSurfaceStyle =
    obj.surfaceStyle === undefined
      ? 'standard'
      : isThemeSurfaceStyle(obj.surfaceStyle)
        ? obj.surfaceStyle
        : (() => {
            throw new Error('Invalid surfaceStyle (expected "standard", "high-contrast", or "amoled")')
          })()

  const radiusScale: ThemeRadiusScale =
    obj.radiusScale === undefined
      ? 'default'
      : isThemeRadiusScale(obj.radiusScale)
        ? obj.radiusScale
        : (() => {
            throw new Error('Invalid radiusScale (expected "compact", "default", or "rounded")')
          })()

  let appearance: ThemeAppearancePreference | undefined
  if (obj.appearance !== undefined && obj.appearance !== null && obj.appearance !== '') {
    if (!isThemeAppearancePreference(obj.appearance)) {
      throw new Error('Invalid appearance (expected "auto", "light", or "dark")')
    }
    appearance = obj.appearance
  }

  const rawId = typeof obj.id === 'string' ? obj.id.trim().toLowerCase() : ''
  const id = SAFE_ID_RE.test(rawId) ? rawId : slugifyThemeId(name)
  const author = sanitizeThemeText(obj.author, 40) || undefined

  return {
    schema: THEME_PACK_SCHEMA,
    id,
    name,
    ...(author ? { author } : {}),
    seed,
    variant,
    surfaceStyle,
    radiusScale,
    ...(appearance ? { appearance } : {}),
  }
}

export function serializeThemePack(theme: SavedCustomTheme): string {
  const pack: ThemePack = validateThemePack({
    ...theme,
    schema: THEME_PACK_SCHEMA,
  })
  return `${JSON.stringify(pack, null, 2)}\n`
}

export function parseThemePackJson(text: string): ThemePack {
  if (typeof text !== 'string' || text.trim().length === 0) {
    throw new Error('Theme JSON is empty')
  }
  if (text.length > MAX_THEME_PACK_BYTES) {
    throw new Error('Theme JSON exceeds 16 KB limit')
  }
  let parsed: unknown
  try {
    parsed = JSON.parse(text)
  } catch {
    throw new Error('Invalid JSON syntax')
  }
  return validateThemePack(parsed)
}

/** Hydrates and sanitizes persisted custom themes from config.json. */
export function sanitizeSavedCustomThemes(raw: unknown): SavedCustomTheme[] {
  if (!Array.isArray(raw)) return []
  const seen = new Set<string>()
  const result: SavedCustomTheme[] = []
  for (const item of raw) {
    if (result.length >= MAX_SAVED_CUSTOM_THEMES) break
    try {
      const validated = validateThemePack({ ...(item as Record<string, unknown>), schema: THEME_PACK_SCHEMA })
      if (seen.has(validated.id)) continue
      seen.add(validated.id)
      const { schema: _schema, ...saved } = validated
      void _schema
      result.push(saved)
    } catch {
      // Drop corrupted entries silently during hydration.
    }
  }
  return result
}
