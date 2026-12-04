<script setup lang="ts">
/** @fileoverview Naive UI theme, locale, message and dialog providers shared by every window. */
import { computed, nextTick, provide, watch, watchEffect } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  NConfigProvider,
  NMessageProvider,
  NDialogProvider,
  darkTheme,
  type NLocale,
  type NDateLocale,
  zhCN,
  zhTW,
  jaJP,
  koKR,
  ruRU,
  frFR,
  deDE,
  esAR,
  ptBR,
  itIT,
  trTR,
  idID,
  viVN,
  plPL,
  thTH,
  arDZ,
  ukUA,
  nlNL,
  nbNO,
  dateZhCN,
  dateZhTW,
  dateJaJP,
  dateKoKR,
  dateRuRU,
  dateFrFR,
  dateDeDE,
  dateEsAR,
  datePtBR,
  dateItIT,
  dateTrTR,
  dateIdID,
  dateViVN,
  datePlPL,
  dateThTH,
  dateArDZ,
  dateUkUA,
  dateNlNL,
  dateNbNO,
} from 'naive-ui'
import { useTheme } from './composables/useTheme'
import { useReducedMotionClass } from './composables/useReducedMotion'
import { useInterfaceScale } from './composables/useInterfaceScale'
import { useMaterialRipple } from './composables/useMaterialRipple'
import { usePreferenceStore } from './stores/preference'
import { setIecSizeUnits } from '@shared/utils/format'
import { isSupportedLocale, type SupportedLocale } from '@shared/localeCatalog'

import { APP_COLOR_TOKENS_KEY, useColorScheme } from './composables/useColorScheme'
import { syncAndroidFloatOrbPalette, syncAndroidFloatOrbTheme } from './composables/useAndroidNative'

const { locale: currentLocale } = useI18n()
const { isDark } = useTheme()
const { colorTokens, themeOverrides } = useColorScheme()
provide(APP_COLOR_TOKENS_KEY, colorTokens)

const OVERLAY_PALETTE_VARS: readonly [string, string][] = [
  ['surface', '--m3-surface'],
  ['surfaceContainerLowest', '--m3-surface-container-lowest'],
  ['surfaceContainerLow', '--m3-surface-container-low'],
  ['surfaceContainer', '--m3-surface-container'],
  ['surfaceContainerHigh', '--m3-surface-container-high'],
  ['surfaceContainerHighest', '--m3-surface-container-highest'],
  ['onSurface', '--m3-on-surface'],
  ['onSurfaceVariant', '--m3-on-surface-variant'],
  ['outline', '--m3-outline'],
  ['outlineVariant', '--m3-outline-variant'],
  ['primary', '--m3-primary'],
  ['onPrimary', '--m3-on-primary'],
  ['tertiary', '--m3-tertiary'],
  ['error', '--m3-error'],
  ['statusSuccess', '--m3-status-success'],
  ['statusWaiting', '--m3-status-waiting'],
]

function pushOverlayTheme(primaryColor: string): void {
  if (primaryColor) syncAndroidFloatOrbTheme(primaryColor)
  if (typeof document === 'undefined' || typeof getComputedStyle === 'undefined') return
  const styles = getComputedStyle(document.documentElement)
  const palette: Record<string, string> = {}
  for (const [key, cssVar] of OVERLAY_PALETTE_VARS) {
    const value = styles.getPropertyValue(cssVar).trim()
    if (value) palette[key] = value
  }
  if (Object.keys(palette).length > 0) {
    syncAndroidFloatOrbPalette(palette)
  }
}

watch(
  [() => colorTokens.value.primary.color, isDark],
  ([color]) => {
    void nextTick(() => {
      if (typeof requestAnimationFrame === 'function') {
        requestAnimationFrame(() => pushOverlayTheme(color))
      } else {
        pushOverlayTheme(color)
      }
    })
  },
  { immediate: true },
)
useReducedMotionClass()
useInterfaceScale()
useMaterialRipple()
const preferenceStore = usePreferenceStore()
watchEffect(() => setIecSizeUnits(preferenceStore.config.iecSizeUnits))

const theme = computed(() => (isDark.value ? darkTheme : null))

const naiveLocaleMap: Partial<Record<SupportedLocale, NLocale>> = {
  'zh-CN': zhCN,
  'zh-TW': zhTW,
  ja: jaJP,
  ko: koKR,
  ru: ruRU,
  fr: frFR,
  de: deDE,
  es: esAR,
  'pt-BR': ptBR,
  it: itIT,
  tr: trTR,
  id: idID,
  vi: viVN,
  pl: plPL,
  th: thTH,
  ar: arDZ,
  uk: ukUA,
  nl: nlNL,
  nb: nbNO,
}
const naiveDateLocaleMap: Partial<Record<SupportedLocale, NDateLocale>> = {
  'zh-CN': dateZhCN,
  'zh-TW': dateZhTW,
  ja: dateJaJP,
  ko: dateKoKR,
  ru: dateRuRU,
  fr: dateFrFR,
  de: dateDeDE,
  es: dateEsAR,
  'pt-BR': datePtBR,
  it: dateItIT,
  tr: dateTrTR,
  id: dateIdID,
  vi: dateViVN,
  pl: datePlPL,
  th: dateThTH,
  ar: dateArDZ,
  uk: dateUkUA,
  nl: dateNlNL,
  nb: dateNbNO,
}

const naiveLocale = computed(() =>
  isSupportedLocale(currentLocale.value) ? naiveLocaleMap[currentLocale.value] || null : null,
)
const naiveDateLocale = computed(() =>
  isSupportedLocale(currentLocale.value) ? naiveDateLocaleMap[currentLocale.value] || null : null,
)
</script>

<template>
  <NConfigProvider
    :theme="theme"
    :theme-overrides="themeOverrides"
    :locale="naiveLocale"
    :date-locale="naiveDateLocale"
  >
    <NMessageProvider>
      <NDialogProvider>
        <slot />
      </NDialogProvider>
    </NMessageProvider>
  </NConfigProvider>
</template>
