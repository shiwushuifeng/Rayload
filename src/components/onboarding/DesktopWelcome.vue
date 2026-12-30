<script setup lang="ts">
/** @fileoverview Lightweight 3-step first-run onboarding wizard for Desktop (Windows/macOS/Linux). */
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  NButton,
  NIcon,
  NInput,
  NModal,
  NRadio,
  NRadioGroup,
  NSpace,
  NStep,
  NSteps,
  NSwitch,
  NText,
} from 'naive-ui'
import {
  CheckmarkCircleOutline,
  FolderOpenOutline,
  SparklesOutline,
  WifiOutline,
} from '@vicons/ionicons5'
import { open } from '@tauri-apps/plugin-dialog'
import { usePreferenceStore } from '@/stores/preference'
import { APP_THEME } from '@shared/constants'
import type { FloatWindowMode } from '@shared/types'

const STORAGE_KEY = 'rayload-desktop-onboarding-v1'

const { t } = useI18n()
const router = useRouter()
const preferenceStore = usePreferenceStore()

const visible = ref(true)
const step = ref(1)
const saving = ref(false)

const downloadDir = ref(preferenceStore.config.dir || '')
const minimizeToTray = ref(preferenceStore.config.minimizeToTrayOnClose !== false)
const openAtLogin = ref(Boolean(preferenceStore.config.openAtLogin))
const theme = ref(preferenceStore.config.theme || APP_THEME.AUTO)
const floatWindow = ref<FloatWindowMode>(preferenceStore.config.floatWindow || 'off')

const themeOptions = computed(() => [
  { value: APP_THEME.AUTO, label: t('preferences.theme-auto') },
  { value: APP_THEME.LIGHT, label: t('preferences.theme-light') },
  { value: APP_THEME.DARK, label: t('preferences.theme-dark') },
])

function markComplete(): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, 'complete')
  } catch {
    // Ignore storage errors.
  }
  visible.value = false
}

async function pickDownloadDir(): Promise<void> {
  try {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath: downloadDir.value || undefined,
    })
    if (typeof selected === 'string' && selected.trim()) {
      downloadDir.value = selected
    }
  } catch {
    // User cancelled dialog.
  }
}

async function applyAndFinish(navigateTo?: 'ai-download' | 'lan-devices'): Promise<void> {
  saving.value = true
  try {
    preferenceStore.updatePreference({
      ...(downloadDir.value.trim() ? { dir: downloadDir.value.trim() } : {}),
      minimizeToTrayOnClose: minimizeToTray.value,
      openAtLogin: openAtLogin.value,
      theme: theme.value,
      floatWindow: floatWindow.value,
    })
    await preferenceStore.savePreference()
    markComplete()
    if (navigateTo) {
      void router.push({ name: navigateTo })
    }
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <NModal
    :show="visible"
    preset="card"
    :title="t('onboarding.desktop-title')"
    :closable="true"
    :mask-closable="false"
    style="width: min(540px, calc(100vw - 24px)); max-height: calc(100dvh - 32px); display: flex; flex-direction: column"
    :content-style="{ overflowY: 'auto', minHeight: '0' }"
    @update:show="(v) => { if (!v) markComplete() }"
  >
    <div class="desktop-welcome-body">
      <NText depth="3">{{ t('onboarding.desktop-subtitle') }}</NText>

      <NSteps :current="step" size="small">
        <NStep :title="t('onboarding.desktop-step-basics')" />
        <NStep :title="t('onboarding.desktop-step-appearance')" />
        <NStep :title="t('onboarding.desktop-step-ready')" />
      </NSteps>

      <div v-if="step === 1" class="welcome-panel">
        <div class="welcome-field">
          <label>{{ t('onboarding.desktop-download-dir') }}</label>
          <div class="welcome-dir-row">
            <NInput v-model:value="downloadDir" readonly />
            <NButton secondary @click="pickDownloadDir">
              <template #icon><NIcon><FolderOpenOutline /></NIcon></template>
              {{ t('onboarding.desktop-choose-dir') }}
            </NButton>
          </div>
        </div>
        <div class="welcome-switch">
          <span>{{ t('onboarding.desktop-minimize-tray') }}</span>
          <NSwitch v-model:value="minimizeToTray" />
        </div>
        <div class="welcome-switch">
          <span>{{ t('preferences.open-at-login') }}</span>
          <NSwitch v-model:value="openAtLogin" />
        </div>
      </div>

      <div v-else-if="step === 2" class="welcome-panel">
        <div class="welcome-field">
          <label>{{ t('preferences.appearance') }}</label>
          <NRadioGroup v-model:value="theme">
            <NSpace :size="12" wrap>
              <NRadio v-for="opt in themeOptions" :key="opt.value" :value="opt.value">
                {{ opt.label }}
              </NRadio>
            </NSpace>
          </NRadioGroup>
        </div>
        <div class="welcome-field">
          <label>{{ t('preferences.float-window') }}</label>
          <NRadioGroup v-model:value="floatWindow">
            <NSpace :size="12" wrap>
              <NRadio value="off">{{ t('preferences.float-window-off') }}</NRadio>
              <NRadio value="downloading">{{ t('preferences.float-window-downloading') }}</NRadio>
              <NRadio value="always">{{ t('preferences.float-window-always') }}</NRadio>
            </NSpace>
          </NRadioGroup>
        </div>
      </div>

      <div v-else class="welcome-panel">
        <NText depth="3">{{ t('onboarding.desktop-quick-hint') }}</NText>
        <div class="welcome-quick-actions">
          <NButton secondary type="primary" :loading="saving" @click="applyAndFinish('ai-download')">
            <template #icon><NIcon><SparklesOutline /></NIcon></template>
            {{ t('onboarding.desktop-go-ai') }}
          </NButton>
          <NButton secondary :loading="saving" @click="applyAndFinish('lan-devices')">
            <template #icon><NIcon><WifiOutline /></NIcon></template>
            {{ t('navigation.lan-devices') }}
          </NButton>
        </div>
      </div>
    </div>

    <template #footer>
      <div class="welcome-footer">
        <NButton quaternary @click="markComplete">{{ t('onboarding.skip') }}</NButton>
        <div class="welcome-spacer" />
        <NButton v-if="step > 1" @click="step -= 1">{{ t('onboarding.back') }}</NButton>
        <NButton v-if="step < 3" type="primary" @click="step += 1">{{ t('onboarding.next') }}</NButton>
        <NButton v-else type="primary" :loading="saving" @click="applyAndFinish()">
          <template #icon><NIcon><CheckmarkCircleOutline /></NIcon></template>
          {{ t('onboarding.desktop-start') }}
        </NButton>
      </div>
    </template>
  </NModal>
</template>

<style scoped>
.desktop-welcome-body {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.welcome-panel {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.welcome-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: var(--font-size-sm, 13px);
  font-weight: 500;
}

.welcome-dir-row {
  display: flex;
  gap: 8px;
}

.welcome-switch {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border-radius: var(--radius-md, 10px);
  background: var(--m3-surface-container);
  font-size: var(--font-size-sm, 13px);
}

.welcome-quick-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}

.welcome-footer {
  display: flex;
  align-items: center;
  gap: 8px;
}

.welcome-spacer {
  flex: 1;
}
</style>
