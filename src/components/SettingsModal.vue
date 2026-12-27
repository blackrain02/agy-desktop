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
  appUpdate,
  appUpdating,
  availableModels,
  checkAppUpdate,
  config,
  displayProjectPath,
  installAppUpdate,
  logout,
  openFileInFilesDrawer,
  openLogin,
  patchConfig,
  refreshStatus,
  settingsAgyRequest,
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
const statusRefreshing = ref(false)
const updateCheckBusy = ref(false)
const devicesLoading = ref(false)
const voiceDevices = ref<string[]>([])
const manageTab = ref<'mcp' | 'plugins' | 'agents'>('mcp')
const manageLoading = ref(false)
const mcpItems = ref<{ name: string; type: string; status: string; target: string; scope?: string; editable?: boolean; sourceFile?: string }[]>([])
const pluginItems = ref<any[]>([])
const agentItems = ref<string[]>([])
const mcpName = ref('')
const mcpType = ref('stdio')
const mcpTarget = ref('')
const mcpArgs = ref('')
const mcpEnv = ref('')
const mcpHeaders = ref('')
const remoteDeviceNumber = ref('')
const pluginTarget = ref('')
const manageOutput = ref('')
const cliActionBusy = ref('')
const cliActionOutput = ref('')
const convOlderThan = ref('')
const convMinSize = ref('')
const convKeepRecent = ref(0)
const permAllowText = ref('')
const permAskText = ref('')
const permDenyText = ref('')
const permLoading = ref(false)
const permSaving = ref(false)
const permPath = ref('')
const cliActions: { id: string; args: string[]; label: string }[] = [
  { id: 'srv-status', args: ['server', 'status'], label: 'Server status' },
  { id: 'srv-start', args: ['server', 'start'], label: 'Start server' },
  { id: 'srv-stop', args: ['server', 'stop'], label: 'Stop server' },
  { id: 'srv-restart', args: ['server', 'restart'], label: 'Restart server' },
  { id: 'rc-status', args: ['remote-control', 'status'], label: 'Remote status' },
  { id: 'rc-start', args: ['remote-control', 'start'], label: 'Remote start' },
  { id: 'rc-stop', args: ['remote-control', 'stop'], label: 'Remote stop' },
  { id: 'rc-pair', args: ['remote-control', 'pair'], label: 'Pair remote' },
]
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
  tab.value = settingsAgyRequest.value ? 'agy' : 'general'
  settingsAgyRequest.value = false
  form.value = config.value ? (JSON.parse(JSON.stringify(config.value)) as Config) : null
  void loadDefaults()
  void loadAgents()
  cmd.value = 'usage'
  void runCmd()
  void loadUsage()
  void loadDevices()
  void loadManage()
  void loadAgyPermissions()
})

watch(tab, (v) => {
  if (v === 'agy' && settingsOpen.value) void loadManage()
})

async function loadDevices() {
  devicesLoading.value = true
  try {
    const res = await api.get('/api/voice/devices')
    voiceDevices.value = Array.isArray(res.devices) ? res.devices : []
  } catch {
    voiceDevices.value = []
  } finally {
    devicesLoading.value = false
  }
}

async function refreshAgyStatus() {
  statusRefreshing.value = true
  try {
    await refreshStatus()
  } finally {
    statusRefreshing.value = false
  }
}

async function runCheckUpdate() {
  if (updateCheckBusy.value) return
  updateCheckBusy.value = true
  try {
    await checkAppUpdate(true)
  } finally {
    updateCheckBusy.value = false
  }
}

async function loadManage() {
  manageLoading.value = true
  try {
    if (manageTab.value === 'mcp') {
      const [cfgRes, cliRes] = await Promise.all([
        api.get(`/api/mcp?cwd=${encodeURIComponent(activeProject.value)}`),
        api.post('/api/cli', { args: ['mcp', 'list'], cwd: activeProject.value }).catch(() => null),
      ])
      const statusMap = new Map<string, string>()
      if (cliRes?.stdout) {
        const lines = String(cliRes.stdout).split('\n').map((l: string) => l.trim()).filter(Boolean)
        for (const line of lines) {
          if (/^NAME\s/i.test(line)) continue
          const m = line.match(/^(\S+)\s+(\S+)\s+(\S+)(?:\s+(.*))?$/)
          if (m) statusMap.set(m[1], m[3])
        }
      }
      const items: { name: string; type: string; status: string; target: string; scope?: string; editable?: boolean; sourceFile?: string }[] = []
      for (const srv of cfgRes?.servers || []) {
        const scope = srv.scope || 'global'
        items.push({
          name: srv.name,
          type: srv.type || 'stdio',
          status: scope === 'project' ? 'enabled' : statusMap.get(srv.name) || 'enabled',
          target: srv.commandLine || srv.url || '',
          scope,
          editable: scope !== 'project',
          sourceFile: srv.sourceFile,
        })
      }
      for (const [name, status] of statusMap) {
        if (!items.some((i) => i.name === name)) {
          items.push({ name, type: 'stdio', status, target: '', scope: 'global', editable: true })
        }
      }
      mcpItems.value = items
    } else if (manageTab.value === 'plugins') {
      const res = await api.post('/api/cli', { args: ['plugin', 'list', '--json'], cwd: activeProject.value })
      let parsed: any = []
      try {
        parsed = JSON.parse(String(res.stdout || '[]'))
      } catch {
        parsed = []
      }
      pluginItems.value = Array.isArray(parsed) ? parsed : []
    } else {
      const res = await api.post('/api/cli', { args: ['agents'], cwd: activeProject.value })
      agentItems.value = String(res.stdout || '')
        .split('\n')
        .map((l: string) => l.trim())
        .filter((l: string) => l && !l.startsWith('Error'))
    }
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    manageLoading.value = false
  }
}

function splitSimpleArgs(input: string): string[] {
  const out: string[] = []
  let cur = ''
  let quote: string | null = null
  for (const ch of input.trim()) {
    if (quote) {
      if (ch === quote) quote = null
      else cur += ch
    } else if (ch === '"' || ch === "'") {
      quote = ch
    } else if (/\s/.test(ch)) {
      if (cur) {
        out.push(cur)
        cur = ''
      }
    } else {
      cur += ch
    }
  }
  if (cur) out.push(cur)
  return out
}

async function runManage(args: string[]) {
  manageOutput.value = ''
  try {
    const res = await api.post('/api/cli', { args, cwd: activeProject.value })
    manageOutput.value = [res.stdout, res.stderr]
      .filter((x: any) => x && String(x).trim())
      .join('\n')
      .trim()
    if (res.code && res.code !== 0) {
      toast(String(res.stderr || res.stdout || 'command failed').trim(), 'error')
    } else {
      toast(t('saved'), 'success')
    }
  } catch (e: any) {
    manageOutput.value = e?.message || String(e)
    toast(e?.message || String(e), 'error')
  }
  await loadManage()
}

async function runCliSection(kind: string, args: string[]) {
  cliActionBusy.value = kind
  try {
    const res = await api.post('/api/cli', { args, cwd: activeProject.value })
    const out = [res.stdout, res.stderr]
      .filter((x: any) => x && String(x).trim())
      .join('\n')
      .trim()
    cliActionOutput.value = `$ agy ${args.join(' ')}\n${out || '(no output)'}\n(exit ${res.code})`
  } catch (e: any) {
    cliActionOutput.value = e?.message || String(e)
  } finally {
    cliActionBusy.value = ''
  }
}

function hasCleanFilters(): boolean {
  return (
    !!convOlderThan.value.trim() ||
    !!convMinSize.value.trim() ||
    Number(convKeepRecent.value) > 0
  )
}

function runCleanNow() {
  if (!hasCleanFilters()) {
    toast(t('convFilterRequired'), 'error')
    return
  }
  if (!confirm(t('cleanConfirm'))) return
  void runCliSection('clean-run', cleanConversationArgs(false))
}

function undoCompact() {
  if (!confirm(t('undoCompactConfirm'))) return
  void runCliSection('compact-undo', ['conversations', 'compact', '--undo'])
}

function deleteCompactBackups() {
  if (!confirm(t('deleteBackupsConfirm'))) return
  void runCliSection('compact-del-backups', ['conversations', 'compact', '--delete-backups', '-y'])
}

function linesToList(raw: string): string[] {
  return raw
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean)
}

async function loadAgyPermissions() {
  permLoading.value = true
  try {
    const res = await api.get<any>('/api/agy/settings')
    permPath.value = String(res?.path || '')
    permAllowText.value = (Array.isArray(res?.allow) ? res.allow : []).join('\n')
    permAskText.value = (Array.isArray(res?.ask) ? res.ask : []).join('\n')
    permDenyText.value = (Array.isArray(res?.deny) ? res.deny : []).join('\n')
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    permLoading.value = false
  }
}

async function saveAgyPermissions() {
  permSaving.value = true
  try {
    const res = await api.patch<any>('/api/agy/settings', {
      allow: linesToList(permAllowText.value),
      ask: linesToList(permAskText.value),
      deny: linesToList(permDenyText.value),
    })
    permAllowText.value = (Array.isArray(res?.allow) ? res.allow : []).join('\n')
    permAskText.value = (Array.isArray(res?.ask) ? res.ask : []).join('\n')
    permDenyText.value = (Array.isArray(res?.deny) ? res.deny : []).join('\n')
    toast(t('agyPermissionsSaved'), 'success')
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    permSaving.value = false
  }
}

function currentOverrideKey(): string {
  const project = (activeProject.value || '').trim()
  if (!project) return ''
  return project.replace(/\/+$/, '') || '/'
}

function getOverride(field: 'sandboxEnabled' | 'includeDefaultCustomizations' | 'ideMcpEnabled'): string {
  const key = currentOverrideKey()
  const ov = form.value?.projectOverrides?.[key]
  if (!ov || ov[field] === undefined) return 'inherit'
  return ov[field] ? 'on' : 'off'
}

function setOverride(
  field: 'sandboxEnabled' | 'includeDefaultCustomizations' | 'ideMcpEnabled',
  mode: string,
) {
  if (!form.value) return
  const key = currentOverrideKey()
  if (!key) return
  const map = { ...(form.value.projectOverrides || {}) }
  const cur = { ...(map[key] || {}) }
  if (mode === 'inherit') delete cur[field]
  else cur[field] = mode === 'on'
  if (Object.keys(cur).length === 0) delete map[key]
  else map[key] = cur
  form.value.projectOverrides = map
}

function getOverrideExtraDirs(): string {
  const key = currentOverrideKey()
  return (form.value?.projectOverrides?.[key]?.extraDirs || []).join('\n')
}

function setOverrideExtraDirs(raw: string) {
  if (!form.value) return
  const key = currentOverrideKey()
  if (!key) return
  const list = linesToList(raw)
  const map = { ...(form.value.projectOverrides || {}) }
  const cur = { ...(map[key] || {}) }
  if (list.length === 0) delete cur.extraDirs
  else cur.extraDirs = list
  if (Object.keys(cur).length === 0) delete map[key]
  else map[key] = cur
  form.value.projectOverrides = map
}

async function unpairRemote() {
  const num = remoteDeviceNumber.value.trim()
  if (!num) {
    toast(t('remoteDeviceRequired'), 'error')
    return
  }
  await runCliSection('rc-unpair', ['remote-control', 'unpair', num])
}

function cleanConversationArgs(dryRun: boolean): string[] {
  const args = ['conversations', 'clean', dryRun ? '--dry-run' : '-y']
  if (convOlderThan.value.trim()) args.push('--older-than', convOlderThan.value.trim())
  if (convMinSize.value.trim()) args.push('--min-size', convMinSize.value.trim())
  if (Number(convKeepRecent.value) > 0) args.push('--keep-recent', String(Number(convKeepRecent.value)))
  return args
}

async function toggleMcp(item: { name: string; status: string }) {
  const action = item.status === 'enabled' ? 'disable' : 'enable'
  await runManage(['mcp', action, item.name])
}
async function removeMcp(name: string) {
  if (!confirm(`Remove MCP server ${name}?`)) return
  await runManage(['mcp', 'remove', name])
}
async function addMcp() {
  const name = mcpName.value.trim()
  const target = mcpTarget.value.trim()
  if (!name || !target) return
  const args = ['mcp', 'add']
  if (mcpType.value === 'http') args.push('--type', 'http')
  for (const line of mcpEnv.value.split('\n').map((x) => x.trim()).filter(Boolean)) {
    args.push('--env', line)
  }
  for (const line of mcpHeaders.value.split('\n').map((x) => x.trim()).filter(Boolean)) {
    args.push('--header', line)
  }
  args.push(name, target, ...splitSimpleArgs(mcpArgs.value))
  await runManage(args)
  mcpName.value = ''
  mcpTarget.value = ''
  mcpArgs.value = ''
  mcpEnv.value = ''
  mcpHeaders.value = ''
}

function openProjectMcpFile(item: { sourceFile?: string }) {
  if (!item.sourceFile) return
  settingsOpen.value = false
  openFileInFilesDrawer(item.sourceFile)
}

async function installPlugin() {
  const target = pluginTarget.value.trim()
  if (!target) return
  await runManage(['plugin', 'install', target])
  pluginTarget.value = ''
}
async function importPlugins(source: string) {
  await runManage(['plugin', 'import', source])
}
async function validatePlugin() {
  const target = pluginTarget.value.trim()
  const args = ['plugin', 'validate', '--strict', '--json']
  if (target) args.push(target)
  await runManage(args)
}
async function togglePlugin(p: any) {
  const name = p.name || p.id || ''
  if (!name) return
  const enabled = p.enabled === true || p.status === 'enabled'
  await runManage(['plugin', enabled ? 'disable' : 'enable', name])
}
async function removePlugin(p: any) {
  const name = p.name || p.id || ''
  if (!name || !confirm(`Uninstall plugin ${name}?`)) return
  await runManage(['plugin', 'uninstall', name])
}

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
                <div v-if="tab === 'general'" class="tab-panel max-w-xl">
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
                  <label class="mb-5 flex max-w-lg cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-panel2/40 p-3">
                    <input v-model="form.closeToTray" type="checkbox" class="mt-1 accent-[var(--accent)]" />
                    <span>
                      <span class="block text-xs font-medium">{{ t('closeToTrayLabel') }}</span>
                      <span class="mt-0.5 block text-[11px] leading-5 text-muted">{{ t('closeToTrayHint') }}</span>
                    </span>
                  </label>
                  <label class="mb-3 flex max-w-lg cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-panel2/40 p-3">
                    <input v-model="form.sandboxEnabled" type="checkbox" class="mt-1 accent-[var(--accent)]" />
                    <span>
                      <span class="block text-xs font-medium">{{ t('sandboxEnabledLabel') }}</span>
                      <span class="mt-0.5 block text-[11px] leading-5 text-muted">{{ t('sandboxEnabledHint') }}</span>
                    </span>
                  </label>
                  <label class="mb-3 flex max-w-lg cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-panel2/40 p-3">
                    <input v-model="form.includeDefaultCustomizations" type="checkbox" class="mt-1 accent-[var(--accent)]" />
                    <span>
                      <span class="block text-xs font-medium">{{ t('includeDefaultsLabel') }}</span>
                      <span class="mt-0.5 block text-[11px] leading-5 text-muted">{{ t('includeDefaultsHint') }}</span>
                    </span>
                  </label>
                  <label class="mb-3 flex max-w-lg cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-panel2/40 p-3">
                    <input v-model="form.ideMcpEnabled" type="checkbox" class="mt-1 accent-[var(--accent)]" />
                    <span>
                      <span class="block text-xs font-medium">{{ t('ideMcpEnabledLabel') }}</span>
                      <span class="mt-0.5 block text-[11px] leading-5 text-muted">{{ t('ideMcpEnabledHint') }}</span>
                    </span>
                  </label>
                  <div class="mb-5 max-w-lg">
                    <label class="mb-1.5 block text-xs font-medium">{{ t('extraDirsLabel') }}</label>
                    <textarea
                      :value="(form.extraDirs || []).join('\n')"
                      rows="3"
                      dir="ltr"
                      class="mono w-full resize-none rounded-lg border border-border bg-panel2 px-3 py-2 text-[11px] leading-6 outline-none focus:border-accent/50"
                      placeholder="/home/user/shared-lib"
                      @input="form.extraDirs = ($event.target as HTMLTextAreaElement).value.split('\n').map((s) => s.trim()).filter(Boolean)"
                    ></textarea>
                    <p class="mt-1.5 text-[11px] leading-5 text-muted">{{ t('extraDirsHint') }}</p>
                  </div>
                  <div v-if="activeProject" class="mb-5 max-w-lg rounded-xl border border-border bg-panel2/30 p-3">
                    <div class="mb-1 text-xs font-semibold">{{ t('projectOverridesTitle') }}</div>
                    <p class="mb-3 text-[11px] leading-5 text-muted">
                      {{ t('projectOverridesHint', { path: displayProjectPath(activeProject) }) }}
                    </p>
                    <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
                      <label class="text-[11px]">
                        <span class="mb-1 block text-muted">sandbox</span>
                        <select
                          :value="getOverride('sandboxEnabled')"
                          class="w-full rounded-lg border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none"
                          @change="setOverride('sandboxEnabled', ($event.target as HTMLSelectElement).value)"
                        >
                          <option value="inherit">{{ t('useGlobalDefault') }}</option>
                          <option value="on">{{ t('forceOn') }}</option>
                          <option value="off">{{ t('forceOff') }}</option>
                        </select>
                      </label>
                      <label class="text-[11px]">
                        <span class="mb-1 block text-muted">defaults</span>
                        <select
                          :value="getOverride('includeDefaultCustomizations')"
                          class="w-full rounded-lg border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none"
                          @change="setOverride('includeDefaultCustomizations', ($event.target as HTMLSelectElement).value)"
                        >
                          <option value="inherit">{{ t('useGlobalDefault') }}</option>
                          <option value="on">{{ t('forceOn') }}</option>
                          <option value="off">{{ t('forceOff') }}</option>
                        </select>
                      </label>
                      <label class="text-[11px]">
                        <span class="mb-1 block text-muted">IDE MCP</span>
                        <select
                          :value="getOverride('ideMcpEnabled')"
                          class="w-full rounded-lg border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none"
                          @change="setOverride('ideMcpEnabled', ($event.target as HTMLSelectElement).value)"
                        >
                          <option value="inherit">{{ t('useGlobalDefault') }}</option>
                          <option value="on">{{ t('forceOn') }}</option>
                          <option value="off">{{ t('forceOff') }}</option>
                        </select>
                      </label>
                    </div>
                    <div class="mt-2.5">
                      <label class="mb-1 block text-[11px] text-muted">{{ t('extraDirsLabel') }}</label>
                      <textarea
                        :value="getOverrideExtraDirs()"
                        rows="2"
                        dir="ltr"
                        class="mono w-full resize-none rounded-lg border border-border bg-panel2 px-2.5 py-1.5 text-[11px] leading-5 outline-none focus:border-accent/50"
                        placeholder="/home/user/extra-dir"
                        @input="setOverrideExtraDirs(($event.target as HTMLTextAreaElement).value)"
                      ></textarea>
                      <p class="mt-1 text-[10.5px] text-muted">{{ t('overrideExtraDirsHint') }}</p>
                    </div>
                  </div>
                  <div class="mb-5 max-w-lg">
                    <label class="mb-1.5 block text-xs font-medium">{{ t('queuedMessagesModeLabel') }}</label>
                    <select
                      v-model="form.queuedMessages"
                      class="w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                    >
                      <option value="queue">{{ t('queueModeQueue') }}</option>
                      <option value="send-immediately">{{ t('queueModeImmediate') }}</option>
                    </select>
                    <p class="mt-1.5 text-[11px] leading-5 text-muted">{{ t('queuedMessagesModeHint') }}</p>
                  </div>
                  <div class="mb-5">
                    <label class="mb-1.5 block text-xs font-medium">{{ t('voiceLanguageLabel') }}</label>
                    <select
                      v-model="form.voiceLanguage"
                      class="w-full max-w-xs rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                    >
                      <option value="fa">فارسی</option>
                      <option value="en">English</option>
                      <option value="auto">{{ t('voiceAuto') }}</option>
                    </select>
                    <p class="mt-1.5 text-[11px] leading-5 text-muted">{{ t('voiceLanguageHint') }}</p>
                  </div>
                  <div class="mb-5 grid max-w-lg grid-cols-2 gap-3">
                    <div>
                      <label class="mb-1.5 block text-xs font-medium">{{ t('voiceMaxSecondsLabel') }}</label>
                      <input
                        v-model.number="form.voiceMaxSeconds"
                        type="number"
                        min="10"
                        max="600"
                        class="w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                      />
                    </div>
                    <div>
                      <label class="mb-1.5 block text-xs font-medium">{{ t('voiceInputDeviceLabel') }}</label>
                      <div v-if="devicesLoading" class="skeleton h-[34px] w-full rounded-lg"></div>
                      <select
                        v-else
                        :value="form.voiceInputDevice || ''"
                        class="w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                        @change="form.voiceInputDevice = ($event.target as HTMLSelectElement).value || null"
                      >
                        <option value="">{{ t('voiceInputDeviceDefault') }}</option>
                        <option v-for="d in voiceDevices" :key="d" :value="d">{{ d }}</option>
                      </select>
                    </div>
                  </div>
                  <label class="mb-5 flex max-w-lg cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-panel2/40 p-3">
                    <input v-model="form.voicePushToTalk" type="checkbox" class="mt-1 accent-[var(--accent)]" />
                    <span>
                      <span class="block text-xs font-medium">{{ t('voicePushToTalkLabel') }}</span>
                      <span class="mt-0.5 block text-[11px] leading-5 text-muted">{{ t('voicePushToTalkHint') }}</span>
                    </span>
                  </label>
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

                </div>

                <!-- PERSIAN -->
                <div v-if="tab === 'persian'" class="tab-panel flex h-full max-w-2xl flex-col">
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
                <div v-if="tab === 'defaults'" class="tab-panel max-w-xl">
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
                    <div v-if="agentsLoading" class="skeleton h-[34px] w-full rounded-lg"></div>
                    <select
                      v-else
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
                <div v-if="tab === 'agy'" class="tab-panel max-w-2xl">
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
                          class="inline-flex items-center gap-1 rounded-lg border border-border bg-panel2 px-2 py-1 text-[11px] text-muted hover:text-text disabled:opacity-50"
                          :disabled="statusRefreshing"
                          @click="refreshAgyStatus()"
                        >
                          <RefreshCw class="h-3 w-3" :class="statusRefreshing ? 'spin' : ''" />
                          {{ t('loginCheck') }}
                        </button>
                      </div>
                    </div>
                    <div class="grid grid-cols-2 gap-3 text-[11px]">
                      <div>
                        <div class="text-muted">{{ t('agyVersion') }}</div>
                        <div v-if="!status" class="skeleton mt-1 h-3 w-20"></div>
                        <div v-else class="mono mt-0.5" dir="ltr">{{ status.version || '—' }}</div>
                      </div>
                      <div>
                        <div class="text-muted">{{ t('agyDistro') }}</div>
                        <div v-if="!status" class="skeleton mt-1 h-3 w-24"></div>
                        <div v-else class="mono mt-0.5" dir="ltr">{{ status.distro || '—' }}</div>
                      </div>
                      <div class="col-span-2">
                        <div class="text-muted">{{ t('agyPath') }}</div>
                        <div v-if="!status" class="skeleton mt-1 h-3 w-56 max-w-full"></div>
                        <div v-else class="mono mt-0.5 truncate" dir="ltr">{{ status.agyPath || status.error || '—' }}</div>
                      </div>
                    </div>
                    <pre
                      v-if="updateOutput"
                      class="mono mt-3 max-h-36 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-code-bg p-2.5 text-[11px] leading-6 text-text/85"
                      dir="ltr"
                    >{{ updateOutput }}</pre>
                    <div class="mt-3 flex flex-wrap items-center gap-2">
                      <div v-if="!status" class="skeleton h-6 w-24 rounded-lg"></div>
                      <span
                        v-else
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
                    <div class="rounded-xl border border-border bg-code-bg p-3">
                      <div v-if="usageLoading" class="flex flex-col gap-2">
                        <div class="skeleton h-3 w-1/2"></div>
                        <div class="skeleton h-3 w-2/3"></div>
                        <div class="skeleton h-3 w-1/3"></div>
                        <div class="skeleton h-3 w-1/2"></div>
                      </div>
                      <pre
                        v-else
                        class="mono max-h-32 overflow-auto whitespace-pre-wrap text-[11px] leading-6 text-text/85"
                        dir="ltr"
                      >{{ usageText }}</pre>
                    </div>
                  </div>

                  <div class="mb-5 rounded-xl border border-border bg-panel2/40 p-3">
                    <div class="mb-2 flex flex-wrap items-center gap-1.5">
                      <button
                        v-for="mt in (['mcp', 'plugins', 'agents'] as const)"
                        :key="mt"
                        type="button"
                        class="rounded-lg px-2.5 py-1 text-[11px] transition-colors"
                        :class="manageTab === mt ? 'bg-accent-soft font-semibold text-accent' : 'text-muted hover:bg-panel2 hover:text-text'"
                        @click="manageTab = mt; loadManage()"
                      >
                        {{ mt === 'mcp' ? 'MCP Servers' : mt === 'plugins' ? 'Plugins' : 'Agents' }}
                      </button>
                      <button
                        type="button"
                        class="ms-auto inline-flex items-center gap-1 rounded-lg border border-border bg-panel2 px-2 py-1 text-[11px] text-muted hover:text-text"
                        @click="loadManage()"
                      >
                        <RefreshCw class="h-3 w-3" :class="manageLoading ? 'spin' : ''" />
                        {{ t('refresh') }}
                      </button>
                    </div>
                    <div v-if="manageLoading" class="flex flex-col gap-1.5 py-1">
                      <template v-if="manageTab === 'mcp'">
                        <div
                          v-for="i in 3"
                          :key="i"
                          class="flex items-center gap-2 rounded-lg border border-border bg-panel px-2.5 py-1.5"
                        >
                          <div class="skeleton h-3 w-20"></div>
                          <div class="skeleton h-4 w-12 rounded"></div>
                          <div class="skeleton h-3 min-w-0 flex-1"></div>
                          <div class="skeleton h-4 w-12 rounded"></div>
                          <div class="skeleton h-4 w-14 rounded"></div>
                        </div>
                      </template>
                      <template v-else-if="manageTab === 'plugins'">
                        <div
                          v-for="i in 3"
                          :key="i"
                          class="flex items-center gap-2 rounded-lg border border-border bg-panel px-2.5 py-1.5"
                        >
                          <div class="skeleton h-3 min-w-0 flex-1" :style="{ width: 35 + ((i * 13) % 35) + '%' }"></div>
                          <div class="skeleton h-4 w-14 rounded"></div>
                          <div class="skeleton h-4 w-16 rounded"></div>
                        </div>
                      </template>
                      <template v-else>
                        <div
                          v-for="i in 4"
                          :key="i"
                          class="flex items-center gap-2 rounded-lg border border-border bg-panel px-2.5 py-1.5"
                        >
                          <div class="skeleton h-3" :style="{ width: 30 + ((i * 17) % 45) + '%' }"></div>
                        </div>
                      </template>
                    </div>
                    <template v-else-if="manageTab === 'mcp'">
                      <div v-if="mcpItems.length === 0" class="py-2 text-[11px] text-muted">No MCP servers configured.</div>
                      <div class="mb-3 flex flex-col gap-1.5">
                        <div
                          v-for="item in mcpItems"
                          :key="(item.scope || 'global') + ':' + item.name"
                          class="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-panel px-2.5 py-1.5 text-[11px]"
                          :title="item.sourceFile || ''"
                        >
                          <span class="mono shrink-0 font-semibold text-text" dir="ltr">{{ item.name }}</span>
                          <span
                            class="shrink-0 rounded px-1.5 py-0.5 text-[10px]"
                            :class="item.scope === 'project' ? 'bg-accent-soft text-accent' : 'bg-panel2 text-muted'"
                          >{{ item.scope === 'project' ? t('mcpProjectScope') : t('mcpGlobalScope') }}</span>
                          <span class="shrink-0 rounded bg-panel2 px-1.5 py-0.5 text-[10px] text-muted">{{ item.type }}</span>
                          <span class="min-w-0 flex-1 truncate text-muted mono" dir="ltr">{{ item.target }}</span>
                          <span
                            class="shrink-0 rounded px-1.5 py-0.5 text-[10px]"
                            :class="item.status === 'enabled' ? 'bg-success/10 text-success' : 'bg-panel3 text-muted'"
                          >{{ item.status }}</span>
                          <template v-if="item.editable !== false">
                            <button type="button" class="shrink-0 rounded-md border border-border px-1.5 py-0.5 text-[10px] text-muted hover:text-text" @click="toggleMcp(item)">
                              {{ item.status === 'enabled' ? 'Disable' : 'Enable' }}
                            </button>
                            <button type="button" class="shrink-0 rounded-md border border-danger/30 px-1.5 py-0.5 text-[10px] text-danger hover:bg-danger-soft" @click="removeMcp(item.name)">
                              Remove
                            </button>
                          </template>
                          <button
                            v-else-if="item.sourceFile"
                            type="button"
                            class="shrink-0 rounded-md border border-border px-1.5 py-0.5 text-[10px] text-muted hover:text-accent"
                            @click="openProjectMcpFile(item)"
                          >
                            Edit .mcp.json
                          </button>
                        </div>
                      </div>
                      <div class="rounded-lg border border-border/70 bg-panel p-2.5">
                        <div class="mb-1.5 text-[11px] font-medium text-muted">Add MCP server</div>
                        <div class="mb-2 grid grid-cols-3 gap-2">
                          <input v-model="mcpName" placeholder="name" class="mono rounded-md border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none" dir="ltr" />
                          <select v-model="mcpType" class="rounded-md border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none">
                            <option value="stdio">stdio</option>
                            <option value="http">http</option>
                          </select>
                          <input v-model="mcpTarget" placeholder="command or URL" class="mono rounded-md border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none" dir="ltr" />
                        </div>
                        <div class="mb-2 flex gap-2">
                          <input v-model="mcpArgs" placeholder="arguments (optional)" class="mono min-w-0 flex-1 rounded-md border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none" dir="ltr" />
                          <button type="button" class="rounded-lg bg-accent px-3 py-1.5 text-[11px] font-semibold text-[#0b1020] hover:bg-accent-strong" @click="addMcp()">Add</button>
                        </div>
                        <div class="grid grid-cols-2 gap-2">
                          <textarea v-model="mcpEnv" rows="2" placeholder="Env lines: KEY=value" class="mono rounded-md border border-border bg-panel2 px-2 py-1.5 text-[10.5px] outline-none" dir="ltr"></textarea>
                          <textarea v-model="mcpHeaders" rows="2" placeholder="Header lines: Key: Value" class="mono rounded-md border border-border bg-panel2 px-2 py-1.5 text-[10.5px] outline-none" dir="ltr"></textarea>
                        </div>
                      </div>
                    </template>
                    <template v-else-if="manageTab === 'plugins'">
                      <div v-if="pluginItems.length === 0" class="py-2 text-[11px] text-muted">No plugins installed.</div>
                      <div v-for="(p, idx) in pluginItems" :key="p.name || p.id || idx" class="mb-1.5 flex items-center gap-2 rounded-lg border border-border bg-panel px-2.5 py-1.5 text-[11px]">
                        <span class="min-w-0 flex-1 truncate font-medium" dir="ltr">{{ p.name || p.id || JSON.stringify(p) }}</span>
                        <span
                          v-if="p.needsReview || p.needs_review || p.status === 'needs_review'"
                          class="shrink-0 rounded bg-warn/15 px-1.5 py-0.5 text-[9.5px] font-medium text-warn"
                        >{{ t('pluginNeedsReview') }}</span>
                        <span
                          v-if="Array.isArray(p.hooks) && p.hooks.length"
                          class="shrink-0 rounded bg-panel2 px-1.5 py-0.5 text-[9.5px] text-muted"
                        >{{ t('pluginHooksCount', { count: p.hooks.length }) }}</span>
                        <button type="button" class="rounded-md border border-border px-1.5 py-0.5 text-[10px] text-muted hover:text-text" @click="togglePlugin(p)">
                          {{ (p.enabled === true || p.status === 'enabled') ? 'Disable' : 'Enable' }}
                        </button>
                        <button type="button" class="rounded-md border border-danger/30 px-1.5 py-0.5 text-[10px] text-danger hover:bg-danger-soft" @click="removePlugin(p)">Uninstall</button>
                      </div>
                      <div class="mt-3 rounded-lg border border-border/70 bg-panel p-2.5">
                        <div class="mb-1.5 text-[11px] font-medium text-muted">Install / validate plugin</div>
                        <div class="mb-2 flex gap-2">
                          <input v-model="pluginTarget" placeholder="plugin@marketplace, directory or URL" class="mono min-w-0 flex-1 rounded-md border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none" dir="ltr" />
                          <button type="button" class="rounded-lg bg-accent px-3 py-1.5 text-[11px] font-semibold text-[#0b1020] hover:bg-accent-strong" @click="installPlugin()">Install</button>
                        </div>
                        <div class="flex flex-wrap gap-2">
                          <button type="button" class="rounded-md border border-border px-2 py-1 text-[10.5px] text-muted hover:text-text" @click="importPlugins('gemini')">Import from Gemini</button>
                          <button type="button" class="rounded-md border border-border px-2 py-1 text-[10.5px] text-muted hover:text-text" @click="importPlugins('claude')">Import from Claude</button>
                          <button type="button" class="rounded-md border border-border px-2 py-1 text-[10.5px] text-muted hover:text-text" @click="validatePlugin()">Validate</button>
                        </div>
                      </div>
                    </template>
                    <template v-else>
                      <div v-if="agentItems.length === 0" class="py-2 text-[11px] text-muted">No custom agents found.</div>
                      <div v-for="a in agentItems" :key="a" class="mb-1 rounded-lg border border-border bg-panel px-2.5 py-1.5 text-[11px] mono" dir="ltr">{{ a }}</div>
                    </template>
                    <pre
                      v-if="manageOutput"
                      class="mono mt-3 max-h-40 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-code-bg p-2.5 text-[10.5px] leading-6 text-text/85"
                      dir="ltr"
                    >{{ manageOutput }}</pre>
                  </div>

                  <!-- CLI server & remote control -->
                  <div class="mb-5 rounded-xl border border-border bg-panel2/40 p-3">
                    <div class="mb-2 text-xs font-semibold">CLI server & remote control</div>
                    <div class="mb-2 flex flex-wrap gap-1.5">
                      <button
                        v-for="act in cliActions"
                        :key="act.id"
                        type="button"
                        :disabled="!!cliActionBusy"
                        class="inline-flex items-center gap-1 rounded-md border border-border bg-panel px-2 py-1 text-[10.5px] text-muted hover:text-text disabled:opacity-40"
                        @click="runCliSection(act.id, act.args)"
                      >
                        <LoaderCircle v-if="cliActionBusy === act.id" class="spin h-3 w-3" />
                        {{ act.label }}
                      </button>
                    </div>
                    <div class="mb-2 flex gap-2">
                      <input
                        v-model="remoteDeviceNumber"
                        placeholder="Device number (for unpair)"
                        class="mono w-44 rounded-md border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none"
                        dir="ltr"
                      />
                      <button
                        type="button"
                        :disabled="!!cliActionBusy"
                        class="inline-flex items-center gap-1 rounded-md border border-danger/30 bg-danger-soft px-2 py-1 text-[10.5px] text-danger hover:bg-danger/20 disabled:opacity-40"
                        @click="unpairRemote()"
                      >
                        <LoaderCircle v-if="cliActionBusy === 'rc-unpair'" class="spin h-3 w-3" />
                        Unpair remote
                      </button>
                    </div>
                    <pre
                      v-if="cliActionOutput"
                      class="mono max-h-32 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-code-bg p-2.5 text-[10.5px] leading-6 text-text/85"
                      dir="ltr"
                    >{{ cliActionOutput }}</pre>
                  </div>

                  <!-- Conversation maintenance -->
                  <div class="mb-5 rounded-xl border border-border bg-panel2/40 p-3">
                    <div class="mb-2 text-xs font-semibold">Conversations maintenance</div>
                    <div class="mb-2 grid grid-cols-3 gap-2">
                      <input v-model="convOlderThan" placeholder="older than (30d)" class="mono rounded-md border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none" dir="ltr" />
                      <input v-model="convMinSize" placeholder="min size (50MB)" class="mono rounded-md border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none" dir="ltr" />
                      <input v-model.number="convKeepRecent" type="number" min="0" placeholder="keep recent" class="mono rounded-md border border-border bg-panel2 px-2 py-1.5 text-[11px] outline-none" dir="ltr" />
                    </div>
                    <div class="flex flex-wrap gap-1.5">
                      <button type="button" :disabled="!!cliActionBusy" class="rounded-md border border-border bg-panel px-2 py-1 text-[10.5px] text-muted hover:text-text disabled:opacity-40" @click="runCliSection('clean-preview', cleanConversationArgs(true))">Preview clean</button>
                      <button type="button" :disabled="!!cliActionBusy" class="rounded-md border border-danger/30 bg-danger-soft px-2 py-1 text-[10.5px] text-danger hover:bg-danger/20 disabled:opacity-40" @click="runCleanNow()">Clean now</button>
                      <button type="button" :disabled="!!cliActionBusy" class="rounded-md border border-border bg-panel px-2 py-1 text-[10.5px] text-muted hover:text-text disabled:opacity-40" @click="runCliSection('compact-preview', ['conversations', 'compact', '--dry-run'])">Preview compact</button>
                      <button type="button" :disabled="!!cliActionBusy" class="rounded-md border border-border bg-panel px-2 py-1 text-[10.5px] text-muted hover:text-text disabled:opacity-40" @click="runCliSection('compact-run', ['conversations', 'compact', '-y'])">Compact now</button>
                      <button type="button" :disabled="!!cliActionBusy" class="rounded-md border border-border bg-panel px-2 py-1 text-[10.5px] text-muted hover:text-text disabled:opacity-40" @click="undoCompact()">Undo compact</button>
                      <button type="button" :disabled="!!cliActionBusy" class="rounded-md border border-danger/30 bg-danger-soft px-2 py-1 text-[10.5px] text-danger hover:bg-danger/20 disabled:opacity-40" @click="deleteCompactBackups()">Delete backups</button>
                    </div>
                  </div>

                  <!-- agy permission rules (settings.json) -->
                  <div class="mb-5 rounded-xl border border-border bg-panel2/40 p-3">
                    <div class="mb-1 flex items-center justify-between gap-2">
                      <span class="text-xs font-semibold">{{ t('agyPermissionsTitle') }}</span>
                      <button
                        type="button"
                        class="rounded-md border border-border bg-panel px-2 py-1 text-[10.5px] text-muted hover:text-text"
                        @click="loadAgyPermissions()"
                      >
                        <RefreshCw class="h-3 w-3" :class="permLoading ? 'spin' : ''" />
                      </button>
                    </div>
                    <p class="mb-2 text-[11px] leading-5 text-muted">{{ t('agyPermissionsHint') }}</p>
                    <div v-if="permPath" class="mono mb-2 truncate text-[10px] text-muted" dir="ltr">{{ permPath }}</div>
                    <div class="mb-2 grid grid-cols-1 gap-2 sm:grid-cols-3">
                      <label class="text-[10.5px]">
                        <span class="mb-1 block font-medium text-success">allow</span>
                        <textarea v-model="permAllowText" rows="4" dir="ltr" class="mono w-full resize-y rounded-md border border-border bg-panel2 px-2 py-1.5 text-[10.5px] leading-5 outline-none focus:border-accent/50" placeholder="command(git status)"></textarea>
                      </label>
                      <label class="text-[10.5px]">
                        <span class="mb-1 block font-medium text-warn">ask</span>
                        <textarea v-model="permAskText" rows="4" dir="ltr" class="mono w-full resize-y rounded-md border border-border bg-panel2 px-2 py-1.5 text-[10.5px] leading-5 outline-none focus:border-accent/50" placeholder="command(rm *)"></textarea>
                      </label>
                      <label class="text-[10.5px]">
                        <span class="mb-1 block font-medium text-danger">deny</span>
                        <textarea v-model="permDenyText" rows="4" dir="ltr" class="mono w-full resize-y rounded-md border border-border bg-panel2 px-2 py-1.5 text-[10.5px] leading-5 outline-none focus:border-accent/50" placeholder="file(/etc/shadow)"></textarea>
                      </label>
                    </div>
                    <button
                      type="button"
                      :disabled="permSaving || permLoading"
                      class="rounded-lg bg-accent px-3 py-1.5 text-[11px] font-semibold text-[#0b1020] hover:bg-accent-strong disabled:opacity-40"
                      @click="saveAgyPermissions()"
                    >
                      {{ t('agyPermissionsSave') }}
                    </button>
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
                      v-if="cmdRunning"
                      class="flex flex-col gap-2 rounded-xl border border-border bg-code-bg p-3"
                    >
                      <div class="flex items-center gap-2">
                        <div class="skeleton h-2.5 w-24"></div>
                        <div class="skeleton ms-auto h-2.5 w-10"></div>
                      </div>
                      <div class="skeleton h-3 w-3/4"></div>
                      <div class="skeleton h-3 w-1/2"></div>
                      <div class="skeleton h-3 w-2/3"></div>
                    </div>
                    <div
                      v-else-if="cmdOut || cmdErr || cmdCode !== null"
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
                <div v-if="tab === 'about'" class="tab-panel max-w-xl">
                  <div class="mb-4 flex items-center gap-3">
                    <div class="flex h-11 w-11 items-center justify-center">
                      <img :src="logoUrl" alt="agy" class="h-11 w-11 object-contain" />
                    </div>
                    <div>
                      <div class="text-sm font-bold">agy desktop</div>
                      <div class="mono text-[11px] text-muted" dir="ltr">v0.7.6</div>
                    </div>
                  </div>
                  <p class="text-xs leading-7 text-muted">{{ t('aboutDesc') }}</p>
                  <div class="mt-4 rounded-xl border border-border bg-panel2/40 p-3">
                    <div class="flex flex-wrap items-center gap-2">
                      <button
                        type="button"
                        :disabled="updateCheckBusy"
                        class="inline-flex items-center gap-1.5 rounded-lg border border-border bg-panel2 px-2.5 py-1.5 text-[11px] text-muted hover:text-text disabled:opacity-50"
                        @click="runCheckUpdate()"
                      >
                        <RefreshCw class="h-3.5 w-3.5" :class="updateCheckBusy ? 'spin' : ''" />
                        {{ t('checkAppUpdate') }}
                      </button>
                      <div v-if="updateCheckBusy" class="skeleton h-3 w-28"></div>
                      <span v-else-if="appUpdate?.latest" class="text-[11px] text-muted" dir="ltr">
                        latest: {{ appUpdate.latest }}
                      </span>
                      <button
                        v-if="appUpdate?.updateAvailable"
                        type="button"
                        :disabled="appUpdating"
                        class="inline-flex items-center gap-1.5 rounded-lg bg-accent px-2.5 py-1.5 text-[11px] font-semibold text-[#0b1020] hover:bg-accent-strong disabled:opacity-50"
                        @click="installAppUpdate()"
                      >
                        <LoaderCircle v-if="appUpdating" class="spin h-3.5 w-3.5" />
                        {{ appUpdating ? t('appUpdateInstalling') : t('appUpdateButton') }}
                      </button>
                    </div>
                  </div>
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
