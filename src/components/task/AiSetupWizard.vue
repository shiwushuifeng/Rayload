<script setup lang="ts">
/** @fileoverview 3-step guided setup wizard for AI Download configuration. */
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  NAlert,
  NAutoComplete,
  NButton,
  NIcon,
  NInput,
  NModal,
  NRadio,
  NRadioGroup,
  NSelect,
  NSpace,
  NStep,
  NSteps,
  NSwitch,
  NText,
} from 'naive-ui'
import { CheckmarkCircleOutline, FlashOutline, SparklesOutline } from '@vicons/ionicons5'
import {
  buildPresetSourcesForRegion,
  providerPresets,
  requiresApiKey,
  type ApprovalPolicy,
  type ProviderId,
  type Settings,
} from '@shared/utils/aiDownloads'
import {
  fetchAiModels,
  loadSettings,
  saveSettings,
  testAiConnection,
} from '@/composables/useAiDownloads'
import { usePlatform } from '@/composables/usePlatform'
import { useAppMessage } from '@/composables/useAppMessage'
import { getErrorMessage } from '@shared/utils/errorMessage'

const props = defineProps<{ show: boolean }>()
const emit = defineEmits<{
  'update:show': [value: boolean]
  completed: []
}>()

const { t } = useI18n()
const { isAndroid } = usePlatform()
const message = useAppMessage()

const step = ref(1)
const busy = ref(false)
const testing = ref(false)
const testOk = ref<boolean | null>(null)
const testMessage = ref('')
const availableModels = ref<string[]>([])
const region = ref<'cn' | 'global'>('cn')

const form = ref<Settings>({
  provider: 'deepseek',
  url: 'https://api.deepseek.com/v1',
  model: 'deepseek-chat',
  secret: '',
  saved: false,
  timeoutSec: 25,
  approvalPolicy: 'always',
  requireApproval: true,
  trustedDomains: [],
  enableWebSearch: true,
  enablePluginSources: true,
  pluginSourceFiles: [],
  sources: [],
})

const providerOptions = computed(() =>
  providerPresets.map((p) => ({ label: p.label, value: p.id })),
)

const modelOptions = computed(() =>
  availableModels.value.map((m) => ({ label: m, value: m })),
)

const needsKey = computed(() => requiresApiKey(form.value))
const canNextStep1 = computed(() => {
  if (!form.value.url.trim()) return false
  if (needsKey.value && !form.value.secret?.trim() && !form.value.saved) return false
  return true
})
const canNextStep2 = computed(() => Boolean(form.value.model.trim()))

function onProviderChange(provider: ProviderId): void {
  form.value.provider = provider
  const preset = providerPresets.find((p) => p.id === provider)
  if (preset) {
    if (preset.url) form.value.url = preset.url
    if (preset.modelHint) form.value.model = preset.modelHint
  }
  testOk.value = null
  testMessage.value = ''
  availableModels.value = []
}

async function hydrate(): Promise<void> {
  step.value = 1
  testOk.value = null
  testMessage.value = ''
  try {
    const existing = await loadSettings()
    form.value = {
      ...existing,
      secret: '',
    }
    if (!form.value.model.trim()) {
      const preset = providerPresets.find((p) => p.id === form.value.provider)
      if (preset?.modelHint) form.value.model = preset.modelHint
    }
  } catch {
    // Keep clean defaults.
  }
}

watch(
  () => props.show,
  (visible) => {
    if (visible) void hydrate()
  },
  { immediate: true },
)

async function runTestAndFetch(): Promise<void> {
  testing.value = true
  testOk.value = null
  testMessage.value = ''
  try {
    const result = await testAiConnection(form.value)
    testOk.value = result.ok
    testMessage.value = result.ok
      ? `${t('ai.wizard-test-ok')} (${result.latencyMs} ms)`
      : result.message || t('ai.wizard-test-failed')
    if (result.ok) {
      const models = await fetchAiModels(form.value).catch((): string[] => [])
      if (models.length > 0) {
        availableModels.value = models
        if (!form.value.model.trim() || !models.includes(form.value.model)) {
          form.value.model = models[0]
        }
      }
    }
  } catch (err) {
    testOk.value = false
    testMessage.value = getErrorMessage(err)
  } finally {
    testing.value = false
  }
}

async function finish(): Promise<void> {
  busy.value = true
  try {
    const presetSources = buildPresetSourcesForRegion(region.value, isAndroid.value)
    const mergedSources =
      form.value.sources.length > 0
        ? [
            ...form.value.sources,
            ...presetSources.filter((ps) => !form.value.sources.some((s) => s.url === ps.url)),
          ]
        : presetSources
    const policy: ApprovalPolicy = form.value.approvalPolicy ?? 'always'
    await saveSettings({
      ...form.value,
      approvalPolicy: policy,
      requireApproval: policy !== 'off',
      sources: mergedSources,
    })
    message.success(t('ai.saved'))
    emit('completed')
    emit('update:show', false)
  } catch (err) {
    message.error(getErrorMessage(err))
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <NModal
    :show="props.show"
    preset="card"
    :title="t('ai.wizard-title')"
    :closable="!busy"
    :mask-closable="!busy"
    style="width: min(560px, calc(100vw - 24px)); max-height: calc(100dvh - 32px); display: flex; flex-direction: column"
    :content-style="{ overflowY: 'auto', minHeight: '0' }"
    @update:show="(v) => emit('update:show', v)"
  >
    <div class="ai-wizard-body">
      <NSteps :current="step" size="small" class="ai-wizard-steps">
        <NStep :title="t('ai.wizard-step-provider')" />
        <NStep :title="t('ai.wizard-step-sources')" />
        <NStep :title="t('ai.wizard-step-safety')" />
      </NSteps>

      <div v-if="step === 1" class="ai-wizard-panel">
        <div class="ai-wizard-field">
          <label>{{ t('ai.provider') }}</label>
          <NSelect
            :value="form.provider"
            :options="providerOptions"
            @update:value="onProviderChange"
          />
        </div>
        <div class="ai-wizard-field">
          <label>{{ t('ai.endpoint') }}</label>
          <NInput v-model:value="form.url" placeholder="https://api.deepseek.com/v1" />
        </div>
        <div v-if="needsKey" class="ai-wizard-field">
          <label>{{ t('ai.key') }}</label>
          <NInput
            v-model:value="form.secret"
            type="password"
            show-password-on="click"
            :placeholder="form.saved ? t('ai.saved') : 'sk-...'"
          />
        </div>
        <div class="ai-wizard-actions-inline">
          <NButton secondary type="info" :loading="testing" :disabled="!canNextStep1" @click="runTestAndFetch">
            <template #icon><NIcon><FlashOutline /></NIcon></template>
            {{ t('ai.wizard-test-and-fetch') }}
          </NButton>
        </div>
        <NAlert v-if="testOk !== null" :type="testOk ? 'success' : 'error'" :show-icon="true">
          {{ testMessage }}
        </NAlert>
      </div>

      <div v-else-if="step === 2" class="ai-wizard-panel">
        <div class="ai-wizard-field">
          <label>{{ t('ai.model') }}</label>
          <NAutoComplete
            v-model:value="form.model"
            :options="modelOptions"
            :placeholder="providerPresets.find((p) => p.id === form.provider)?.modelHint || 'deepseek-chat'"
          />
        </div>
        <div class="ai-wizard-field">
          <label>{{ t('ai.wizard-region-label') }}</label>
          <NRadioGroup v-model:value="region">
            <NSpace vertical :size="8">
              <NRadio value="cn">{{ t('ai.wizard-region-cn') }}</NRadio>
              <NRadio value="global">{{ t('ai.wizard-region-global') }}</NRadio>
            </NSpace>
          </NRadioGroup>
        </div>
        <div class="ai-wizard-switch">
          <div>
            <div class="ai-wizard-switch-title">{{ t('ai.enable-web-search') }}</div>
            <NText depth="3" class="ai-wizard-hint">{{ t('ai.wizard-web-hint') }}</NText>
          </div>
          <NSwitch v-model:value="form.enableWebSearch" />
        </div>
      </div>

      <div v-else class="ai-wizard-panel">
        <div class="ai-wizard-field">
          <label>{{ t('ai.require-approval') }}</label>
          <NRadioGroup v-model:value="form.approvalPolicy">
            <NSpace vertical :size="8">
              <NRadio value="always">{{ t('ai.approval-policy-always') }}</NRadio>
              <NRadio value="external-only">{{ t('ai.approval-policy-external') }}</NRadio>
              <NRadio value="off">{{ t('ai.approval-policy-off') }}</NRadio>
            </NSpace>
          </NRadioGroup>
        </div>
        <NAlert type="info" :show-icon="true">
          <template #icon><NIcon><SparklesOutline /></NIcon></template>
          {{ t('ai.wizard-ready-hint') }}
        </NAlert>
      </div>
    </div>

    <template #footer>
      <div class="ai-wizard-footer">
        <NButton v-if="step > 1" :disabled="busy" @click="step -= 1">
          {{ t('onboarding.back') }}
        </NButton>
        <div class="ai-wizard-spacer" />
        <NButton v-if="step < 3" type="primary" :disabled="step === 1 ? !canNextStep1 : !canNextStep2" @click="step += 1">
          {{ t('onboarding.next') }}
        </NButton>
        <NButton v-else type="primary" :loading="busy" @click="finish">
          <template #icon><NIcon><CheckmarkCircleOutline /></NIcon></template>
          {{ t('ai.wizard-finish') }}
        </NButton>
      </div>
    </template>
  </NModal>
</template>

<style scoped>
.ai-wizard-body {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.ai-wizard-panel {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ai-wizard-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: var(--font-size-sm, 13px);
  font-weight: 500;
}

.ai-wizard-switch {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border-radius: var(--radius-md, 10px);
  background: var(--m3-surface-container);
}

.ai-wizard-switch-title {
  font-size: var(--font-size-sm, 13px);
  font-weight: 600;
}

.ai-wizard-hint {
  font-size: var(--font-size-xs, 12px);
}

.ai-wizard-footer {
  display: flex;
  align-items: center;
  gap: 8px;
}

.ai-wizard-spacer {
  flex: 1;
}
</style>
