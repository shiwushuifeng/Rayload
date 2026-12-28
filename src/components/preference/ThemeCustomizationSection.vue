<script setup lang="ts">
/** @fileoverview Theme customization controls, saved custom presets, and JSON import/export (`rayload-theme-v1`). */
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  NAlert,
  NButton,
  NCard,
  NFormItem,
  NIcon,
  NInput,
  NModal,
  NRadioButton,
  NRadioGroup,
  NSpace,
  NTag,
  NText,
} from 'naive-ui'
import {
  ColorPaletteOutline,
  CopyOutline,
  DownloadOutline,
  PushOutline,
  SaveOutline,
  TrashOutline,
} from '@vicons/ionicons5'
import { invoke } from '@tauri-apps/api/core'
import { appCacheDir, join } from '@tauri-apps/api/path'
import { save as saveDialog } from '@tauri-apps/plugin-dialog'
import { usePreferenceStore } from '@/stores/preference'
import { useAppMessage } from '@/composables/useAppMessage'
import { getRayloadNativeBridge, shareAndroidFile } from '@/composables/useAndroidNative'
import { resolveUserVisibleDownloadDir } from '@shared/utils/userVisibleDirectory'
import { CUSTOM_COLOR_SCHEME_ID, COLOR_SCHEMES } from '@shared/constants'
import { normalizeCustomColorScheme } from '@shared/utils/colorSchemeConfig'
import { writeAppClipboardText } from '@shared/utils'
import { getErrorMessage } from '@shared/utils/errorMessage'
import {
  MAX_SAVED_CUSTOM_THEMES,
  parseThemePackJson,
  resolveRadiusTokens,
  serializeThemePack,
  slugifyThemeId,
  type SavedCustomTheme,
  type ThemePaletteVariant,
  type ThemeRadiusScale,
  type ThemeSurfaceStyle,
  type ThemePack,
} from '@shared/utils/themePack'
import { buildAppColorTokens, buildColorSchemeTheme } from '@shared/utils/colorScheme'

const { t } = useI18n()
const preferenceStore = usePreferenceStore()
const message = useAppMessage()

const currentSeed = computed(() => {
  if (preferenceStore.config.colorScheme === CUSTOM_COLOR_SCHEME_ID) {
    return normalizeCustomColorScheme(preferenceStore.config.customColorScheme)
  }
  const preset = COLOR_SCHEMES.find((s) => s.id === preferenceStore.config.colorScheme)
  return preset ? preset.seed : normalizeCustomColorScheme(preferenceStore.config.customColorScheme)
})

const themeVariant = computed<ThemePaletteVariant>(() => preferenceStore.config.themeVariant ?? 'tonal')
const surfaceStyle = computed<ThemeSurfaceStyle>(() => preferenceStore.config.themeSurfaceStyle ?? 'standard')
const radiusScale = computed<ThemeRadiusScale>(() => preferenceStore.config.themeRadiusScale ?? 'default')
const savedThemes = computed<SavedCustomTheme[]>(() => preferenceStore.config.savedCustomThemes ?? [])

const previewTheme = computed(() =>
  buildColorSchemeTheme({
    id: CUSTOM_COLOR_SCHEME_ID,
    labelKey: 'preferences.color-scheme-custom',
    seed: currentSeed.value,
    variant: themeVariant.value === 'content' ? 'content' : 'source',
  }),
)
const previewRadius = computed(() => resolveRadiusTokens(radiusScale.value))
const previewModes = computed(() => [
  {
    key: 'light',
    label: t('preferences.theme-light'),
    tokens: buildAppColorTokens(previewTheme.value, false, surfaceStyle.value),
  },
  {
    key: 'dark',
    label: t('preferences.theme-dark'),
    tokens: buildAppColorTokens(previewTheme.value, true, surfaceStyle.value),
  },
])

const showSaveModal = ref(false)
const draftPresetName = ref('')
const draftPresetAuthor = ref('')

const showImportModal = ref(false)
const importText = ref('')
const importError = ref('')
const importPreview = ref<ThemePack | null>(null)
const fileInputRef = ref<HTMLInputElement | null>(null)

function updateThemeVariant(value: string): void {
  const next: ThemePaletteVariant = value === 'content' ? 'content' : 'tonal'
  void preferenceStore.updateAndSave({ themeVariant: next })
}

function updateSurfaceStyle(value: string): void {
  const next: ThemeSurfaceStyle =
    value === 'high-contrast' ? 'high-contrast' : value === 'amoled' ? 'amoled' : 'standard'
  void preferenceStore.updateAndSave({ themeSurfaceStyle: next })
}

function updateRadiusScale(value: string): void {
  const next: ThemeRadiusScale = value === 'compact' ? 'compact' : value === 'rounded' ? 'rounded' : 'default'
  void preferenceStore.updateAndSave({ themeRadiusScale: next })
}

function buildCurrentPack(name = 'Rayload Custom Theme', author?: string): SavedCustomTheme {
  return {
    id: slugifyThemeId(name),
    name,
    ...(author?.trim() ? { author: author.trim() } : {}),
    seed: currentSeed.value,
    variant: themeVariant.value,
    surfaceStyle: surfaceStyle.value,
    radiusScale: radiusScale.value,
    appearance:
      preferenceStore.config.theme === 'light' || preferenceStore.config.theme === 'dark'
        ? preferenceStore.config.theme
        : 'auto',
  }
}

function openSavePresetModal(): void {
  draftPresetName.value = ''
  draftPresetAuthor.value = ''
  showSaveModal.value = true
}

async function handleSavePreset(): Promise<void> {
  const name = draftPresetName.value.trim()
  if (!name) {
    message.warning(t('themeCustom.name-required'))
    return
  }
  const pack = buildCurrentPack(name, draftPresetAuthor.value)
  const existing = savedThemes.value.filter((item) => item.id !== pack.id)
  if (existing.length >= MAX_SAVED_CUSTOM_THEMES) {
    message.warning(t('themeCustom.limit-reached', { max: MAX_SAVED_CUSTOM_THEMES }))
    return
  }
  await preferenceStore.updateAndSave({ savedCustomThemes: [...existing, pack] })
  showSaveModal.value = false
  message.success(t('themeCustom.preset-saved', { name: pack.name }))
}

async function applyCustomTheme(theme: SavedCustomTheme): Promise<void> {
  await preferenceStore.updateAndSave({
    colorScheme: CUSTOM_COLOR_SCHEME_ID,
    customColorScheme: normalizeCustomColorScheme(theme.seed),
    themeVariant: theme.variant,
    themeSurfaceStyle: theme.surfaceStyle,
    themeRadiusScale: theme.radiusScale,
    ...(theme.appearance ? { theme: theme.appearance } : {}),
  })
  message.success(t('themeCustom.preset-applied', { name: theme.name }))
}

async function deleteCustomTheme(id: string): Promise<void> {
  const next = savedThemes.value.filter((item) => item.id !== id)
  await preferenceStore.updateAndSave({ savedCustomThemes: next })
  message.success(t('themeCustom.preset-deleted'))
}

async function handleCopyThemeJson(): Promise<void> {
  try {
    const json = serializeThemePack(buildCurrentPack('Rayload Theme'))
    await writeAppClipboardText(json)
    message.success(t('themeCustom.copied-json'))
  } catch (err) {
    message.error(getErrorMessage(err))
  }
}

async function handleDownloadThemeJson(): Promise<void> {
  try {
    const pack = buildCurrentPack('Rayload Theme')
    const json = serializeThemePack(pack)
    const filename = `${pack.id}.rayload-theme.json`

    const bridge = getRayloadNativeBridge()
    if (bridge) {
      const savePath = await join(await appCacheDir(), filename)
      const exportedPath = await invoke<string>('export_theme_pack', { savePath, content: json })
      if (!shareAndroidFile(exportedPath)) {
        throw new Error('Android share sheet unavailable')
      }
      message.success(t('themeCustom.exported-file'))
      return
    }

    if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
      const resolvedDir = await resolveUserVisibleDownloadDir({ configuredDir: preferenceStore.config.dir })
      const savePath = await saveDialog({
        title: t('themeCustom.export-file'),
        defaultPath: await join(resolvedDir.path, filename),
        filters: [{ name: 'JSON', extensions: ['json'] }],
      })
      if (!savePath) return
      await invoke<string>('export_theme_pack', { savePath, content: json })
      message.success(t('themeCustom.exported-file'))
      return
    }

    const blob = new Blob([json], { type: 'application/json;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const anchor = document.createElement('a')
    anchor.href = url
    anchor.download = filename
    document.body.appendChild(anchor)
    anchor.click()
    document.body.removeChild(anchor)
    URL.revokeObjectURL(url)
    message.success(t('themeCustom.exported-file'))
  } catch (err) {
    message.error(getErrorMessage(err))
  }
}

function openImportModal(): void {
  importText.value = ''
  importError.value = ''
  importPreview.value = null
  showImportModal.value = true
}

function validateImportDraft(raw: string): void {
  importText.value = raw
  importError.value = ''
  importPreview.value = null
  if (!raw.trim()) return
  try {
    importPreview.value = parseThemePackJson(raw)
  } catch (err) {
    importError.value = getErrorMessage(err)
  }
}

function triggerFileImport(): void {
  fileInputRef.value?.click()
}

function handleFileChange(event: Event): void {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  const reader = new FileReader()
  reader.onload = () => {
    validateImportDraft(String(reader.result ?? ''))
  }
  reader.onerror = () => {
    importError.value = t('themeCustom.file-read-failed')
  }
  reader.readAsText(file)
}

async function confirmImportTheme(): Promise<void> {
  if (!importPreview.value) return
  const { schema: _schema, ...saved } = importPreview.value
  void _schema
  const existing = savedThemes.value.filter((item) => item.id !== saved.id)
  const nextSaved = existing.length < MAX_SAVED_CUSTOM_THEMES ? [...existing, saved] : [...existing.slice(1), saved]
  await preferenceStore.updateAndSave({
    savedCustomThemes: nextSaved,
    colorScheme: CUSTOM_COLOR_SCHEME_ID,
    customColorScheme: saved.seed,
    themeVariant: saved.variant,
    themeSurfaceStyle: saved.surfaceStyle,
    themeRadiusScale: saved.radiusScale,
    ...(saved.appearance ? { theme: saved.appearance } : {}),
  })
  showImportModal.value = false
  message.success(t('themeCustom.imported-success', { name: saved.name }))
}
</script>

<template>
  <NFormItem :label="t('themeCustom.palette-style')">
    <NRadioGroup :value="themeVariant" size="small" class="theme-radio-group" @update:value="updateThemeVariant">
      <NRadioButton value="tonal">{{ t('themeCustom.variant-tonal') }}</NRadioButton>
      <NRadioButton value="content">{{ t('themeCustom.variant-content') }}</NRadioButton>
    </NRadioGroup>
  </NFormItem>

  <NFormItem :label="t('themeCustom.surface-style')">
    <NRadioGroup :value="surfaceStyle" size="small" class="theme-radio-group" @update:value="updateSurfaceStyle">
      <NRadioButton value="standard">{{ t('themeCustom.surface-standard') }}</NRadioButton>
      <NRadioButton value="high-contrast">{{ t('themeCustom.surface-high-contrast') }}</NRadioButton>
      <NRadioButton value="amoled">{{ t('themeCustom.surface-amoled') }}</NRadioButton>
    </NRadioGroup>
  </NFormItem>

  <NFormItem :label="t('themeCustom.radius-scale')">
    <NRadioGroup :value="radiusScale" size="small" class="theme-radio-group" @update:value="updateRadiusScale">
      <NRadioButton value="compact">{{ t('themeCustom.radius-compact') }}</NRadioButton>
      <NRadioButton value="default">{{ t('themeCustom.radius-default') }}</NRadioButton>
      <NRadioButton value="rounded">{{ t('themeCustom.radius-rounded') }}</NRadioButton>
    </NRadioGroup>
  </NFormItem>

  <NFormItem :label="t('themeCustom.live-preview')">
    <div class="theme-preview-grid">
      <div
        v-for="mode in previewModes"
        :key="mode.key"
        class="theme-preview-card"
        :style="{
          background: mode.tokens.surface,
          color: mode.tokens.onSurface,
          borderColor: mode.tokens.outlineVariant,
          borderRadius: previewRadius.lg,
        }"
      >
        <div class="theme-preview-head">
          <span class="theme-preview-mode">{{ mode.label }}</span>
          <span
            class="theme-preview-pill"
            :style="{
              background: mode.tokens.primary.color,
              color: mode.tokens.primary.onColor,
              borderRadius: previewRadius.sm,
            }"
          >
            {{ currentSeed }}
          </span>
        </div>
        <div
          class="theme-preview-surface"
          :style="{
            background: mode.tokens.surfaceContainer,
            borderColor: mode.tokens.outlineVariant,
            borderRadius: previewRadius.md,
          }"
        >
          <span class="theme-preview-bar" :style="{ background: mode.tokens.primary.color }" />
          <span
            class="theme-preview-chip"
            :style="{
              background: mode.tokens.primary.container,
              color: mode.tokens.primary.onContainer,
              borderRadius: previewRadius.xs,
            }"
          >
            M3
          </span>
        </div>
      </div>
    </div>
  </NFormItem>

  <NFormItem :label="t('themeCustom.presets-and-transfer')">
    <div class="theme-custom-panel">
      <div class="theme-custom-actions">
        <NButton size="small" class="theme-touch-btn" @click="openSavePresetModal">
          <template #icon>
            <NIcon><SaveOutline /></NIcon>
          </template>
          {{ t('themeCustom.save-preset') }}
        </NButton>
        <NButton size="small" class="theme-touch-btn" @click="handleCopyThemeJson">
          <template #icon>
            <NIcon><CopyOutline /></NIcon>
          </template>
          {{ t('themeCustom.copy-json') }}
        </NButton>
        <NButton size="small" class="theme-touch-btn" @click="handleDownloadThemeJson">
          <template #icon>
            <NIcon><DownloadOutline /></NIcon>
          </template>
          {{ t('themeCustom.export-file') }}
        </NButton>
        <NButton size="small" type="primary" secondary class="theme-touch-btn" @click="openImportModal">
          <template #icon>
            <NIcon><PushOutline /></NIcon>
          </template>
          {{ t('themeCustom.import-theme') }}
        </NButton>
      </div>

      <div v-if="savedThemes.length > 0" class="theme-preset-list">
        <div v-for="item in savedThemes" :key="item.id" class="theme-preset-card">
          <button type="button" class="theme-preset-apply" @click="applyCustomTheme(item)">
            <span class="theme-preset-dot" :style="{ background: item.seed }" />
            <span class="theme-preset-info">
              <span class="theme-preset-name">{{ item.name }}</span>
              <span class="theme-preset-meta">
                {{ item.seed }} · {{ item.surfaceStyle }} · {{ item.radiusScale }}
              </span>
            </span>
          </button>
          <NButton
            quaternary
            circle
            type="error"
            class="theme-touch-btn"
            :title="t('themeCustom.delete-preset')"
            @click="deleteCustomTheme(item.id)"
          >
            <template #icon>
              <NIcon :size="16"><TrashOutline /></NIcon>
            </template>
          </NButton>
        </div>
      </div>
    </div>
  </NFormItem>

  <NModal v-model:show="showSaveModal">
    <NCard class="theme-modal-card" :title="t('themeCustom.save-preset')" :bordered="false" size="medium">
      <NSpace vertical :size="12">
        <NInput
          v-model:value="draftPresetName"
          :maxlength="40"
          :placeholder="t('themeCustom.preset-name-placeholder')"
        />
        <NInput
          v-model:value="draftPresetAuthor"
          :maxlength="40"
          :placeholder="t('themeCustom.preset-author-placeholder')"
        />
      </NSpace>
      <template #footer>
        <NSpace justify="end">
          <NButton class="theme-touch-btn" @click="showSaveModal = false">{{ t('app.cancel') }}</NButton>
          <NButton type="primary" class="theme-touch-btn" @click="handleSavePreset">{{ t('app.save') }}</NButton>
        </NSpace>
      </template>
    </NCard>
  </NModal>

  <NModal v-model:show="showImportModal">
    <NCard class="theme-modal-card" :title="t('themeCustom.import-theme')" :bordered="false" size="medium">
      <NSpace vertical :size="12">
        <NText depth="3">{{ t('themeCustom.import-hint') }}</NText>
        <div>
          <input ref="fileInputRef" type="file" accept=".json,application/json" hidden @change="handleFileChange" />
          <NButton size="small" class="theme-touch-btn" @click="triggerFileImport">
            <template #icon>
              <NIcon><ColorPaletteOutline /></NIcon>
            </template>
            {{ t('themeCustom.choose-json-file') }}
          </NButton>
        </div>
        <NInput
          :value="importText"
          type="textarea"
          :autosize="{ minRows: 5, maxRows: 10 }"
          :placeholder="t('themeCustom.paste-json-placeholder')"
          @update:value="validateImportDraft"
        />
        <NAlert v-if="importError" type="error">{{ importError }}</NAlert>
        <div v-if="importPreview" class="theme-import-preview">
          <span class="theme-preset-dot theme-preset-dot--lg" :style="{ background: importPreview.seed }" />
          <div class="theme-preset-info">
            <div class="theme-preset-name">{{ importPreview.name }}</div>
            <NSpace :size="6" wrap>
              <NTag size="small" round>{{ importPreview.seed }}</NTag>
              <NTag size="small" round>{{ importPreview.variant }}</NTag>
              <NTag size="small" round>{{ importPreview.surfaceStyle }}</NTag>
              <NTag size="small" round>{{ importPreview.radiusScale }}</NTag>
            </NSpace>
          </div>
        </div>
      </NSpace>
      <template #footer>
        <NSpace justify="end">
          <NButton class="theme-touch-btn" @click="showImportModal = false">{{ t('app.cancel') }}</NButton>
          <NButton type="primary" class="theme-touch-btn" :disabled="!importPreview" @click="confirmImportTheme">
            {{ t('themeCustom.apply-imported') }}
          </NButton>
        </NSpace>
      </template>
    </NCard>
  </NModal>
</template>

<style scoped>
.theme-radio-group {
  display: inline-flex;
  flex-wrap: wrap;
  max-width: 100%;
  row-gap: 6px;
}

.theme-preview-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
  gap: 8px;
  width: 100%;
}

.theme-preview-card {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
  border: 1px solid transparent;
  min-width: 0;
}

.theme-preview-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  min-width: 0;
}

.theme-preview-mode {
  font-size: 12px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.theme-preview-pill {
  padding: 2px 6px;
  font-size: 10px;
  font-weight: 600;
  font-family: var(--font-family-mono);
  flex-shrink: 0;
}

.theme-preview-surface {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px;
  border: 1px solid transparent;
}

.theme-preview-bar {
  flex: 1;
  height: 6px;
  border-radius: var(--radius-full, 999px);
}

.theme-preview-chip {
  padding: 1px 6px;
  font-size: 10px;
  font-weight: 700;
  flex-shrink: 0;
}

.theme-custom-panel {
  display: flex;
  flex-direction: column;
  gap: var(--m3-space-md, 12px);
  width: 100%;
}

.theme-custom-actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--m3-space-sm, 8px);
}

.theme-touch-btn {
  min-height: var(--m3-touch-target, 44px);
  min-width: var(--m3-touch-target, 44px);
}

.theme-preset-list {
  display: flex;
  flex-direction: column;
  gap: var(--m3-space-sm, 8px);
}

.theme-preset-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--m3-space-sm, 8px);
  padding: 6px 8px;
  border-radius: var(--m3-radius-md, 8px);
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
}

.theme-preset-apply {
  display: flex;
  align-items: center;
  gap: 10px;
  flex: 1;
  min-width: 0;
  min-height: var(--m3-touch-target, 44px);
  padding: 4px 6px;
  border: none;
  background: transparent;
  color: var(--m3-on-surface);
  text-align: left;
  cursor: pointer;
  border-radius: var(--m3-radius-sm, 6px);
}

.theme-preset-apply:hover {
  background: var(--m3-surface-container-high);
}

.theme-preset-dot {
  width: 22px;
  height: 22px;
  border-radius: var(--radius-full, 999px);
  border: 2px solid var(--m3-outline-variant);
  flex-shrink: 0;
}

.theme-preset-dot--lg {
  width: 32px;
  height: 32px;
}

.theme-preset-info {
  display: flex;
  flex-direction: column;
  min-width: 0;
  gap: 2px;
}

.theme-preset-name {
  font-weight: 600;
  font-size: var(--font-size-sm, 13px);
  color: var(--m3-on-surface);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.theme-preset-meta {
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface-variant);
}

.theme-modal-card {
  width: min(500px, calc(100vw - 24px));
  border-radius: var(--m3-radius-xl, 16px);
}

.theme-import-preview {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 10px 12px;
  border-radius: var(--m3-radius-md, 8px);
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
}
</style>
