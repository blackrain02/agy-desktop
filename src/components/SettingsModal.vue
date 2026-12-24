<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import {
  X,
  Settings,
  Languages,
  Terminal,
  Info,
  SlidersHorizontal,
  LogIn,
  LogOut,
  RefreshCw,
  Play,
  LoaderCircle,
  ShieldAlert,
  Download,
} from 'lucide-vue-next'
import type { Config, ModelInfo } from '../lib/types'
import { api } from '../lib/api'
import {
  activeProject,
  availableModels,
  config,
  logout,
  openLogin,
  patchConfig,
  refreshStatus,
  settingsOpen,
  status,
  toast,
} from '../lib/store'
import { t, modeLabel, thoughtLabel, lang } from '../lib/i18n'
import logoUrl from '../assets/antigravity-logo.svg'
import Dropdown from './Dropdown.vue'

type Tab = 'general' | 'persian' | 'defaults' | 'agy' | 'about'
const tab = ref<Tab>('general')
const form = ref<Config | null>(null)
const defaultRules = ref('')
const agents = ref<string[]>([])
const agentsLoading = ref(false)
const usageText = ref('')
const usageLoading = ref(false)
const updateBusy = ref(false)
const updateOutput = ref('')
const cmd = ref('usage')
const cmdOut = ref('')
const cmdErr = ref('')
const cmdCode = ref<number | null>(null)
const cmdRunning = ref(false)

const tabs = computed(() => [
  { id: 'general' as Tab, label: t('tabGeneral'), icon: Settings },
  { id: 'persian' as Tab, label: t('tabPersian'), icon: Languages },
  { id: 'defaults' as Tab, label: t('tabDefaults'), icon: SlidersHorizontal },
  { id: 'agy' as Tab, label: t('tabAgy'), icon: Terminal },
  { id: 'about' as Tab, label: t('tabAbout'), icon: Info },
])

const modelOptions = computed<ModelInfo[]>(() => {
  const list = availableModels.value.length ? availableModels.value : []
  const cur = form.value?.defaultModel
  if (cur && !list.some((m) => m.modelId === cur)) {
    return [...list, { modelId: cur, name: cur }]
  }
  return list
})

watch(settingsOpen, (open) => {
  if (!open) return
  tab.value = 'general'
  form.value = config.value ? (JSON.parse(JSON.stringify(config.value)) as Config) : null
  void loadDefaults()
  void loadAgents()
  cmd.value = 'usage'
  void runCmd()
  void loadUsage()
})

async function loadDefaults() {
  try {
    const res = await api.get('/api/defaults')
    defaultRules.value = res.persianRules || ''
  } catch {
    /* ignore */
  }
}

async function loadAgents() {
  agentsLoading.value = true
  try {
    const res = await api.get(`/api/agents?cwd=${encodeURIComponent(activeProject.value)}`)
    const text = `${res.stdout || ''}\n${res.stderr || ''}`
    agents.value = text
      .split('\n')
      .map((l: string) => l.trim())
      .filter((l: string) => l && !l.startsWith('Error') && !l.startsWith('Fetching'))
  } catch {
    agents.value = []
  } finally {
    agentsLoading.value = false
  }
}

async function loadUsage() {
  usageLoading.value = true
  try {
    const res = await api.get('/api/usage')
    usageText.value = [res.stdout, res.stderr].filter(Boolean).join('\n').trim() || t('unknown')
  } catch (e: any) {
    usageText.value = e?.message || String(e)
  } finally {
    usageLoading.value = false
  }
}

function splitArgs(input: string): string[] {
  const out: string[] = []
  let cur = ''
  let quote: string | null = null
  let has = false
  for (let i = 0; i < input.length; i++) {
    const ch = input[i]
    if (quote) {
      if (ch === quote) quote = null
      else cur += ch
      continue
    }
    if (ch === '"' || ch === "'") {
      quote = ch
      has = true
      continue
    }
    if (/\s/.test(ch)) {
      if (cur || has) {
        out.push(cur)
        cur = ''
        has = false
      }
      continue
    }
    cur += ch
  }
  if (cur || has) out.push(cur)
  return out
}

async function runCmd(preset?: string) {
  if (preset !== undefined) cmd.value = preset
  const args = splitArgs(cmd.value.trim())
  if (!args.length) return
  cmdRunning.value = true
  try {
    const res = await api.post('/api/cli', { args, cwd: activeProject.value })
    cmdCode.value = res.code ?? null
    cmdOut.value = res.stdout || ''
    cmdErr.value = res.stderr || ''
  } catch (e: any) {
    cmdCode.value = -1
    cmdOut.value = ''
    cmdErr.value = e?.message || String(e)
  } finally {
    cmdRunning.value = false
  }
}

const quickCommands = [
  'usage',
  'models',
  'mcp list',
  'plugin list',
  'agents',
  'conversations list',
  '--version',
]

async function save() {
  const f = form.value
  if (!f) return
  const res = await patchConfig(f)
  if (res) {
    toast(t('saved'), 'success')
    settingsOpen.value = false
  }
}

function resetRules() {
  if (form.value && defaultRules.value) form.value.persianRules = defaultRules.value
}

async function updateAgyNow() {
  if (updateBusy.value) return
  updateBusy.value = true
  updateOutput.value = ''
  try {
    const res = await api.post('/api/agy/update', {})
    const code = res.code ?? -1
    const out = [res.stdout, res.stderr]
      .filter((s: any) => s && String(s).trim())
      .join('\n')
      .trim()
    updateOutput.value = out || (code === 0 ? t('agyUpdated') : t('agyUpdateFailed'))
    if (code === 0) {
      toast(t('agyUpdated'), 'success')
      await refreshStatus()
    } else {
      toast(t('agyUpdateFailed'), 'error')
    }
  } catch (e: any) {
    updateOutput.value = e?.message || String(e)
    toast(e?.message || String(e), 'error')
  } finally {
    updateBusy.value = false
  }
}

async function doLogout() {
  await logout()
  await refreshStatus()
}
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="settingsOpen"
        class="fixed inset-0 z-[60] flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
        @mousedown.self="settingsOpen = false"
      >
        <div
          class="flex h-[660px] max-h-[92vh] w-full max-w-4xl flex-col overflow-hidden rounded-2xl border border-border bg-panel shadow-[var(--shadow)]"
        >
          <div class="flex items-center justify-between border-b border-border/70 px-5 py-4">
            <div class="flex items-center gap-2.5">
              <div class="flex h-8 w-8 items-center justify-center rounded-xl bg-accent-soft text-accent">
                <Settings class="h-4 w-4" />
              </div>
              <span class="text-sm font-bold">{{ t('settingsTitle') }}</span>
            </div>
            <button
              type="button"
              class="rounded-lg p-1.5 text-muted hover:bg-panel2 hover:text-text"
              @click="settingsOpen = false"
            >
              <X class="h-4 w-4" />
            </button>
          </div>

          <div class="flex min-h-0 flex-1">
            <!-- tabs -->
            <div class="flex w-44 shrink-0 flex-col gap-1 border-e border-border/70 p-2.5">
              <button
                v-for="tb in tabs"
                :key="tb.id"
                type="button"
                class="flex items-center gap-2 rounded-lg px-3 py-2 text-start text-xs transition-colors"
                :class="
                  tab === tb.id
                    ? 'bg-accent-soft font-semibold text-accent'
                    : 'text-text/85 hover:bg-panel2'
                "
                @click="tab = tb.id"
              >
                <component :is="tb.icon" class="h-3.5 w-3.5 shrink-0" />
                {{ tb.label }}
              </button>
            </div>

            <!-- content -->
            <div class="min-w-0 flex-1 overflow-y-auto p-5">
              <template v-if="form">
                <!-- GENERAL -->
                <div v-if="tab === 'general'" class="max-w-xl">
                  <div class="mb-5 grid grid-cols-2 gap-4">
                    <div>
                      <label class="mb-1.5 block text-xs font-medium">{{ t('languageLabel') }}</label>
                      <select
                        v-model="form.language"
                        class="w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                      >
                        <option value="fa">فارسی</option>
                        <option value="en">English</option>
                      </select>
                    </div>
                    <div>
                      <label class="mb-1.5 block text-xs font-medium">{{ t('themeLabel') }}</label>
                      <select
                        v-model="form.theme"
                        class="w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                      >
                        <option value="dark">{{ t('themeDark') }}</option>
                        <option value="light">{{ t('themeLight') }}</option>
                      </select>
                    </div>
                  </div>
                  <div class="mb-5">
                    <label class="mb-1.5 block text-xs font-medium">
                      {{ t('fontSizeLabel') }}: {{ form.fontSize }}px
                    </label>
                    <input
                      v-model.number="form.fontSize"
                      type="range"
                      min="11"
                      max="24"
                      step="1"
                      class="w-full accent-[var(--accent)]"
                    />
                  </div>
                  <label class="mb-5 flex cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-panel2/40 p-3">
                    <input v-model="form.soundEnabled" type="checkbox" class="mt-1 accent-[var(--accent)]" />
                    <span>
                      <span class="block text-xs font-medium">{{ t('soundEnabled') }}</span>
                      <span class="mt-0.5 block text-[11px] leading-5 text-muted">{{ t('soundEnabledHint') }}</span>
                    </span>
                  </label>
                  <div class="mb-5">
                    <label class="mb-1.5 block text-xs font-medium">{{ t('voiceLanguageLabel') }}</label>
                    <select
                      v-model="form.voiceLanguage"
                      class="w-full max-w-xs rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                    >
                      <option value="fa">فارسی</option>
                      <option value="en">English</option>
                    </select>
                    <p class="mt-1.5 text-[11px] leading-5 text-muted">{{ t('voiceLanguageHint') }}</p>
                  </div>
                  <div class="mb-5">
                    <label class="mb-1.5 block text-xs font-medium">{{ t('wslDistroLabel') }}</label>
                    <input
                      v-model="form.wslDistro"
                      dir="ltr"
                      class="mono w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                      placeholder="auto"
                    />
                    <p class="mt-1.5 text-[11px] leading-5 text-muted">{{ t('wslDistroHint') }}</p>
                  </div>
                  <div class="mb-5">
                    <label class="mb-1.5 block text-xs font-medium">{{ t('agyBinLabel') }}</label>
                    <input
                      v-model="form.agyBin"
                      dir="ltr"
                      class="mono w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                      placeholder="/home/.../.local/bin/agy"
                    />
                    <p class="mt-1.5 text-[11px] leading-5 text-muted">{{ t('agyBinHint') }}</p>
                  </div>
                  <div class="mb-5">
                    <label class="mb-1.5 block text-xs font-medium">{{ t('agySwitchBinLabel') }}</label>
                    <input
                      v-model="form.agySwitchBin"
                      dir="ltr"
                      class="mono w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                      placeholder="$HOME/bin/agy-switch"
                    />
                    <p class="mt-1.5 text-[11px] leading-5 text-muted">{{ t('agySwitchBinHint') }}</p>
                  </div>
                </div>

                <!-- PERSIAN -->
                <div v-if="tab === 'persian'" class="flex h-full max-w-2xl flex-col">
                  <label class="mb-3 flex cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-panel2/40 p-3">
                    <input v-model="form.persianRulesEnabled" type="checkbox" class="mt-1 accent-[var(--accent)]" />
                    <span>
                      <span class="block text-xs font-medium">{{ t('persianRulesEnabled') }}</span>
                      <span class="mt-0.5 block text-[11px] leading-5 text-muted">{{ t('persianRulesHint') }}</span>
                    </span>
                  </label>
                  <label class="mb-3 flex cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-panel2/40 p-3">
                    <input v-model="form.normalizePersian" type="checkbox" class="mt-1 accent-[var(--accent)]" />
                    <span>
                      <span class="block text-xs font-medium">{{ t('normalizePersian') }}</span>
                      <span class="mt-0.5 block text-[11px] leading-5 text-muted">{{ t('normalizePersianHint') }}</span>
                    </span>
                  </label>
                  <div class="mb-2 flex items-center justify-between">
                    <label class="text-xs font-medium">{{ t('persianRulesLabel') }}</label>
                    <button
                      type="button"
                      class="rounded-lg border border-border bg-panel2 px-2.5 py-1 text-[11px] text-muted hover:text-text"
                      @click="resetRules()"
                    >
                      {{ t('resetRules') }}
                    </button>
                  </div>
                  <textarea
                    v-model="form.persianRules"
                    dir="ltr"
                    rows="16"
                    class="mono min-h-[240px] flex-1 resize-none rounded-xl border border-border bg-code-bg p-3 text-[11.5px] leading-6 outline-none focus:border-accent/50"
                    :placeholder="t('persianRulesPlaceholder')"
                  ></textarea>
                </div>

                <!-- DEFAULTS -->
                <div v-if="tab === 'defaults'" class="max-w-xl">
                  <div class="mb-5">
                    <label class="mb-1.5 block text-xs font-medium">{{ t('defaultModel') }}</label>
                    <select
                      :value="form.defaultModel || ''"
                      class="w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                      @change="form.defaultModel = ($event.target as HTMLSelectElement).value || null"
                    >
                      <option value="">{{ t('auto') }}</option>
                      <option v-for="m in modelOptions" :key="m.modelId" :value="m.modelId">
                        {{ m.name }}
                      </option>
                    </select>
                  </div>
                  <div class="mb-5 grid grid-cols-2 gap-4">
                    <div>
                      <label class="mb-1.5 block text-xs font-medium">{{ t('defaultMode') }}</label>
                      <select
                        :value="form.defaultMode || ''"
                        class="w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                        @change="form.defaultMode = ($event.target as HTMLSelectElement).value || null"
                      >
                        <option value="">{{ t('auto') }}</option>
                        <option v-for="id in ['default', 'accept-edits', 'auto', 'plan']" :key="id" :value="id">
                          {{ modeLabel(id) }}
                        </option>
                      </select>
                    </div>
                    <div>
                      <label class="mb-1.5 block text-xs font-medium">{{ t('defaultThought') }}</label>
                      <select
                        :value="form.defaultThoughtLevel || ''"
                        class="w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                        @change="form.defaultThoughtLevel = ($event.target as HTMLSelectElement).value || null"
                      >
                        <option value="">{{ t('auto') }}</option>
                        <option v-for="lvl in ['low', 'medium', 'high', 'xhigh']" :key="lvl" :value="lvl">
                          {{ thoughtLabel(lvl) }}
                        </option>
                      </select>
                    </div>
                  </div>
                  <div class="mb-5">
                    <label class="mb-1.5 block text-xs font-medium">{{ t('agentLabel') }}</label>
                    <select
                      :value="form.agent || ''"
                      class="w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                      @change="form.agent = ($event.target as HTMLSelectElement).value || null"
                    >
                      <option value="">{{ t('agentDefault') }}</option>
                      <option v-for="a in agents" :key="a" :value="a">{{ a }}</option>
                    </select>
                  </div>
                  <label class="flex cursor-pointer items-start gap-2.5 rounded-xl border border-warn/30 bg-warn/5 p-3">
                    <input
                      v-model="form.dangerouslySkipPermissions"
                      type="checkbox"
                      class="mt-1 accent-[var(--warn)]"
                    />
                    <span>
                      <span class="flex items-center gap-1.5 text-xs font-medium">
                        <ShieldAlert class="h-3.5 w-3.5 text-warn" />
                        {{ t('skipPerms') }}
                      </span>
                      <span class="mt-0.5 block text-[11px] leading-5 text-muted">{{ t('skipPermsHint') }}</span>
                    </span>
                  </label>
                </div>

                <!-- AGY -->
                <div v-if="tab === 'agy'" class="max-w-2xl">
                  <div class="mb-5 rounded-xl border border-border bg-panel2/40 p-4">
                    <div class="mb-3 flex items-center justify-between gap-2">
                      <span class="text-xs font-semibold">{{ t('agyStatus') }}</span>
                      <div class="flex items-center gap-1.5">
                        <button
                          type="button"
                          class="inline-flex items-center gap-1 rounded-lg border border-accent/35 bg-accent-soft px-2 py-1 text-[11px] font-medium text-accent hover:bg-accent/20 disabled:opacity-50"
                          :disabled="updateBusy"
                          :title="t('updateAgyHint')"
                          @click="updateAgyNow()"
                        >
                          <Download class="h-3 w-3" :class="updateBusy ? 'spin' : ''" />
                          {{ updateBusy ? t('updatingAgy') : t('updateAgy') }}
                        </button>
                        <button
                          type="button"
                          class="inline-flex items-center gap-1 rounded-lg border border-border bg-panel2 px-2 py-1 text-[11px] text-muted hover:text-text"
                          @click="refreshStatus()"
                        >
                          <RefreshCw class="h-3 w-3" />
                          {{ t('loginCheck') }}
                        </button>
                      </div>
                    </div>
                    <div class="grid grid-cols-2 gap-3 text-[11px]">
                      <div>
                        <div class="text-muted">{{ t('agyVersion') }}</div>
                        <div class="mono mt-0.5" dir="ltr">{{ status?.version || '—' }}</div>
                      </div>
                      <div>
                        <div class="text-muted">{{ t('agyDistro') }}</div>
                        <div class="mono mt-0.5" dir="ltr">{{ status?.distro || '—' }}</div>
                      </div>
                      <div class="col-span-2">
                        <div class="text-muted">{{ t('agyPath') }}</div>
                        <div class="mono mt-0.5 truncate" dir="ltr">{{ status?.agyPath || status?.error || '—' }}</div>
                      </div>
                    </div>
                    <pre
                      v-if="updateOutput"
                      class="mono mt-3 max-h-36 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-code-bg p-2.5 text-[11px] leading-6 text-text/85"
                      dir="ltr"
                    >{{ updateOutput }}</pre>
                    <div class="mt-3 flex flex-wrap items-center gap-2">
                      <span
                        class="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-[11px]"
                        :class="
                          status?.loggedIn
                            ? 'bg-success/10 text-success'
                            : 'bg-danger-soft text-danger'
                        "
                      >
                        <span
                          class="h-1.5 w-1.5 rounded-full"
                          :class="status?.loggedIn ? 'bg-success' : 'bg-danger'"
                        />
                        {{ status?.loggedIn ? t('loggedIn') : t('notLoggedIn') }}
                      </span>
                      <button
                        v-if="!status?.loggedIn"
                        type="button"
                        class="inline-flex items-center gap-1.5 rounded-lg border border-accent/35 bg-accent-soft px-2.5 py-1.5 text-[11px] font-medium text-accent hover:bg-accent/20"
                        @click="openLogin()"
                      >
                        <LogIn class="h-3.5 w-3.5" />
                        {{ t('loginButton') }}
                      </button>
                      <button
                        v-else
                        type="button"
                        class="inline-flex items-center gap-1.5 rounded-lg border border-danger/25 bg-danger-soft px-2.5 py-1.5 text-[11px] text-danger hover:bg-danger/20"
                        @click="doLogout()"
                      >
                        <LogOut class="h-3.5 w-3.5" />
                        {{ t('logout') }}
                      </button>
                    </div>
                  </div>

                  <div class="mb-5">
                    <div class="mb-2 flex items-center justify-between">
                      <span class="text-xs font-semibold">{{ t('agyUsage') }}</span>
                      <button
                        type="button"
                        class="inline-flex items-center gap-1 rounded-lg border border-border bg-panel2 px-2 py-1 text-[11px] text-muted hover:text-text"
                        @click="loadUsage()"
                      >
                        <RefreshCw class="h-3 w-3" :class="usageLoading ? 'spin' : ''" />
                        {{ t('refresh') }}
                      </button>
                    </div>
                    <pre
                      class="mono max-h-32 overflow-auto whitespace-pre-wrap rounded-xl border border-border bg-code-bg p-3 text-[11px] leading-6 text-text/85"
                      dir="ltr"
                    >{{ usageLoading ? t('loading') : usageText }}</pre>
                  </div>

                  <div>
                    <div class="mb-2 text-xs font-semibold">{{ t('agyConsole') }}</div>
                    <p class="mb-2 text-[11px] leading-5 text-muted">{{ t('agyConsoleHint') }}</p>
                    <form class="mb-2 flex items-center gap-2" @submit.prevent="runCmd()">
                      <span class="mono text-xs text-accent">agy</span>
                      <input
                        v-model="cmd"
                        dir="ltr"
                        :placeholder="t('agyConsolePlaceholder')"
                        class="mono min-w-0 flex-1 rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                      />
                      <button
                        type="submit"
                        :disabled="cmdRunning"
                        class="inline-flex items-center gap-1.5 rounded-lg bg-accent px-3 py-2 text-xs font-semibold text-[#0b1020] hover:bg-accent-strong disabled:opacity-50"
                      >
                        <LoaderCircle v-if="cmdRunning" class="spin h-3.5 w-3.5" />
                        <Play v-else class="h-3.5 w-3.5" />
                        {{ cmdRunning ? t('runningCmd') : t('run') }}
                      </button>
                    </form>
                    <div class="mb-2 flex flex-wrap gap-1.5">
                      <button
                        v-for="q in quickCommands"
                        :key="q"
                        type="button"
                        class="mono rounded-md border border-border bg-panel2/60 px-2 py-1 text-[10.5px] text-muted hover:text-text"
                        dir="ltr"
                        @click="runCmd(q)"
                      >
                        {{ q }}
                      </button>
                    </div>
                    <div
                      v-if="cmdOut || cmdErr || cmdCode !== null"
                      class="overflow-hidden rounded-xl border border-border bg-code-bg"
                    >
                      <div class="flex items-center justify-between border-b border-border/70 px-3 py-1.5 text-[10.5px] text-muted">
                        <span class="mono" dir="ltr">$ agy {{ cmd }}</span>
                        <span class="mono" :class="cmdCode === 0 ? 'text-success' : 'text-danger'">exit {{ cmdCode }}</span>
                      </div>
                      <pre
                        v-if="cmdOut"
                        class="mono max-h-52 overflow-auto whitespace-pre-wrap p-3 text-[11px] leading-6 text-text/85"
                        dir="ltr"
                      >{{ cmdOut }}</pre>
                      <pre
                        v-if="cmdErr"
                        class="mono max-h-40 overflow-auto whitespace-pre-wrap border-t border-border/60 p-3 text-[11px] leading-6 text-danger"
                        dir="ltr"
                      >{{ cmdErr }}</pre>
                    </div>
                  </div>
                </div>

                <!-- ABOUT -->
                <div v-if="tab === 'about'" class="max-w-xl">
                  <div class="mb-4 flex items-center gap-3">
                    <div class="flex h-11 w-11 items-center justify-center">
                      <img :src="logoUrl" alt="agy" class="h-11 w-11 object-contain" />
                    </div>
                    <div>
                      <div class="text-sm font-bold">agy desktop</div>
                      <div class="mono text-[11px] text-muted" dir="ltr">v0.2.0</div>
                    </div>
                  </div>
                  <p class="text-xs leading-7 text-muted">{{ t('aboutDesc') }}</p>
                  <ul class="mt-4 flex list-disc flex-col gap-1.5 ps-5 text-xs leading-6 text-muted">
                    <li>Rust backend + WebView2 (wry/tao)</li>
                    <li>Vue 3 + Tailwind CSS 4 + Vite</li>
                    <li>Agent Client Protocol over stdio</li>
                    <li>WSL bridge via wsl.exe and \\wsl.localhost</li>
                    <li>Offline speech-to-text with embedded tinyasr (en-fa) + Silero VAD</li>
                  </ul>
                </div>
              </template>
            </div>
          </div>

          <div
            v-if="form"
            class="flex items-center justify-end gap-2 border-t border-border/70 px-5 py-3"
          >
            <button
              type="button"
              class="rounded-xl px-3.5 py-2 text-xs text-muted hover:bg-panel2 hover:text-text"
              @click="settingsOpen = false"
            >
              {{ t('cancel') }}
            </button>
            <button
              type="button"
              class="rounded-xl bg-accent px-4 py-2 text-xs font-semibold text-[#0b1020] transition-colors hover:bg-accent-strong"
              @click="save()"
            >
              {{ t('save') }}
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
