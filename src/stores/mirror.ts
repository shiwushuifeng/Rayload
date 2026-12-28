/** @fileoverview Pinia store for mirror acceleration rules, official mirror patch, and live probing. */
import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'

export type MirrorRewriteMode = 'prefix' | 'replace-host' | 'template'

export interface MirrorEndpoint {
  id: string
  name: string
  mode: MirrorRewriteMode
  template: string
  host: string
  enabled: boolean
}

export interface MirrorRule {
  id: string
  name: string
  category: string
  matchPattern: string
  enabled: boolean
  mirrors: MirrorEndpoint[]
}

export interface MirrorConfig {
  enabled: boolean
  autoFallbackOnError: boolean
  userRules: MirrorRule[]
}

export interface MirrorConfigSnapshot {
  config: MirrorConfig
  pluginRules: MirrorRule[]
  officialPatchInstalled: boolean
  officialPatchVersion: string | null
}

export interface MirrorMatchCandidate {
  ruleId: string
  ruleName: string
  category: string
  mirrorId: string
  mirrorName: string
  source: 'user' | 'plugin' | string
  rewrittenUrl: string
}

export interface MirrorProbeResult {
  ruleId: string
  mirrorId: string
  mirrorName: string
  source: 'user' | 'plugin' | string
  candidateUrl: string
  ok: boolean
  statusCode: number
  latencyMs: number
  error: string | null
}

export const useMirrorStore = defineStore('mirror', () => {
  const config = ref<MirrorConfig>({
    enabled: true,
    autoFallbackOnError: false,
    userRules: [],
  })
  const pluginRules = ref<MirrorRule[]>([])
  const officialPatchInstalled = ref(false)
  const officialPatchVersion = ref<string | null>(null)
  const loading = ref(false)

  const hasAnyRules = computed(() => config.value.userRules.length > 0 || pluginRules.value.length > 0)

  function applySnapshot(snapshot: MirrorConfigSnapshot): MirrorConfigSnapshot {
    config.value = snapshot.config
    pluginRules.value = snapshot.pluginRules
    officialPatchInstalled.value = snapshot.officialPatchInstalled
    officialPatchVersion.value = snapshot.officialPatchVersion
    return snapshot
  }

  async function loadConfig(): Promise<MirrorConfigSnapshot> {
    loading.value = true
    try {
      const snapshot = await invoke<MirrorConfigSnapshot>('mirror_get_config')
      return applySnapshot(snapshot)
    } finally {
      loading.value = false
    }
  }

  async function saveConfig(next: MirrorConfig): Promise<MirrorConfigSnapshot> {
    const snapshot = await invoke<MirrorConfigSnapshot>('mirror_save_config', { config: next })
    return applySnapshot(snapshot)
  }

  async function installOfficialPatch(): Promise<MirrorConfigSnapshot> {
    const snapshot = await invoke<MirrorConfigSnapshot>('mirror_install_official_patch')
    return applySnapshot(snapshot)
  }

  async function matchUrl(url: string): Promise<MirrorMatchCandidate[]> {
    const trimmed = url.trim()
    if (!trimmed) return []
    return invoke<MirrorMatchCandidate[]>('mirror_match_url', { url: trimmed })
  }

  async function probeUrl(url: string): Promise<MirrorProbeResult[]> {
    const trimmed = url.trim()
    if (!trimmed) return []
    return invoke<MirrorProbeResult[]>('mirror_probe_url', { url: trimmed })
  }

  async function probeAndPickBest(url: string): Promise<MirrorProbeResult | null> {
    const results = await probeUrl(url)
    return results.find((r) => r.ok) ?? null
  }

  return {
    config,
    pluginRules,
    officialPatchInstalled,
    officialPatchVersion,
    loading,
    hasAnyRules,
    loadConfig,
    saveConfig,
    installOfficialPatch,
    matchUrl,
    probeUrl,
    probeAndPickBest,
  }
})
