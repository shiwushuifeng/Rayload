<script setup lang="ts">
/** @fileoverview Guided 5-step modal wizard for connecting a LAN Rayload peer. */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { NButton, NColorPicker, NIcon, NInput, NModal, NSpin, NTag } from 'naive-ui'
import {
  CheckmarkCircleOutline,
  ChevronDownOutline,
  CloseOutline,
  LinkOutline,
  RefreshOutline,
  ScanOutline,
  SendOutline,
  ShieldCheckmarkOutline,
  WifiOutline,
} from '@vicons/ionicons5'
import QrScanner from '@/components/lan/QrScanner.vue'
import LanWizardDiagnostic from '@/components/lan/LanWizardDiagnostic.vue'
import { deviceArchLabel } from '@/composables/usePlatform'
import { getRayloadNativeBridge } from '@/composables/useAndroidNative'
import type { LanWizardStep, useLanWizard } from '@/composables/useLanWizard'

const props = defineProps<{
  wizard: ReturnType<typeof useLanWizard>
}>()

const { t } = useI18n()

const steps: readonly LanWizardStep[] = ['prepare', 'method', 'verify', 'wait', 'finish']

const stepLabels = computed(() => ({
  prepare: t('lan-wizard.step-prepare'),
  method: t('lan-wizard.step-method'),
  verify: t('lan-wizard.step-verify'),
  wait: t('lan-wizard.step-wait'),
  finish: t('lan-wizard.step-finish'),
}))

const currentStepIndex = computed(() => steps.indexOf(props.wizard.step.value))
const canOpenSettings = computed(() => Boolean(getRayloadNativeBridge()?.openAppSettings))

function retryCurrentDiagnostic(): void {
  const w = props.wizard
  if (w.step.value === 'prepare') {
    void w.refreshPrepare()
  } else if (w.step.value === 'method') {
    if (w.method.value === 'scan') void w.scanNetwork()
    else if (w.method.value === 'manual') void w.submitManualAddress()
  } else if (w.step.value === 'verify') {
    void w.startPairing()
  } else if (w.step.value === 'wait') {
    void w.retryPairing()
  }
}

function handleDiagnosticBack(): void {
  const w = props.wizard
  w.diagnostic.value = null
  if (w.step.value === 'wait') {
    void w.cancelWaiting()
  }
}
</script>

<template>
  <NModal
    :show="wizard.visible.value"
    :mask-closable="false"
    :auto-focus="false"
    transform-origin="center"
    @update:show="(visible: boolean) => !visible && wizard.close()"
  >
    <div class="lan-wizard" role="dialog" aria-modal="true" :aria-label="t('lan-wizard.title')">
      <header class="lan-wizard__header">
        <div>
          <h3>{{ t('lan-wizard.title') }}</h3>
          <p>{{ t('lan-wizard.subtitle') }}</p>
        </div>
        <NButton quaternary circle size="small" :aria-label="t('app.close')" @click="wizard.close()">
          <template #icon
            ><NIcon :size="18"><CloseOutline /></NIcon
          ></template>
        </NButton>
      </header>

      <ol class="lan-wizard__steps" aria-label="Wizard steps">
        <li
          v-for="(stepKey, index) in steps"
          :key="stepKey"
          class="lan-wizard__step"
          :class="{
            active: index === currentStepIndex,
            done: index < currentStepIndex,
          }"
        >
          <span class="lan-wizard__step-dot">{{ index + 1 }}</span>
          <span class="lan-wizard__step-label">{{ stepLabels[stepKey] }}</span>
        </li>
      </ol>

      <div class="lan-wizard__body">
        <LanWizardDiagnostic
          v-if="wizard.diagnostic.value"
          :code="wizard.diagnostic.value.code"
          :show-settings="canOpenSettings"
          @retry="retryCurrentDiagnostic"
          @request-permission="wizard.requestLocalNetworkPermission()"
          @open-settings="wizard.openSystemSettings()"
          @back="handleDiagnosticBack"
        />

        <!-- Step 1: Prepare -->
        <div v-if="wizard.step.value === 'prepare'" class="lan-wizard__panel">
          <div class="lan-wizard__kv-list">
            <div class="lan-wizard__kv">
              <span>{{ t('lan-wizard.local-device') }}</span>
              <strong>{{ wizard.hostCredentials.value.name || 'Rayload' }}</strong>
            </div>
            <div class="lan-wizard__kv">
              <span>{{ t('lan-wizard.local-port') }}</span>
              <code>{{ wizard.hostCredentials.value.port ?? 6767 }}</code>
            </div>
            <div class="lan-wizard__kv">
              <span>{{ t('lan-wizard.local-credentials') }}</span>
              <NTag
                size="small"
                :bordered="false"
                :type="wizard.hostCredentials.value.configured ? 'success' : 'warning'"
              >
                {{
                  wizard.hostCredentials.value.configured
                    ? t('lan-devices.host-ready')
                    : t('lan-wizard.credentials-missing')
                }}
              </NTag>
            </div>
            <div v-if="wizard.localNetworkStatus.value !== 'unavailable'" class="lan-wizard__kv">
              <span>{{ t('lan-wizard.local-permission') }}</span>
              <NTag
                size="small"
                :bordered="false"
                :type="wizard.localNetworkStatus.value === 'granted' ? 'success' : 'error'"
              >
                {{
                  wizard.localNetworkStatus.value === 'granted'
                    ? t('lan-wizard.permission-granted')
                    : t('lan-wizard.permission-denied')
                }}
              </NTag>
            </div>
          </div>

          <div v-if="!wizard.hostCredentials.value.configured" class="lan-wizard__callout">
            <p>{{ t('lan-wizard.credentials-missing-hint') }}</p>
            <NButton size="small" @click="wizard.goToHostCredentials()">
              {{ t('lan-wizard.go-configure') }}
            </NButton>
          </div>
        </div>

        <!-- Step 2: Method -->
        <div v-else-if="wizard.step.value === 'method'" class="lan-wizard__panel">
          <div class="lan-wizard__tabs" role="tablist">
            <button
              type="button"
              role="tab"
              class="lan-wizard__tab"
              :class="{ active: wizard.method.value === 'scan' }"
              :aria-selected="wizard.method.value === 'scan'"
              @click="wizard.setMethod('scan')"
            >
              <NIcon :size="15"><WifiOutline /></NIcon>
              {{ t('lan-devices.scan-network') }}
            </button>
            <button
              type="button"
              role="tab"
              class="lan-wizard__tab"
              :class="{ active: wizard.method.value === 'qr' }"
              :aria-selected="wizard.method.value === 'qr'"
              @click="wizard.setMethod('qr')"
            >
              <NIcon :size="15"><ScanOutline /></NIcon>
              {{ t('lan-devices.scan-button') }}
            </button>
            <button
              type="button"
              role="tab"
              class="lan-wizard__tab"
              :class="{ active: wizard.method.value === 'manual' }"
              :aria-selected="wizard.method.value === 'manual'"
              @click="wizard.setMethod('manual')"
            >
              <NIcon :size="15"><LinkOutline /></NIcon>
              {{ t('lan-wizard.method-manual') }}
            </button>
          </div>

          <div v-if="wizard.method.value === 'scan'" class="lan-wizard__method-body">
            <div class="lan-wizard__scan-bar">
              <span class="lan-wizard__hint">{{ t('lan-wizard.scan-hint') }}</span>
              <NButton size="small" :loading="wizard.scanning.value" @click="wizard.scanNetwork()">
                <template #icon
                  ><NIcon><RefreshOutline /></NIcon
                ></template>
                {{ t('lan-wizard.rescan') }}
              </NButton>
            </div>
            <div
              v-if="wizard.scanning.value && wizard.combinedCandidates.value.length === 0"
              class="lan-wizard__center"
            >
              <NSpin size="small" />
              <span>{{ t('lan-wizard.scanning') }}</span>
            </div>
            <div v-else-if="wizard.combinedCandidates.value.length === 0" class="lan-wizard__empty">
              {{ t('lan-devices.scan-empty') }}
            </div>
            <div v-else class="lan-wizard__candidates">
              <button
                v-for="item in wizard.combinedCandidates.value"
                :key="item.address"
                type="button"
                class="lan-wizard__candidate"
                :disabled="wizard.probing.value"
                @click="wizard.selectScanTarget(item)"
              >
                <span class="lan-wizard__candidate-main">
                  <strong>{{ item.name }}</strong>
                  <code>{{ item.address }}</code>
                </span>
                <span class="lan-wizard__candidate-meta">
                  <code>{{ deviceArchLabel(item.arch) || '—' }}</code>
                </span>
              </button>
            </div>
          </div>

          <div v-else-if="wizard.method.value === 'qr'" class="lan-wizard__method-body">
            <p class="lan-wizard__hint">{{ t('lan-wizard.qr-method-hint') }}</p>
            <NButton type="primary" @click="wizard.setQrScannerVisible(true)">
              <template #icon
                ><NIcon><ScanOutline /></NIcon
              ></template>
              {{ t('lan-devices.scan-button') }}
            </NButton>
          </div>

          <div v-else class="lan-wizard__method-body">
            <p class="lan-wizard__hint">{{ t('lan-wizard.manual-hint') }}</p>
            <NInput
              :value="wizard.manualAddress.value"
              :placeholder="t('lan-devices.address')"
              @update:value="wizard.setManualAddress"
              @keyup.enter="wizard.submitManualAddress()"
            />
          </div>
        </div>

        <!-- Step 3: Verify -->
        <div v-else-if="wizard.step.value === 'verify' && wizard.target.value" class="lan-wizard__panel">
          <div class="lan-wizard__peer-card">
            <div class="lan-wizard__peer-head">
              <NIcon :size="18"><ShieldCheckmarkOutline /></NIcon>
              <strong>{{ wizard.target.value.name }}</strong>
              <NTag v-if="wizard.target.value.arch" size="small" :bordered="false">
                {{ deviceArchLabel(wizard.target.value.arch) }}
              </NTag>
            </div>
            <code class="lan-wizard__peer-address">{{ wizard.target.value.address }}</code>
            <div class="lan-wizard__fingerprint">
              <span>{{ t('lan-wizard.peer-fingerprint') }}</span>
              <code>{{ wizard.target.value.fingerprint || '—' }}</code>
            </div>
          </div>

          <div class="lan-wizard__fields">
            <NInput
              :value="wizard.username.value"
              :placeholder="t('lan-devices.username')"
              @update:value="wizard.setUsername"
            />
            <NInput
              :value="wizard.password.value"
              type="password"
              show-password-on="click"
              :placeholder="t('lan-devices.password')"
              @update:value="wizard.setPassword"
              @keyup.enter="wizard.startPairing()"
            />
          </div>
        </div>

        <!-- Step 4: Wait -->
        <div v-else-if="wizard.step.value === 'wait'" class="lan-wizard__panel lan-wizard__panel--center">
          <template v-if="!wizard.diagnostic.value">
            <NSpin size="medium" />
            <strong class="lan-wizard__wait-title">
              {{ t('lan-wizard.wait-prompt', { name: wizard.target.value?.name || '' }) }}
            </strong>
            <p class="lan-wizard__hint">
              {{ t('lan-wizard.wait-countdown', { seconds: wizard.remainingSecs.value }) }}
            </p>
          </template>
        </div>

        <!-- Step 5: Finish -->
        <div v-else-if="wizard.step.value === 'finish' && wizard.pairResult.value" class="lan-wizard__panel">
          <div class="lan-wizard__success">
            <NIcon :size="24"><CheckmarkCircleOutline /></NIcon>
            <strong>{{ t('lan-devices.paired', { name: wizard.pairResult.value.name }) }}</strong>
          </div>
          <div class="lan-wizard__fields">
            <NInput
              :value="wizard.finishName.value"
              :placeholder="t('lan-devices.rename-placeholder')"
              @update:value="wizard.setFinishName"
            />
            <NInput
              :value="wizard.finishNote.value"
              :maxlength="120"
              :placeholder="t('lan-devices.note-placeholder')"
              @update:value="wizard.setFinishNote"
            />
            <div class="lan-wizard__color-row">
              <span>{{ t('lan-devices.choose-color') }}</span>
              <NColorPicker
                :value="wizard.finishColor.value"
                :show-alpha="false"
                :modes="['hex']"
                @update:value="wizard.setFinishColor"
              />
            </div>
          </div>

          <div class="lan-wizard__test-box">
            <button type="button" class="lan-wizard__test-toggle" @click="wizard.toggleTestTask()">
              <span>{{ t('lan-wizard.test-task-toggle') }}</span>
              <NIcon :size="16" :class="{ rotated: wizard.testTaskExpanded.value }">
                <ChevronDownOutline />
              </NIcon>
            </button>
            <div v-if="wizard.testTaskExpanded.value" class="lan-wizard__test-body">
              <NInput
                :value="wizard.testTaskUrl.value"
                :placeholder="t('lan-wizard.test-task-placeholder')"
                @update:value="wizard.setTestTaskUrl"
              />
              <div class="lan-wizard__test-actions">
                <NButton
                  size="small"
                  :loading="wizard.sendingTestTask.value"
                  :disabled="!wizard.testTaskUrl.value.trim()"
                  @click="wizard.sendTestTask()"
                >
                  <template #icon
                    ><NIcon><SendOutline /></NIcon
                  ></template>
                  {{ t('lan-wizard.test-task-send') }}
                </NButton>
                <span v-if="wizard.testTaskSent.value" class="lan-wizard__test-ok">
                  {{ t('lan-wizard.test-task-sent') }}
                </span>
                <span v-else-if="wizard.testTaskError.value" class="lan-wizard__test-err">
                  {{ wizard.testTaskError.value }}
                </span>
              </div>
            </div>
          </div>
        </div>
      </div>

      <footer class="lan-wizard__footer">
        <NButton v-if="wizard.step.value === 'method' || wizard.step.value === 'verify'" @click="wizard.goBack()">
          {{ t('lan-wizard.back') }}
        </NButton>
        <NButton v-else-if="wizard.step.value === 'wait'" @click="wizard.cancelWaiting()">
          {{ t('app.cancel') }}
        </NButton>
        <span class="lan-wizard__spacer" />
        <NButton v-if="wizard.step.value !== 'finish'" @click="wizard.close()">
          {{ t('app.close') }}
        </NButton>

        <NButton
          v-if="wizard.step.value === 'prepare'"
          type="primary"
          :disabled="wizard.localNetworkStatus.value === 'denied'"
          @click="wizard.goToMethod()"
        >
          {{ t('lan-wizard.next') }}
        </NButton>
        <NButton
          v-else-if="wizard.step.value === 'method' && wizard.method.value === 'manual'"
          type="primary"
          :loading="wizard.probing.value"
          :disabled="!wizard.manualAddress.value.trim()"
          @click="wizard.submitManualAddress()"
        >
          {{ t('lan-wizard.next') }}
        </NButton>
        <NButton
          v-else-if="wizard.step.value === 'verify'"
          type="primary"
          :loading="wizard.startingPair.value"
          :disabled="!wizard.username.value.trim() || !wizard.password.value"
          @click="wizard.startPairing()"
        >
          {{ t('lan-devices.pair') }}
        </NButton>
        <NButton
          v-else-if="wizard.step.value === 'finish'"
          type="primary"
          :loading="wizard.savingFinish.value"
          @click="wizard.completeWizard()"
        >
          {{ t('lan-wizard.done') }}
        </NButton>
      </footer>

      <QrScanner
        :show="wizard.showQrScanner.value"
        @close="wizard.setQrScannerVisible(false)"
        @result="wizard.handleQrResult"
      />
    </div>
  </NModal>
</template>

<style scoped>
.lan-wizard {
  display: grid;
  gap: 14px;
  width: min(520px, calc(100vw - 24px));
  max-height: calc(100dvh - 32px);
  padding: 18px;
  overflow-y: auto;
  background: var(--m3-surface-container-high);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--radius-xl);
}
.lan-wizard__header {
  display: flex;
  align-items: start;
  justify-content: space-between;
  gap: 12px;
}
.lan-wizard__header h3 {
  margin: 0 0 2px;
  font-size: 17px;
}
.lan-wizard__header p {
  margin: 0;
  font-size: 12px;
  color: var(--m3-on-surface-variant);
}
.lan-wizard__steps {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 6px;
  padding: 0;
  margin: 0;
  list-style: none;
}
.lan-wizard__step {
  display: grid;
  justify-items: center;
  gap: 4px;
  font-size: 11px;
  color: var(--m3-on-surface-variant);
}
.lan-wizard__step-dot {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  border-radius: 999px;
  font-weight: 600;
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
}
.lan-wizard__step.active .lan-wizard__step-dot {
  color: var(--m3-on-primary, #fff);
  background: var(--m3-primary);
  border-color: var(--m3-primary);
}
.lan-wizard__step.done .lan-wizard__step-dot {
  color: var(--m3-primary);
  border-color: var(--m3-primary);
}
.lan-wizard__step-label {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.lan-wizard__body {
  display: grid;
  gap: 12px;
}
.lan-wizard__panel {
  display: grid;
  gap: 12px;
}
.lan-wizard__panel--center {
  justify-items: center;
  padding: 20px 8px;
  text-align: center;
}
.lan-wizard__kv-list {
  display: grid;
  gap: 8px;
  padding: 12px;
  border-radius: var(--radius-md);
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
}
.lan-wizard__kv {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  font-size: 13px;
}
.lan-wizard__kv span {
  color: var(--m3-on-surface-variant);
}
.lan-wizard__callout {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
}
.lan-wizard__callout p {
  margin: 0;
  font-size: 12px;
  color: var(--m3-on-surface-variant);
}
.lan-wizard__tabs {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 6px;
}
.lan-wizard__tab {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  min-height: 40px;
  padding: 0 10px;
  font: inherit;
  font-size: 12px;
  color: var(--m3-on-surface-variant);
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--radius-md);
  cursor: pointer;
}
.lan-wizard__tab.active {
  color: var(--m3-primary);
  border-color: var(--m3-primary);
  background: color-mix(in srgb, var(--m3-primary) 10%, var(--m3-surface-container));
}
.lan-wizard__method-body {
  display: grid;
  gap: 10px;
}
.lan-wizard__scan-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.lan-wizard__hint {
  margin: 0;
  font-size: 12px;
  color: var(--m3-on-surface-variant);
}
.lan-wizard__center {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 20px 0;
  font-size: 13px;
  color: var(--m3-on-surface-variant);
}
.lan-wizard__empty {
  padding: 18px 12px;
  text-align: center;
  font-size: 13px;
  color: var(--m3-on-surface-variant);
  background: var(--m3-surface-container);
  border-radius: var(--radius-md);
}
.lan-wizard__candidates {
  display: grid;
  gap: 8px;
  max-height: 240px;
  overflow-y: auto;
}
.lan-wizard__candidate {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  min-height: 48px;
  padding: 10px 12px;
  font: inherit;
  text-align: left;
  color: inherit;
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--radius-md);
  cursor: pointer;
}
.lan-wizard__candidate:hover {
  border-color: var(--m3-primary);
}
.lan-wizard__candidate-main {
  display: grid;
  gap: 2px;
  min-width: 0;
}
.lan-wizard__candidate-main code {
  font-size: 12px;
  color: var(--m3-on-surface-variant);
}
.lan-wizard__peer-card {
  display: grid;
  gap: 8px;
  padding: 12px;
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--radius-md);
}
.lan-wizard__peer-head {
  display: flex;
  align-items: center;
  gap: 8px;
}
.lan-wizard__peer-address {
  font-size: 12px;
  color: var(--m3-on-surface-variant);
}
.lan-wizard__fingerprint {
  display: grid;
  gap: 4px;
  font-size: 12px;
}
.lan-wizard__fingerprint span {
  color: var(--m3-on-surface-variant);
}
.lan-wizard__fingerprint code {
  padding: 8px 10px;
  overflow-wrap: anywhere;
  background: var(--m3-surface-container-low);
  border-radius: var(--radius-sm);
}
.lan-wizard__fields {
  display: grid;
  gap: 10px;
}
.lan-wizard__wait-title {
  font-size: 15px;
}
.lan-wizard__success {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--m3-success, #22c55e);
}
.lan-wizard__color-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  font-size: 13px;
}
.lan-wizard__test-box {
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--radius-md);
  background: var(--m3-surface-container);
}
.lan-wizard__test-toggle {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  min-height: 44px;
  padding: 0 12px;
  font: inherit;
  font-size: 13px;
  color: inherit;
  background: transparent;
  border: 0;
  cursor: pointer;
}
.lan-wizard__test-toggle .rotated {
  transform: rotate(180deg);
}
.lan-wizard__test-body {
  display: grid;
  gap: 8px;
  padding: 0 12px 12px;
}
.lan-wizard__test-actions {
  display: flex;
  align-items: center;
  gap: 10px;
}
.lan-wizard__test-ok {
  font-size: 12px;
  color: var(--m3-success, #22c55e);
}
.lan-wizard__test-err {
  font-size: 12px;
  color: var(--m3-error);
}
.lan-wizard__footer {
  display: flex;
  align-items: center;
  gap: 8px;
  padding-top: 4px;
}
.lan-wizard__spacer {
  flex: 1;
}
</style>
