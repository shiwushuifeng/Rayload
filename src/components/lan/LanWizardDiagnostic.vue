<script setup lang="ts">
/** @fileoverview Actionable diagnostic banner for LAN connection wizard failures. */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { NButton, NIcon } from 'naive-ui'
import {
  AlertCircleOutline,
  KeyOutline,
  RefreshOutline,
  SettingsOutline,
  ShieldOutline,
  TimeOutline,
  WifiOutline,
} from '@vicons/ionicons5'
import type { LanDiagnosticCode } from '@/stores/lan'

const props = defineProps<{
  code: LanDiagnosticCode
  showSettings?: boolean
}>()

const emit = defineEmits<{
  retry: []
  requestPermission: []
  openSettings: []
  back: []
}>()

const { t } = useI18n()

const copy = computed(() => {
  switch (props.code) {
    case 'ok':
      return {
        title: t('lan-diagnostic.ok-title'),
        advice: t('lan-diagnostic.ok-advice'),
        tone: 'success' as const,
        icon: WifiOutline,
        action: 'none' as const,
      }
    case 'invalid-address':
      return {
        title: t('lan-diagnostic.invalid-address-title'),
        advice: t('lan-diagnostic.invalid-address-advice'),
        tone: 'warning' as const,
        icon: AlertCircleOutline,
        action: 'back' as const,
      }
    case 'permission-denied':
      return {
        title: t('lan-diagnostic.permission-denied-title'),
        advice: t('lan-diagnostic.permission-denied-advice'),
        tone: 'error' as const,
        icon: ShieldOutline,
        action: 'permission' as const,
      }
    case 'subnet-mismatch':
      return {
        title: t('lan-diagnostic.subnet-mismatch-title'),
        advice: t('lan-diagnostic.subnet-mismatch-advice'),
        tone: 'warning' as const,
        icon: WifiOutline,
        action: 'retry' as const,
      }
    case 'port-unreachable':
      return {
        title: t('lan-diagnostic.port-unreachable-title'),
        advice: t('lan-diagnostic.port-unreachable-advice'),
        tone: 'error' as const,
        icon: WifiOutline,
        action: 'retry' as const,
      }
    case 'service-unreachable':
      return {
        title: t('lan-diagnostic.service-unreachable-title'),
        advice: t('lan-diagnostic.service-unreachable-advice'),
        tone: 'error' as const,
        icon: WifiOutline,
        action: 'retry' as const,
      }
    case 'service-not-configured':
      return {
        title: t('lan-diagnostic.service-not-configured-title'),
        advice: t('lan-diagnostic.service-not-configured-advice'),
        tone: 'warning' as const,
        icon: KeyOutline,
        action: 'retry' as const,
      }
    case 'invalid-credentials':
      return {
        title: t('lan-diagnostic.invalid-credentials-title'),
        advice: t('lan-diagnostic.invalid-credentials-advice'),
        tone: 'error' as const,
        icon: KeyOutline,
        action: 'back' as const,
      }
    case 'fingerprint-mismatch':
      return {
        title: t('lan-diagnostic.fingerprint-mismatch-title'),
        advice: t('lan-diagnostic.fingerprint-mismatch-advice'),
        tone: 'error' as const,
        icon: ShieldOutline,
        action: 'back' as const,
      }
    case 'rejected':
      return {
        title: t('lan-diagnostic.rejected-title'),
        advice: t('lan-diagnostic.rejected-advice'),
        tone: 'warning' as const,
        icon: AlertCircleOutline,
        action: 'retry' as const,
      }
    case 'timed-out':
      return {
        title: t('lan-diagnostic.timed-out-title'),
        advice: t('lan-diagnostic.timed-out-advice'),
        tone: 'warning' as const,
        icon: TimeOutline,
        action: 'retry' as const,
      }
    case 'cancelled':
    default:
      return {
        title: t('lan-diagnostic.cancelled-title'),
        advice: t('lan-diagnostic.cancelled-advice'),
        tone: 'warning' as const,
        icon: AlertCircleOutline,
        action: 'retry' as const,
      }
  }
})
</script>

<template>
  <div class="lan-diagnostic" :class="`lan-diagnostic--${copy.tone}`" role="status">
    <div class="lan-diagnostic__icon">
      <NIcon :size="20"><component :is="copy.icon" /></NIcon>
    </div>
    <div class="lan-diagnostic__body">
      <strong>{{ copy.title }}</strong>
      <p>{{ copy.advice }}</p>
      <div v-if="copy.action !== 'none'" class="lan-diagnostic__actions">
        <template v-if="copy.action === 'permission'">
          <NButton size="small" type="primary" @click="emit('requestPermission')">
            {{ t('lan-wizard.grant-permission') }}
          </NButton>
          <NButton v-if="showSettings" size="small" @click="emit('openSettings')">
            <template #icon
              ><NIcon><SettingsOutline /></NIcon
            ></template>
            {{ t('lan-wizard.open-settings') }}
          </NButton>
        </template>
        <NButton v-else-if="copy.action === 'retry'" size="small" type="primary" @click="emit('retry')">
          <template #icon
            ><NIcon><RefreshOutline /></NIcon
          ></template>
          {{ t('lan-wizard.retry') }}
        </NButton>
        <NButton v-else-if="copy.action === 'back'" size="small" @click="emit('back')">
          {{ t('lan-wizard.back-edit') }}
        </NButton>
      </div>
    </div>
  </div>
</template>

<style scoped>
.lan-diagnostic {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 10px;
  align-items: start;
  padding: 12px;
  border-radius: var(--radius-md);
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-container-low);
}
.lan-diagnostic--error {
  border-color: color-mix(in srgb, var(--m3-error) 50%, var(--m3-outline-variant));
  background: color-mix(in srgb, var(--m3-error) 8%, var(--m3-surface-container-low));
}
.lan-diagnostic--warning {
  border-color: color-mix(in srgb, var(--m3-warning, #f59e0b) 50%, var(--m3-outline-variant));
  background: color-mix(in srgb, var(--m3-warning, #f59e0b) 8%, var(--m3-surface-container-low));
}
.lan-diagnostic--success {
  border-color: color-mix(in srgb, var(--m3-success, #22c55e) 50%, var(--m3-outline-variant));
}
.lan-diagnostic__icon {
  display: grid;
  place-items: center;
  width: 32px;
  height: 32px;
  border-radius: 10px;
  background: var(--m3-surface-container-high);
  color: var(--m3-on-surface);
}
.lan-diagnostic--error .lan-diagnostic__icon {
  color: var(--m3-error);
}
.lan-diagnostic__body {
  display: grid;
  gap: 4px;
  min-width: 0;
}
.lan-diagnostic__body strong {
  font-size: 13px;
}
.lan-diagnostic__body p {
  margin: 0;
  font-size: 12px;
  color: var(--m3-on-surface-variant);
  line-height: 1.45;
}
.lan-diagnostic__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 6px;
}
</style>
