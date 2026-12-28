<script setup lang="ts">
/** @fileoverview Settings panel for managing WebDAV download targets and default destination. */
import { computed, onMounted, ref } from 'vue'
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
  useDialog,
} from 'naive-ui'
import { AddOutline, CloudUploadOutline, CreateOutline, TrashOutline, CheckmarkCircleOutline } from '@vicons/ionicons5'
import { useWebDavStore, type WebDavTargetSummary, type WebDavTestResult } from '@/stores/webdav'
import { useAppMessage } from '@/composables/useAppMessage'
import { getErrorMessage } from '@shared/utils/errorMessage'

const props = defineProps<{
  defaultTargetId: string
}>()

const emit = defineEmits<{
  'update:defaultTargetId': [value: string]
}>()

const { t } = useI18n()
const webdavStore = useWebDavStore()
const message = useAppMessage()
const dialog = useDialog()

const showModal = ref(false)
const saving = ref(false)
const testing = ref(false)
const testResult = ref<WebDavTestResult | null>(null)
const testError = ref<string | null>(null)

const editingId = ref<string | null>(null)
const editingHasPassword = ref(false)
const draftName = ref('')
const draftBaseUrl = ref('')
const draftRemoteDir = ref('/')
const draftUsername = ref('')
const draftPassword = ref('')
const draftClearPassword = ref(false)
const draftVerifyTls = ref(true)

const defaultTargetOptions = computed(() => [
  { label: t('webdav.destination-local'), value: '' },
  ...webdavStore.targets.map((target) => ({
    label: `${target.name} (${target.remoteDir})`,
    value: target.id,
  })),
])

function openAddModal(): void {
  editingId.value = null
  editingHasPassword.value = false
  draftName.value = ''
  draftBaseUrl.value = ''
  draftRemoteDir.value = '/Rayload'
  draftUsername.value = ''
  draftPassword.value = ''
  draftClearPassword.value = false
  draftVerifyTls.value = true
  testResult.value = null
  testError.value = null
  showModal.value = true
}

function openEditModal(target: WebDavTargetSummary): void {
  editingId.value = target.id
  editingHasPassword.value = target.hasPassword
  draftName.value = target.name
  draftBaseUrl.value = target.baseUrl
  draftRemoteDir.value = target.remoteDir
  draftUsername.value = target.username
  draftPassword.value = ''
  draftClearPassword.value = false
  draftVerifyTls.value = target.verifyTls
  testResult.value = null
  testError.value = null
  showModal.value = true
}

function buildPayload() {
  let password: string | null | undefined
  if (draftClearPassword.value) {
    password = ''
  } else if (draftPassword.value.length > 0) {
    password = draftPassword.value
  } else {
    password = editingId.value ? null : ''
  }
  return {
    id: editingId.value,
    name: draftName.value.trim(),
    baseUrl: draftBaseUrl.value.trim(),
    remoteDir: draftRemoteDir.value.trim() || '/',
    username: draftUsername.value.trim(),
    password,
    verifyTls: draftVerifyTls.value,
  }
}

async function handleTestConnection(): Promise<void> {
  testing.value = true
  testResult.value = null
  testError.value = null
  try {
    const res = await webdavStore.testTarget(buildPayload())
    testResult.value = res
  } catch (err) {
    testError.value = getErrorMessage(err)
  } finally {
    testing.value = false
  }
}

async function handleSave(): Promise<void> {
  saving.value = true
  try {
    await webdavStore.saveTarget(buildPayload())
    message.success(t('webdav.target-saved'))
    showModal.value = false
  } catch (err) {
    message.error(getErrorMessage(err), { closable: true })
  } finally {
    saving.value = false
  }
}

function handleDelete(target: WebDavTargetSummary): void {
  dialog.warning({
    title: t('webdav.delete-title'),
    content: t('webdav.delete-confirm', { name: target.name }),
    positiveText: t('app.confirm'),
    negativeText: t('app.cancel'),
    onPositiveClick: async () => {
      try {
        await webdavStore.deleteTarget(target.id)
        if (props.defaultTargetId === target.id) {
          emit('update:defaultTargetId', '')
        }
        message.success(t('webdav.target-deleted'))
      } catch (err) {
        message.error(getErrorMessage(err))
      }
    },
  })
}

onMounted(() => {
  void webdavStore.loadTargets().catch(() => {})
})
</script>

<template>
  <NDivider title-placement="left">{{ t('webdav.section-title') }}</NDivider>
  <div class="webdav-section">
    <NText depth="3" class="webdav-hint">
      {{ t('webdav.section-description') }}
    </NText>

    <NFormItem :label="t('webdav.default-target-label')">
      <NSelect
        :value="defaultTargetId"
        :options="defaultTargetOptions"
        class="webdav-select"
        @update:value="(val) => emit('update:defaultTargetId', String(val ?? ''))"
      />
    </NFormItem>

    <div class="webdav-list">
      <div v-for="target in webdavStore.targets" :key="target.id" class="webdav-card">
        <div class="webdav-card-main">
          <div class="webdav-card-title-row">
            <NIcon :size="16" class="webdav-card-icon"><CloudUploadOutline /></NIcon>
            <span class="webdav-card-name">{{ target.name }}</span>
            <NTag v-if="target.id === defaultTargetId" size="small" type="primary" round>
              {{ t('webdav.default-badge') }}
            </NTag>
            <NTag v-if="target.baseUrl.startsWith('http://')" size="small" type="warning" round> HTTP </NTag>
          </div>
          <div class="webdav-card-meta">
            <span>{{ target.baseUrl }}</span>
            <span>· {{ target.remoteDir }}</span>
            <span v-if="target.username">· {{ target.username }}</span>
          </div>
        </div>
        <div class="webdav-card-actions">
          <NButton
            quaternary
            circle
            class="webdav-touch-btn"
            :title="t('webdav.edit-target')"
            @click="openEditModal(target)"
          >
            <template #icon>
              <NIcon :size="18"><CreateOutline /></NIcon>
            </template>
          </NButton>
          <NButton
            quaternary
            circle
            type="error"
            class="webdav-touch-btn"
            :title="t('webdav.delete-target')"
            @click="handleDelete(target)"
          >
            <template #icon>
              <NIcon :size="18"><TrashOutline /></NIcon>
            </template>
          </NButton>
        </div>
      </div>

      <NButton dashed class="webdav-add-btn" @click="openAddModal">
        <template #icon>
          <NIcon :size="18"><AddOutline /></NIcon>
        </template>
        {{ t('webdav.add-target') }}
      </NButton>
    </div>

    <NModal v-model:show="showModal" :mask-closable="!saving">
      <NCard
        class="webdav-modal-card"
        :title="editingId ? t('webdav.edit-target') : t('webdav.add-target')"
        :bordered="false"
        size="medium"
      >
        <NForm label-placement="top" size="medium">
          <NFormItem :label="t('webdav.field-name')">
            <NInput v-model:value="draftName" :placeholder="t('webdav.field-name-placeholder')" />
          </NFormItem>
          <NFormItem :label="t('webdav.field-url')">
            <NInput v-model:value="draftBaseUrl" :placeholder="t('webdav.field-url-placeholder')" />
          </NFormItem>
          <NFormItem :label="t('webdav.field-remote-dir')">
            <NInput v-model:value="draftRemoteDir" placeholder="/Rayload" />
          </NFormItem>
          <NFormItem :label="t('webdav.field-username')">
            <NInput v-model:value="draftUsername" :placeholder="t('webdav.field-username-placeholder')" />
          </NFormItem>
          <NFormItem :label="t('webdav.field-password')">
            <NInput
              v-model:value="draftPassword"
              type="password"
              show-password-on="click"
              :disabled="draftClearPassword"
              :placeholder="
                editingHasPassword
                  ? t('webdav.field-password-saved-placeholder')
                  : t('webdav.field-password-placeholder')
              "
            />
          </NFormItem>
          <NFormItem v-if="editingHasPassword" :label="t('webdav.clear-saved-password')">
            <NSwitch v-model:value="draftClearPassword" />
          </NFormItem>
          <NFormItem :label="t('webdav.field-verify-tls')">
            <NSwitch v-model:value="draftVerifyTls" />
          </NFormItem>
        </NForm>

        <NAlert v-if="testResult" :type="testResult.plainHttpWarning ? 'warning' : 'success'" class="webdav-alert">
          <template #icon>
            <NIcon><CheckmarkCircleOutline /></NIcon>
          </template>
          <div>
            {{ testResult.remoteDirExists ? t('webdav.test-connected') : t('webdav.test-connected-create-dir') }}
          </div>
          <div v-if="testResult.plainHttpWarning" class="webdav-http-warn">
            {{ t('webdav.plain-http-warning') }}
          </div>
        </NAlert>
        <NAlert v-if="testError" type="error" class="webdav-alert">
          {{ testError }}
        </NAlert>

        <template #footer>
          <NSpace justify="space-between" align="center" wrap>
            <NButton class="webdav-action-btn" :loading="testing" @click="handleTestConnection">
              {{ t('webdav.test-connection') }}
            </NButton>
            <NSpace>
              <NButton class="webdav-action-btn" :disabled="saving" @click="showModal = false">
                {{ t('app.cancel') }}
              </NButton>
              <NButton type="primary" class="webdav-action-btn" :loading="saving" @click="handleSave">
                {{ t('app.save') }}
              </NButton>
            </NSpace>
          </NSpace>
        </template>
      </NCard>
    </NModal>
  </div>
</template>

<style scoped>
.webdav-section {
  display: flex;
  flex-direction: column;
  gap: 12px;
  margin-bottom: 12px;
}

.webdav-hint {
  font-size: var(--font-size-sm, 12px);
  line-height: 1.45;
}

.webdav-select {
  max-width: 420px;
}

.webdav-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.webdav-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border-radius: var(--m3-radius-md, 12px);
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
}

.webdav-card-main {
  min-width: 0;
  flex: 1;
}

.webdav-card-title-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 2px;
}

.webdav-card-icon {
  color: var(--m3-primary);
}

.webdav-card-name {
  font-weight: 600;
  color: var(--m3-on-surface);
  overflow-wrap: anywhere;
}

.webdav-card-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface-variant);
  overflow-wrap: anywhere;
}

.webdav-card-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}

.webdav-touch-btn {
  min-width: 44px;
  min-height: 44px;
}

.webdav-add-btn,
.webdav-action-btn {
  min-height: 44px;
}

.webdav-modal-card {
  width: min(520px, calc(100vw - 24px));
  border-radius: var(--m3-radius-lg, 16px);
}

.webdav-alert {
  margin-top: 8px;
}

.webdav-http-warn {
  margin-top: 4px;
  font-size: 12px;
}
</style>
