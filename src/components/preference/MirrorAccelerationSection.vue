<script setup lang="ts">
/** @fileoverview Settings panel for mirror acceleration, user custom mirrors, live probing, and official mirror patch. */
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  NAlert,
  NButton,
  NCard,
  NDivider,
  NForm,
  NFormItem,
  NIcon,
  NInput,
  NModal,
  NSelect,
  NSpace,
  NSwitch,
  NTag,
  NText,
} from 'naive-ui'
import {
  AddOutline,
  CheckmarkCircleOutline,
  CloudDownloadOutline,
  FlashOutline,
  TrashOutline,
  CloseCircleOutline,
} from '@vicons/ionicons5'
import { useMirrorStore, type MirrorProbeResult, type MirrorRewriteMode, type MirrorRule } from '@/stores/mirror'
import { useAppMessage } from '@/composables/useAppMessage'
import { getErrorMessage } from '@shared/utils/errorMessage'

const { t } = useI18n()
const mirrorStore = useMirrorStore()
const message = useAppMessage()

const installingPatch = ref(false)
const probing = ref(false)
const probeInputUrl = ref('https://github.com/shiwushuifeng/Rayload/releases/latest')
const probeResults = ref<MirrorProbeResult[]>([])

const showAddModal = ref(false)
const savingRule = ref(false)
const draftName = ref('')
const draftMatchPattern = ref('^https://github\\.com/')
const draftMirrorName = ref('')
const draftMode = ref<MirrorRewriteMode>('prefix')
const draftTemplate = ref('https://your-worker.workers.dev/{url}')
const draftHost = ref('hf-mirror.com')

const modeOptions = [
  { label: 'Prefix ({url})', value: 'prefix' },
  { label: 'Replace Host', value: 'replace-host' },
  { label: 'Regex Template', value: 'template' },
]

async function handleToggleEnabled(enabled: boolean): Promise<void> {
  try {
    await mirrorStore.saveConfig({ ...mirrorStore.config, enabled })
  } catch (err) {
    message.error(getErrorMessage(err))
  }
}

async function handleToggleAutoFallback(autoFallbackOnError: boolean): Promise<void> {
  try {
    await mirrorStore.saveConfig({ ...mirrorStore.config, autoFallbackOnError })
  } catch (err) {
    message.error(getErrorMessage(err))
  }
}

async function handleInstallOfficialPatch(): Promise<void> {
  installingPatch.value = true
  try {
    await mirrorStore.installOfficialPatch()
    message.success(t('mirror.patch-installed'))
  } catch (err) {
    message.error(getErrorMessage(err), { closable: true })
  } finally {
    installingPatch.value = false
  }
}

function openAddModal(): void {
  draftName.value = ''
  draftMatchPattern.value = '^https://github\\.com/'
  draftMirrorName.value = ''
  draftMode.value = 'prefix'
  draftTemplate.value = 'https://your-worker.workers.dev/{url}'
  draftHost.value = ''
  showAddModal.value = true
}

async function handleAddRule(): Promise<void> {
  savingRule.value = true
  try {
    const id = `user-${Date.now().toString(36)}`
    const newRule: MirrorRule = {
      id,
      name: draftName.value.trim(),
      category: 'custom',
      matchPattern: draftMatchPattern.value.trim(),
      enabled: true,
      mirrors: [
        {
          id: `${id}-m1`,
          name: draftMirrorName.value.trim() || draftName.value.trim(),
          mode: draftMode.value,
          template: draftMode.value === 'replace-host' ? '' : draftTemplate.value.trim(),
          host: draftMode.value === 'replace-host' ? draftHost.value.trim() : '',
          enabled: true,
        },
      ],
    }
    await mirrorStore.saveConfig({
      ...mirrorStore.config,
      userRules: [...mirrorStore.config.userRules, newRule],
    })
    showAddModal.value = false
    message.success(t('mirror.rule-saved'))
  } catch (err) {
    message.error(getErrorMessage(err), { closable: true })
  } finally {
    savingRule.value = false
  }
}

async function handleDeleteRule(ruleId: string): Promise<void> {
  try {
    await mirrorStore.saveConfig({
      ...mirrorStore.config,
      userRules: mirrorStore.config.userRules.filter((r) => r.id !== ruleId),
    })
    message.success(t('mirror.rule-deleted'))
  } catch (err) {
    message.error(getErrorMessage(err))
  }
}

async function handleProbe(): Promise<void> {
  if (probing.value || !probeInputUrl.value.trim()) return
  probing.value = true
  probeResults.value = []
  try {
    probeResults.value = await mirrorStore.probeUrl(probeInputUrl.value.trim())
    if (!probeResults.value.length) {
      message.info(t('mirror.probe-no-match'))
    }
  } catch (err) {
    message.error(getErrorMessage(err))
  } finally {
    probing.value = false
  }
}

onMounted(() => {
  void mirrorStore.loadConfig().catch(() => {})
})
</script>

<template>
  <NDivider title-placement="left">{{ t('mirror.section-title') }}</NDivider>
  <div class="mirror-section">
    <NText depth="3" class="mirror-hint">{{ t('mirror.section-description') }}</NText>

    <NFormItem :label="t('mirror.enable-label')">
      <NSwitch :value="mirrorStore.config.enabled" @update:value="handleToggleEnabled" />
    </NFormItem>

    <NFormItem :label="t('mirror.auto-fallback-label')">
      <NSwitch
        :value="mirrorStore.config.autoFallbackOnError"
        :disabled="!mirrorStore.config.enabled"
        @update:value="handleToggleAutoFallback"
      />
    </NFormItem>

    <!-- Official Mirror Patch Plugin -->
    <div class="mirror-patch-card">
      <div class="mirror-patch-main">
        <div class="mirror-patch-title">
          <NIcon :size="16" class="mirror-icon"><CloudDownloadOutline /></NIcon>
          <span>{{ t('mirror.official-patch-title') }}</span>
          <NTag v-if="mirrorStore.officialPatchInstalled" size="small" type="success" round>
            v{{ mirrorStore.officialPatchVersion }}
          </NTag>
          <NTag v-else size="small" round>{{ t('mirror.patch-not-installed') }}</NTag>
        </div>
        <div class="mirror-patch-sub">
          {{ t('mirror.official-patch-hint') }}
        </div>
      </div>
      <NButton
        size="small"
        type="primary"
        secondary
        class="mirror-touch-btn"
        :loading="installingPatch"
        @click="handleInstallOfficialPatch"
      >
        {{ mirrorStore.officialPatchInstalled ? t('mirror.patch-update') : t('mirror.patch-install') }}
      </NButton>
    </div>

    <!-- User custom mirrors (highest priority) -->
    <div class="mirror-rules-list">
      <div v-for="rule in mirrorStore.config.userRules" :key="rule.id" class="mirror-rule-card">
        <div class="mirror-rule-main">
          <div class="mirror-rule-title">
            <span>{{ rule.name }}</span>
            <NTag size="small" type="primary" round>{{ t('mirror.source-user') }}</NTag>
          </div>
          <div class="mirror-rule-meta">
            <code>{{ rule.matchPattern }}</code>
            <span v-if="rule.mirrors[0]">
              → {{ rule.mirrors[0].mode === 'replace-host' ? rule.mirrors[0].host : rule.mirrors[0].template }}
            </span>
          </div>
        </div>
        <NButton
          quaternary
          circle
          type="error"
          class="mirror-touch-btn"
          :title="t('app.delete')"
          @click="handleDeleteRule(rule.id)"
        >
          <template #icon>
            <NIcon :size="18"><TrashOutline /></NIcon>
          </template>
        </NButton>
      </div>

      <div
        v-for="rule in mirrorStore.pluginRules"
        :key="`p-${rule.id}`"
        class="mirror-rule-card mirror-rule-card--plugin"
      >
        <div class="mirror-rule-main">
          <div class="mirror-rule-title">
            <span>{{ rule.name }}</span>
            <NTag size="small" round>{{ t('mirror.source-plugin') }}</NTag>
          </div>
          <div class="mirror-rule-meta">
            <span>{{ rule.mirrors.map((m) => m.name).join(' · ') }}</span>
          </div>
        </div>
      </div>

      <NButton dashed class="mirror-touch-btn" @click="openAddModal">
        <template #icon>
          <NIcon :size="18"><AddOutline /></NIcon>
        </template>
        {{ t('mirror.add-custom-rule') }}
      </NButton>
    </div>

    <!-- Live Mirror Prober -->
    <div class="mirror-probe-box">
      <div class="mirror-probe-bar">
        <NInput
          v-model:value="probeInputUrl"
          class="mirror-probe-input"
          :placeholder="t('mirror.probe-url-placeholder')"
        />
        <NButton class="mirror-touch-btn" :loading="probing" @click="handleProbe">
          <template #icon>
            <NIcon><FlashOutline /></NIcon>
          </template>
          {{ t('mirror.probe-test') }}
        </NButton>
      </div>
      <div v-if="probeResults.length > 0" class="mirror-probe-results">
        <div v-for="res in probeResults" :key="`${res.ruleId}-${res.mirrorId}`" class="mirror-probe-row">
          <NIcon :size="16" :class="res.ok ? 'probe-ok' : 'probe-fail'">
            <CheckmarkCircleOutline v-if="res.ok" />
            <CloseCircleOutline v-else />
          </NIcon>
          <span class="probe-name">{{ res.mirrorName }}</span>
          <NTag size="tiny" round :type="res.ok ? 'success' : 'error'">
            {{ res.ok ? `${res.latencyMs} ms` : res.error || `HTTP ${res.statusCode}` }}
          </NTag>
        </div>
      </div>
    </div>

    <NModal v-model:show="showAddModal" :mask-closable="!savingRule">
      <NCard class="mirror-modal-card" :title="t('mirror.add-custom-rule')" :bordered="false" size="medium">
        <NForm label-placement="top" size="medium">
          <NFormItem :label="t('mirror.field-name')">
            <NInput v-model:value="draftName" :placeholder="t('mirror.field-name-placeholder')" />
          </NFormItem>
          <NFormItem :label="t('mirror.field-match')">
            <NInput v-model:value="draftMatchPattern" placeholder="^https://github\.com/" />
          </NFormItem>
          <NFormItem :label="t('mirror.field-mode')">
            <NSelect v-model:value="draftMode" :options="modeOptions" />
          </NFormItem>
          <NFormItem v-if="draftMode === 'replace-host'" :label="t('mirror.field-host')">
            <NInput v-model:value="draftHost" placeholder="hf-mirror.com" />
          </NFormItem>
          <NFormItem v-else :label="t('mirror.field-template')">
            <NInput v-model:value="draftTemplate" placeholder="https://your-worker.workers.dev/{url}" />
          </NFormItem>
          <NFormItem :label="t('mirror.field-mirror-name')">
            <NInput v-model:value="draftMirrorName" :placeholder="t('mirror.field-mirror-name-placeholder')" />
          </NFormItem>
        </NForm>
        <NAlert type="info" :show-icon="true">
          {{ t('mirror.priority-hint') }}
        </NAlert>
        <template #footer>
          <NSpace justify="end">
            <NButton class="mirror-touch-btn" :disabled="savingRule" @click="showAddModal = false">
              {{ t('app.cancel') }}
            </NButton>
            <NButton type="primary" class="mirror-touch-btn" :loading="savingRule" @click="handleAddRule">
              {{ t('app.save') }}
            </NButton>
          </NSpace>
        </template>
      </NCard>
    </NModal>
  </div>
</template>

<style scoped>
.mirror-section {
  display: flex;
  flex-direction: column;
  gap: 10px;
  margin-bottom: 12px;
}

.mirror-hint {
  font-size: var(--font-size-sm, 12px);
  line-height: 1.45;
}

.mirror-patch-card,
.mirror-rule-card {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 12px;
  border-radius: var(--radius-md, 12px);
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
}

.mirror-rule-card--plugin {
  opacity: 0.92;
}

.mirror-patch-main,
.mirror-rule-main {
  flex: 1 1 200px;
  min-width: 0;
}

.mirror-patch-title,
.mirror-rule-title {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  font-weight: 600;
  color: var(--m3-on-surface);
}

.mirror-icon {
  color: var(--m3-primary);
}

.mirror-patch-sub,
.mirror-rule-meta {
  margin-top: 3px;
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface-variant);
  overflow-wrap: anywhere;
}

.mirror-rules-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.mirror-probe-box {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  border-radius: var(--radius-md, 12px);
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
}

.mirror-probe-bar {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.mirror-probe-input {
  flex: 1 1 200px;
  min-width: 0;
}

.mirror-probe-results {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.mirror-probe-row {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: var(--font-size-xs, 12px);
}

.probe-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.probe-ok {
  color: var(--m3-success);
  flex-shrink: 0;
}

.probe-fail {
  color: var(--m3-error);
  flex-shrink: 0;
}

.mirror-touch-btn {
  min-height: 44px;
  min-width: 44px;
}

.mirror-modal-card {
  width: min(520px, calc(100vw - 24px));
  border-radius: var(--radius-lg, 16px);
}
</style>
