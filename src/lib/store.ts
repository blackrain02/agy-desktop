import { computed, ref } from 'vue'
import { api, connectEvents } from './api'
import type { Config, ModelInfo, Permission, SessionItem, Snapshot, StatusInfo } from './types'
import { addErrorPart, applyConfigEvent, applyUpdate, uid } from './reducer'
import { lang, t, isRtl } from './i18n'
import { playDoneDing, primeAudio } from './sound'
import { displayPath } from './context'

const FALLBACK_MODELS: ModelInfo[] = [
  { modelId: 'gemini-helium-high', name: 'Gemini Helium (High)' },
  { modelId: 'gemini-helium-xhigh', name: 'Gemini Helium (XHigh)' },
  { modelId: 'gemini-helium-medium', name: 'Gemini Helium (Medium)' },
  { modelId: 'gemini-helium-low', name: 'Gemini Helium (Low)' },
  { modelId: 'gemini-4-hydrogen-high', name: 'Gemini Hydrogen (High)' },
  { modelId: 'gemini-4-hydrogen-xhigh', name: 'Gemini Hydrogen (XHigh)' },
  { modelId: 'gemini-4-hydrogen-medium', name: 'Gemini Hydrogen (Medium)' },
  { modelId: 'gemini-4-hydrogen-low', name: 'Gemini Hydrogen (Low)' },
]

export const config = ref<Config | null>(null)
export const status = ref<StatusInfo | null>(null)
export const snapshot = ref<Snapshot | null>(null)
export const sessions = ref<SessionItem[]>([])
export const sessionsError = ref<string | null>(null)
export const permissions = ref<Permission[]>([])
export const availableModels = ref<ModelInfo[]>(FALLBACK_MODELS)
export const modelsError = ref<string | null>(null)
export const draftModel = ref<string | null>(FALLBACK_MODELS[0].modelId)
export const draftMode = ref<string>('default')
export const draftThought = ref<string>('high')
export const creating = ref(false)
export const loadingSession = ref(false)
export const sessionsLoading = ref(false)
export const modelsLoading = ref(false)
export const wsConnected = ref(false)
export const focusTick = ref(0)
export const settingsOpen = ref(false)
export const projectModalOpen = ref(false)
export const loginBusy = ref(false)
export const accountsOpen = ref(false)
export const accountsData = ref<any | null>(null)
export const accountsLoading = ref(false)
export const accountsError = ref<string | null>(null)
export const accountsActionBusy = ref<string | null>(null)
export const agyOnline = ref(true)
export const agyError = ref<string | null>(null)
export const queuedCounts = ref<Record<string, number>>({})
export const queuedItems = ref<Record<string, { id: string; text: string }[]>>({})
export const optimisticUserMessage = ref<{
  id: string
  role: 'user'
  text: string
  blocks: any[]
  parts: any[]
  createdAt: number
  sessionId?: string
  optimistic?: boolean
} | null>(null)

function clearOptimisticMessage(text?: string) {
  const current = optimisticUserMessage.value
  if (!current) return
  if (text !== undefined && current.text !== text) return
  optimisticUserMessage.value = null
}
export const unreadSessions = ref<Record<string, boolean>>({})
export const voiceLive = ref<{ level: number; text: string; language?: string | null; recording: boolean }>({
  level: 0,
  text: '',
  language: null,
  recording: false,
})
export const appUpdate = ref<any | null>(null)
export const appUpdating = ref(false)
export const contextLoading = ref(false)
export const changesOpen = ref(false)
export const gitStatus = ref<any | null>(null)
export const gitStatusLoading = ref(false)
export const gitStatusRefreshing = ref(false)
export const gitStatusError = ref<string | null>(null)
export const mcpOpen = ref(false)
export const mcpData = ref<any | null>(null)
export const mcpLoading = ref(false)
export const mcpError = ref<string | null>(null)
export const settingsAgyRequest = ref(false)
export const worktreeModalOpen = ref(false)
export const terminalOpen = ref(false)
export const filesOpen = ref(false)
export const composerInsert = ref<string | null>(null)
export const filesHasUnsaved = ref(false)
export const steeringSessions = ref<Record<string, string>>({})
export const workspaceOpen = ref(false)
export const workspaceData = ref<any | null>(null)
export const workspaceLoading = ref(false)
export const workspaceError = ref<string | null>(null)
export const filesOpenFileRequest = ref<string | null>(null)
export const paletteOpen = ref(false)
export const sidebarCollapsed = ref(false)
try {
  if (typeof localStorage !== 'undefined') {
    sidebarCollapsed.value = localStorage.getItem('agy-desktop.sidebar-collapsed') === '1'
  }
} catch {
  /* ignore */
}
export function toggleSidebar() {
  sidebarCollapsed.value = !sidebarCollapsed.value
  try {
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem('agy-desktop.sidebar-collapsed', sidebarCollapsed.value ? '1' : '0')
    }
  } catch {
    /* ignore */
  }
}
export const compactingSessions = ref<Record<string, boolean>>({})
export const agentViewOpen = ref(false)
export const agentViewData = ref<any[]>([])
export const agentViewLoading = ref(false)
export const agentViewError = ref<string | null>(null)

export async function refreshAgentView() {
  agentViewLoading.value = true
  try {
    const res = await api.get<any>('/api/agent-view')
    agentViewData.value = Array.isArray(res?.sessions) ? res.sessions : []
    agentViewError.value = null
  } catch (e: any) {
    agentViewError.value = e?.message || String(e)
  } finally {
    agentViewLoading.value = false
  }
}

export function toggleAgentView() {
  agentViewOpen.value = !agentViewOpen.value
  if (agentViewOpen.value) void refreshAgentView()
}

export function togglePalette() {
  paletteOpen.value = !paletteOpen.value
}

let hostCtxQueue: Record<string, any> = {}
let hostCtxTimer: ReturnType<typeof setTimeout> | null = null
export function updateHostContext(patch: Record<string, any>) {
  hostCtxQueue = { ...hostCtxQueue, ...patch }
  if (hostCtxTimer) clearTimeout(hostCtxTimer)
  hostCtxTimer = setTimeout(() => {
    const body = hostCtxQueue
    hostCtxQueue = {}
    hostCtxTimer = null
    void api.post('/api/host/context', body).catch(() => {})
  }, 250)
}

export async function refreshWorkspaceContext() {
  const cwd = activeProject.value
  if (!cwd) {
    workspaceData.value = null
    return
  }
  if (!workspaceData.value) workspaceLoading.value = true
  try {
    const res = await api.get<any>(`/api/workspace/context?cwd=${encodeURIComponent(cwd)}`)
    if (activeProject.value !== cwd) return
    workspaceData.value = res
    workspaceError.value = null
  } catch (e: any) {
    if (activeProject.value !== cwd) return
    workspaceError.value = e?.message || String(e)
  } finally {
    if (activeProject.value === cwd) workspaceLoading.value = false
  }
}

export function toggleWorkspacePanel() {
  workspaceOpen.value = !workspaceOpen.value
  if (workspaceOpen.value) void refreshWorkspaceContext()
}

export function openFileInFilesDrawer(path: string) {
  if (filesHasUnsaved.value && !confirm(t('unsavedChangesConfirm'))) return
  filesHasUnsaved.value = false
  filesOpenFileRequest.value = path
  filesOpen.value = true
}

function confirmProjectSwitch(): boolean {
  return !filesHasUnsaved.value || confirm(t('unsavedChangesConfirm'))
}

export function toggleTerminalPanel() {
  terminalOpen.value = !terminalOpen.value
}
export function toggleFilesPanel() {
  filesOpen.value = !filesOpen.value
}
export function insertComposerText(text: string) {
  composerInsert.value = text
  focusTick.value++
}

export async function createWorktreeSession(name?: string, branch?: string) {
  const cwd = activeProject.value
  if (!cwd) throw new Error('No project selected')
  const res = await api.post<any>('/api/worktrees', {
    cwd,
    name: name && name.trim() ? name.trim() : undefined,
    branch: branch && branch.trim() ? branch.trim() : undefined,
  })
  const switched = await addProject(res.path)
  return { ...res, switched }
}

export async function refreshMcp() {
  const cwd = activeProject.value
  if (!cwd) {
    mcpData.value = null
    return
  }
  if (!mcpData.value) mcpLoading.value = true
  try {
    const res = await api.get<any>(`/api/mcp?cwd=${encodeURIComponent(cwd)}`)
    if (activeProject.value !== cwd) return
    mcpData.value = res
    mcpError.value = null
  } catch (e: any) {
    if (activeProject.value !== cwd) return
    mcpError.value = e?.message || String(e)
  } finally {
    if (activeProject.value === cwd) mcpLoading.value = false
  }
}

export function toggleMcpPanel() {
  mcpOpen.value = !mcpOpen.value
  if (mcpOpen.value) void refreshMcp()
}

export async function refreshGitStatus() {
  const cwd = activeProject.value
  if (!cwd) {
    gitStatus.value = null
    return
  }
  if (!gitStatus.value) gitStatusLoading.value = true
  gitStatusRefreshing.value = true
  try {
    const res = await api.get<any>(`/api/git/status?cwd=${encodeURIComponent(cwd)}`)
    if (activeProject.value !== cwd) return
    gitStatus.value = res
    gitStatusError.value = null
  } catch (e: any) {
    if (activeProject.value !== cwd) return
    gitStatusError.value = e?.message || String(e)
  } finally {
    if (activeProject.value === cwd) {
      gitStatusLoading.value = false
      gitStatusRefreshing.value = false
    }
  }
}

export function toggleChanges() {
  changesOpen.value = !changesOpen.value
  if (changesOpen.value) void refreshGitStatus()
}

function resetGitStatus() {
  gitStatus.value = null
  gitStatusError.value = null
  gitStatusLoading.value = false
  gitStatusRefreshing.value = false
  void refreshGitStatus()
}

export const activeAccountName = computed(() => accountsData.value?.active || '')
export const activeAccountEmail = computed(() => {
  const data = accountsData.value
  if (!data?.active) return ''
  const found = (data.accounts || []).find((a: any) => a.name === data.active)
  return found?.email || data.active
})

export interface Toast {
  id: number
  type: 'info' | 'error' | 'success'
  message: string
}
export const toasts = ref<Toast[]>([])
let toastSeq = 1

export function toast(message: string, type: Toast['type'] = 'info') {
  const id = toastSeq++
  toasts.value.push({ id, type, message })
  setTimeout(() => {
    toasts.value = toasts.value.filter((x) => x.id !== id)
  }, 4200)
}

export const activeProject = computed(() => {
  const cfg = config.value
  if (!cfg) return ''
  return cfg.activeProject || cfg.projects[0] || ''
})

export const sortedSessions = computed(() =>
  [...sessions.value].sort((a, b) => {
    const ta = a.updatedAt ? new Date(a.updatedAt).getTime() : 0
    const tb = b.updatedAt ? new Date(b.updatedAt).getTime() : 0
    return tb - ta
  }),
)

export const running = computed(() => snapshot.value?.running ?? false)

export const cachedCommands = ref<{ name: string; description: string; input?: any }[]>([])

export const runningSessions = ref<Record<string, boolean>>({})

export function setSessionRunning(id: string, on: boolean) {
  if (!id) return
  const next = { ...runningSessions.value }
  if (on) next[id] = true
  else delete next[id]
  runningSessions.value = next
}

export function isSessionRunning(id: string): boolean {
  return !!runningSessions.value[id]
}

export function clearRunningSessions() {
  runningSessions.value = {}
}

function setQueued(id: string, count: number, items?: { id: string; text: string }[]) {
  const next = { ...queuedCounts.value }
  if (count > 0) next[id] = count
  else delete next[id]
  queuedCounts.value = next
  if (items) {
    const nextItems = { ...queuedItems.value }
    if (items.length) nextItems[id] = items
    else delete nextItems[id]
    queuedItems.value = nextItems
  }
}

export async function removeQueuedMessage(sessionId: string, itemId: string) {
  try {
    await api.post(`/api/sessions/${encodeURIComponent(sessionId)}/queue/remove`, { id: itemId })
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  }
}

export function clearUnread(id: string) {
  if (!unreadSessions.value[id]) return
  const next = { ...unreadSessions.value }
  delete next[id]
  unreadSessions.value = next
}

export function markUnread(id: string) {
  if (!id) return
  unreadSessions.value = { ...unreadSessions.value, [id]: true }
}

let reconnectTimer: ReturnType<typeof setTimeout> | null = null
async function scheduleReconnect() {
  if (reconnectTimer) return
  reconnectTimer = setTimeout(async () => {
    reconnectTimer = null
    if (agyOnline.value) return
    await refreshStatus()
    await refreshSessions()
    if (!agyOnline.value) void scheduleReconnect()
  }, 2500) as any
}

export async function reconnectAgy() {
  if (reconnectTimer) {
    clearTimeout(reconnectTimer)
    reconnectTimer = null
  }
  await refreshStatus()
  await refreshSessions()
  await refreshModels()
}

export async function checkAppUpdate(notifyNoUpdate = false) {
  try {
    const res = await api.post('/api/app/update/check', {})
    appUpdate.value = res
    if (notifyNoUpdate && !res.updateAvailable) toast(t('upToDate'), 'success')
  } catch (e: any) {
    if (notifyNoUpdate) toast(e?.message || String(e), 'error')
  }
}

export async function installAppUpdate() {
  const upd = appUpdate.value
  if (!upd?.assetUrl) return
  if (!upd?.checksumsUrl) {
    toast('Update checksums are unavailable for this release', 'error')
    return
  }
  appUpdating.value = true
  try {
    await api.post('/api/app/update/install', {
      assetUrl: upd.assetUrl,
      checksumsUrl: upd.checksumsUrl,
    })
    toast(t('appUpdateRestarting'), 'info')
  } catch (e: any) {
    appUpdating.value = false
    toast(e?.message || String(e), 'error')
  }
}

function applyEffects(cfg: Config | null) {
  if (!cfg) return
  lang.value = cfg.language === 'en' ? 'en' : 'fa'
  const root = document.documentElement
  root.lang = lang.value
  root.dir = isRtl.value ? 'rtl' : 'ltr'
  root.dataset.theme = cfg.theme === 'light' ? 'light' : 'dark'
  root.classList.toggle('dark', cfg.theme !== 'light')
  root.style.setProperty('--app-font-size', `${cfg.fontSize || 15}px`)
}

export function syncDraftFromConfig() {
  const cfg = config.value
  if (!cfg) return
  if (!snapshot.value) {
    draftModel.value = cfg.defaultModel || availableModels.value[0]?.modelId || FALLBACK_MODELS[0].modelId
    draftMode.value = cfg.defaultMode || 'default'
    draftThought.value = cfg.defaultThoughtLevel || 'high'
  }
}

export async function refreshStatus() {
  try {
    const prev = status.value?.loggedIn
    const st = await api.get<StatusInfo>('/api/status')
    status.value = st
    if (st.loggedIn && prev === false) {
      await Promise.all([refreshModels(), refreshSessions()])
    }
  } catch (e: any) {
    status.value = {
      loggedIn: false,
      version: '',
      agyPath: null,
      agyFound: false,
      error: e?.message || String(e),
      distro: '',
      home: '',
      platform: '',
    }
  }
}

export async function refreshModels() {
  const cwd = activeProject.value
  if (!cwd) return
  modelsLoading.value = true
  try {
    const res = await api.get(`/api/models?cwd=${encodeURIComponent(cwd)}`)
    if (res.error) {
      modelsError.value = res.error
      if (!availableModels.value.length) availableModels.value = FALLBACK_MODELS
    } else {
      modelsError.value = null
      if (Array.isArray(res.models) && res.models.length) {
        availableModels.value = res.models
      }
    }
  } catch (e: any) {
    modelsError.value = e?.message || String(e)
    availableModels.value = FALLBACK_MODELS
  } finally {
    modelsLoading.value = false
  }
  syncDraftFromConfig()
}

function snippetFromBlocks(blocks: any[]): string {
  return (blocks || [])
    .filter((b) => b?.type === 'text')
    .map((b) => String(b.text || ''))
    .join(' ')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, 80)
}

function snippetFromSnapshot(snap: any): string {
  if (snap?.title?.trim()) return String(snap.title).trim()
  const msgs = snap?.messages || []
  for (let i = msgs.length - 1; i >= 0; i--) {
    if (msgs[i]?.role === 'user') {
      const txt = String(msgs[i].text || '').replace(/\s+/g, ' ').trim()
      if (txt) return txt.slice(0, 80)
    }
  }
  return ''
}

function ensureSessionItem(id: string, title?: string, cwd?: string) {
  if (!id) return
  const project = cwd || activeProject.value
  if (!project) return
  const clean = (title || '').trim()
  const idx = sessions.value.findIndex((s) => s.sessionId === id)
  if (idx < 0) {
    sessions.value = [
      {
        sessionId: id,
        cwd: project,
        title: clean,
        updatedAt: new Date().toISOString(),
      },
      ...sessions.value,
    ]
    return
  }
  if (clean && !(sessions.value[idx].title || '').trim()) {
    const next = [...sessions.value]
    next[idx] = { ...next[idx], title: clean }
    sessions.value = next
  }
}

function updateSessionItemTitle(id: string, title: string) {
  const clean = (title || '').trim()
  if (!id || !clean) return
  ensureSessionItem(id)
  const idx = sessions.value.findIndex((s) => s.sessionId === id)
  if (idx < 0) return
  if (sessions.value[idx].title === clean) return
  const next = [...sessions.value]
  next[idx] = { ...next[idx], title: clean }
  sessions.value = next
}

export async function refreshSessions() {
  const cwd = activeProject.value
  if (!cwd) return
  sessionsError.value = null
  sessionsLoading.value = true
  try {
    const res = await api.get(`/api/sessions?cwd=${encodeURIComponent(cwd)}`)
    const fetched: SessionItem[] = Array.isArray(res.sessions) ? res.sessions : []
    const merged = fetched.slice()
    const cur = snapshot.value
    if (cur?.sessionId && (!cur.cwd || cur.cwd.replace(/\/+$/, '') === cwd.replace(/\/+$/, ''))) {
      const preview = snippetFromSnapshot(cur)
      const existing = merged.find((s) => s.sessionId === cur.sessionId)
      if (existing) {
        if (!(existing.title || '').trim() && preview) existing.title = preview
      } else {
        const prev = sessions.value.find((s) => s.sessionId === cur.sessionId)
        merged.unshift({
          sessionId: cur.sessionId,
          cwd: cur.cwd || cwd,
          title: preview || prev?.title || '',
          updatedAt: cur.updatedAt || prev?.updatedAt || Date.now(),
        })
      }
    }
    for (const prev of sessions.value) {
      if (
        isSessionRunning(prev.sessionId) &&
        prev.cwd?.replace(/\/+$/, '') === cwd.replace(/\/+$/, '') &&
        !merged.some((s) => s.sessionId === prev.sessionId)
      ) {
        merged.unshift(prev)
      }
    }
    sessions.value = merged
  } catch (e: any) {
    sessionsError.value = e?.message || String(e)
    sessions.value = []
  } finally {
    sessionsLoading.value = false
  }
}

export function startNewDraft() {
  optimisticUserMessage.value = null
  snapshot.value = null
  permissions.value = []
  contextLoading.value = false
  syncDraftFromConfig()
  focusTick.value++
}

export async function loadSession(sessionId: string, sessionCwd?: string) {
  const cwd = sessionCwd || activeProject.value
  if (!cwd) return
  optimisticUserMessage.value = null
  const previous = snapshot.value
  loadingSession.value = true
  permissions.value = []
  contextLoading.value = false
  snapshot.value = null
  try {
    const snap = await api.post<Snapshot>('/api/sessions/load', { cwd, sessionId })
    snapshot.value = snap
    clearUnread(snap.sessionId)
    setSessionRunning(snap.sessionId, !!snap.running)
    ensureSessionItem(snap.sessionId, snippetFromSnapshot(snap), snap.cwd || cwd)
    if (snap.commands?.length) cachedCommands.value = snap.commands
    if (snap.model) draftModel.value = snap.model
    if (snap.mode) draftMode.value = snap.mode
    if (snap.thoughtLevel) draftThought.value = snap.thoughtLevel
    if (snap.models?.length) availableModels.value = snap.models
    if (!snap.usage) {
      contextLoading.value = true
      void pollSessionUsage(snap.sessionId)
    }
  } catch (e: any) {
    snapshot.value = previous
    contextLoading.value = false
    toast(e?.message || String(e), 'error')
  } finally {
    loadingSession.value = false
  }
}

// agy sends usage_update a bit after session/load and there is a small race window
// where that event can arrive before the UI stores the loaded snapshot. Poll a few
// times as a safety net so the context meter always fills in for resumed sessions.
async function pollSessionUsage(sessionId: string) {
  try {
    for (let i = 0; i < 10; i++) {
      await new Promise((resolve) => setTimeout(resolve, 900))
      if (snapshot.value?.sessionId !== sessionId) return
      if (snapshot.value?.usage) return
      try {
        const live = await api.get<any>(`/api/sessions/${encodeURIComponent(sessionId)}`)
        if (snapshot.value?.sessionId !== sessionId) return
        if (live?.usage && snapshot.value) {
          snapshot.value.usage = live.usage
          return
        }
      } catch {
        // session may have been closed meanwhile
      }
    }
  } finally {
    if (snapshot.value?.sessionId === sessionId || !snapshot.value) {
      contextLoading.value = false
    }
  }
}

export async function openGlobalSession(item: { sessionId: string; cwd?: string }) {
  const cwd = item.cwd || activeProject.value
  if (!cwd) return
  if (cwd.replace(/\/+$/, '') !== activeProject.value.replace(/\/+$/, '')) {
    if (!confirmProjectSwitch()) return
    filesHasUnsaved.value = false
    const cfg = config.value
    const projects = cfg?.projects.includes(cwd) ? cfg.projects : [...(cfg?.projects || []), cwd]
    await patchConfig({ projects, activeProject: cwd })
    cachedCommands.value = []
    sessions.value = []
    startNewDraft()
    refreshSessions()
    refreshModels()
    resetGitStatus()
    mcpData.value = null
    void refreshMcp()
  }
  await loadSession(item.sessionId, cwd)
}

export async function ensureSession(): Promise<string> {
  if (snapshot.value?.sessionId) return snapshot.value.sessionId
  const cwd = activeProject.value
  if (!cwd) throw new Error('No project selected')
  creating.value = true
  try {
    const snap = await api.post<Snapshot>('/api/sessions/new', {
      cwd,
      model: draftModel.value || undefined,
      mode: draftMode.value || undefined,
      thoughtLevel: draftThought.value || undefined,
    })
    snapshot.value = snap
    clearUnread(snap.sessionId)
    ensureSessionItem(snap.sessionId, snippetFromSnapshot(snap), snap.cwd || cwd)
    if (snap.models?.length) availableModels.value = snap.models
    if (snap.commands?.length) cachedCommands.value = snap.commands
    refreshSessions()
    return snap.sessionId
  } finally {
    creating.value = false
  }
}

export async function sendPrompt(blocks: any[]) {
  if (!blocks.length) return
  if (creating.value || loadingSession.value) return
  primeAudio()
  const text = blocks
    .filter((b) => b?.type === 'text')
    .map((b) => String(b.text || ''))
    .join('\n')
  optimisticUserMessage.value = {
    id: `optimistic-${uid()}`,
    role: 'user',
    text,
    blocks,
    parts: [],
    createdAt: Date.now(),
    sessionId: snapshot.value?.sessionId,
    optimistic: true,
  }
  let sid = ''
  try {
    sid = await ensureSession()
    if (optimisticUserMessage.value) {
      optimisticUserMessage.value = { ...optimisticUserMessage.value, sessionId: sid }
    }
    ensureSessionItem(sid, snippetFromBlocks(blocks))
    setSessionRunning(sid, true)
    if (snapshot.value && snapshot.value.sessionId === sid) {
      snapshot.value.running = true
      snapshot.value.error = null
    }
    const res = await api.post(`/api/sessions/${sid}/prompt`, { blocks })
    if (res?.queued) setQueued(sid, res.count || 0)
    if (res?.queued || res?.interrupting) clearOptimisticMessage()
  } catch (e: any) {
    clearOptimisticMessage()
    if (sid) setSessionRunning(sid, false)
    if (snapshot.value) snapshot.value.running = false
    toast(e?.message || String(e), 'error')
    throw e
  }
}

export async function quickSend(text: string) {
  try {
    await sendPrompt([{ type: 'text', text }])
  } catch {
    /* toast already shown */
  }
}

export async function stopPrompt() {
  const snap = snapshot.value
  if (!snap?.sessionId) return
  try {
    await api.post(`/api/sessions/${snap.sessionId}/cancel`, {})
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  }
}

export async function setModel(value: string) {
  draftModel.value = value
  const snap = snapshot.value
  if (snap?.sessionId) {
    try {
      const out = await api.post(`/api/sessions/${snap.sessionId}/config`, { kind: 'model', value })
      applyConfigEvent(snap, out)
      const full = snapshot.value
      if (full && full.sessionId === snap.sessionId) applyConfigEvent(full, out)
    } catch (e: any) {
      toast(e?.message || String(e), 'error')
    }
  }
  await patchConfig({ defaultModel: value })
}

export async function setMode(value: string) {
  draftMode.value = value
  const snap = snapshot.value
  if (snap?.sessionId) {
    try {
      const out = await api.post(`/api/sessions/${snap.sessionId}/config`, { kind: 'mode', value })
      applyConfigEvent(snap, out)
    } catch (e: any) {
      toast(e?.message || String(e), 'error')
    }
  }
  await patchConfig({ defaultMode: value })
}

export async function setThought(value: string) {
  draftThought.value = value
  const snap = snapshot.value
  if (snap?.sessionId) {
    try {
      const out = await api.post(`/api/sessions/${snap.sessionId}/config`, { kind: 'thought', value })
      applyConfigEvent(snap, out)
    } catch (e: any) {
      toast(e?.message || String(e), 'error')
    }
  }
  await patchConfig({ defaultThoughtLevel: value })
}

export async function patchConfig(patch: Partial<Config> | Record<string, any>): Promise<Config | null> {
  try {
    const cfg = await api.patch<Config>('/api/config', patch)
    config.value = cfg
    applyEffects(cfg)
    if ('language' in patch) {
      // keep current snapshot intact
    }
    return cfg
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
    return null
  }
}

export async function selectProject(path: string): Promise<boolean> {
  if (!confirmProjectSwitch()) return false
  filesHasUnsaved.value = false
  await patchConfig({ activeProject: path })
  cachedCommands.value = []
  startNewDraft()
  sessions.value = []
  refreshSessions()
  refreshModels()
  resetGitStatus()
  mcpData.value = null
  void refreshMcp()
  workspaceData.value = null
  if (workspaceOpen.value) void refreshWorkspaceContext()
  return true
}

export async function addProject(path: string): Promise<boolean> {
  const cfg = config.value
  if (!cfg) return false
  if (!confirmProjectSwitch()) return false
  filesHasUnsaved.value = false
  cachedCommands.value = []
  const projects = cfg.projects.includes(path) ? cfg.projects : [...cfg.projects, path]
  await patchConfig({ projects, activeProject: path })
  startNewDraft()
  await refreshSessions()
  await refreshModels()
  resetGitStatus()
  mcpData.value = null
  void refreshMcp()
  return true
}

export async function removeProject(path: string) {
  const cfg = config.value
  if (!cfg) return
  if (cfg.activeProject === path && !confirmProjectSwitch()) return
  if (cfg.activeProject === path) filesHasUnsaved.value = false
  const projects = cfg.projects.filter((p) => p !== path)
  const active = cfg.activeProject === path ? projects[0] || null : cfg.activeProject
  await patchConfig({ projects, activeProject: active })
  if (cfg.activeProject === path) {
    startNewDraft()
    refreshSessions()
    refreshModels()
    resetGitStatus()
    mcpData.value = null
    void refreshMcp()
  }
}

export async function forkCurrent() {
  const snap = snapshot.value
  if (!snap?.sessionId) return
  try {
    const next = await api.post<Snapshot>(`/api/sessions/${snap.sessionId}/fork`, {})
    snapshot.value = next
    toast(t('fork'), 'success')
    refreshSessions()
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  }
}

export async function closeCurrent() {
  const snap = snapshot.value
  if (!snap?.sessionId) return
  try {
    await api.post(`/api/sessions/${snap.sessionId}/close`, {})
    startNewDraft()
    refreshSessions()
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  }
}

export async function respondPermission(id: string, optionId: string | null) {
  try {
    await api.post(`/api/permissions/${id}`, { optionId })
    permissions.value = permissions.value.filter((p) => p.id !== id)
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  }
}

export async function loadAccounts() {
  accountsLoading.value = true
  try {
    const data = await api.get('/api/accounts')
    accountsData.value = data
    accountsError.value = data?.error || null
  } catch (e: any) {
    accountsError.value = e?.message || String(e)
  } finally {
    accountsLoading.value = false
  }
}

export async function switchAccount(name: string) {
  accountsActionBusy.value = `switch:${name}`
  try {
    await api.post('/api/accounts/switch', { name })
    await loadAccounts()
    toast(t('accountSwitched', { name }), 'success')
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    accountsActionBusy.value = null
  }
}

export async function saveCurrentAccount(name?: string) {
  accountsActionBusy.value = 'save'
  try {
    await api.post('/api/accounts/save', { name: name || '' })
    await loadAccounts()
    toast(t('accountSaved'), 'success')
    return true
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
    return false
  } finally {
    accountsActionBusy.value = null
  }
}

export async function deleteSavedAccount(name: string) {
  if (!confirm(t('deleteAccountConfirm', { name }))) return
  accountsActionBusy.value = `delete:${name}`
  try {
    await api.post('/api/accounts/delete', { name })
    await loadAccounts()
    toast(t('accountDeleted'), 'success')
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    accountsActionBusy.value = null
  }
}

export async function refreshQuota() {
  accountsActionBusy.value = 'refresh'
  try {
    await api.post('/api/accounts/refresh', {})
    await loadAccounts()
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    accountsActionBusy.value = null
  }
}

export async function signInNewAccount() {
  if (!confirm(t('signInNewAccountConfirm'))) return
  accountsActionBusy.value = 'login'
  try {
    await api.post('/api/accounts/logout', {})
    await loadAccounts()
    await refreshStatus()
    await openLogin()
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    accountsActionBusy.value = null
  }
}

export function displayProjectPath(path?: string | null): string {
  return displayPath(path, status.value?.home)
}

export function sessionDisplayTitle(sessionId: string, originalTitle?: string | null): string {
  const custom = config.value?.sessionTitles?.[sessionId]
  if (custom) return custom
  return originalTitle || t('untitled')
}

export async function togglePinSession(sessionId: string) {
  const current = config.value?.pinnedSessions || []
  const next = current.includes(sessionId)
    ? current.filter((id) => id !== sessionId)
    : [...current, sessionId]
  await patchConfig({ pinnedSessions: next })
}

export async function renameSession(sessionId: string, title: string) {
  const map = { ...(config.value?.sessionTitles || {}) }
  const clean = title.trim()
  if (clean) map[sessionId] = clean
  else delete map[sessionId]
  const res = await patchConfig({ sessionTitles: map })
  if (res && snapshot.value?.sessionId === sessionId && clean) {
    snapshot.value.title = clean
  }
  if (res) toast(t('sessionRenamed'), 'success')
}

export async function compactSession(sessionId: string, cwd: string) {
  if (!sessionId || compactingSessions.value[sessionId]) return false
  compactingSessions.value = { ...compactingSessions.value, [sessionId]: true }
  try {
    const res = await api.post('/api/cli', {
      args: ['conversations', 'compact', '-y', sessionId],
      cwd,
    })
    if (res?.code && res.code !== 0) {
      toast(String(res.stderr || res.stdout || 'compact failed').trim(), 'error')
      return false
    }
    toast(t('compactDone'), 'success')
    return true
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
    return false
  } finally {
    const next = { ...compactingSessions.value }
    delete next[sessionId]
    compactingSessions.value = next
  }
}

export async function deleteSession(sessionId: string, cwd: string) {
  try {
    await api.post(`/api/sessions/${encodeURIComponent(sessionId)}/delete`, { cwd })
    const pins = (config.value?.pinnedSessions || []).filter((id) => id !== sessionId)
    const titles = { ...(config.value?.sessionTitles || {}) }
    delete titles[sessionId]
    await patchConfig({ pinnedSessions: pins, sessionTitles: titles })
    if (snapshot.value?.sessionId === sessionId) startNewDraft()
    setSessionRunning(sessionId, false)
    setQueued(sessionId, 0, [])
    clearUnread(sessionId)
    sessions.value = sessions.value.filter((s) => s.sessionId !== sessionId)
    await refreshSessions()
    toast(t('sessionDeleted'), 'success')
    return true
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
    return false
  }
}

export async function openLogin() {
  loginBusy.value = true
  try {
    await api.post('/api/login/open', {})
    toast(t('loginWorking'))
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    setTimeout(() => (loginBusy.value = false), 1500)
  }
}

export async function logout() {
  if (!confirm(t('logoutConfirm'))) return
  try {
    await api.post('/api/logout', {})
    await refreshStatus()
    toast(t('notLoggedIn'))
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  }
}

export async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    try {
      const ta = document.createElement('textarea')
      ta.value = text
      document.body.appendChild(ta)
      ta.select()
      document.execCommand('copy')
      document.body.removeChild(ta)
      return true
    } catch {
      return false
    }
  }
}

let wsStop: (() => void) | null = null

async function handleEvent(ev: any) {
  const snap = snapshot.value
  switch (ev.type) {
    case 'session/update':
      if (snap && ev.sessionId === snap.sessionId) {
        applyUpdate(snap, ev.update)
        if (ev.update?.sessionUpdate === 'usage_update') contextLoading.value = false
      }
      if (
        ev.update?.sessionUpdate === 'session_info_update' &&
        typeof ev.update.title === 'string' &&
        ev.update.title.trim()
      ) {
        updateSessionItemTitle(ev.sessionId, ev.update.title)
      }
      if (
        ev.update?.sessionUpdate === 'available_commands_update' &&
        Array.isArray(ev.update.availableCommands) &&
        ev.update.availableCommands.length
      ) {
        cachedCommands.value = ev.update.availableCommands
      }
      break
    case 'agy/status': {
      const st = ev.status
      if (st === 'ready') {
        agyOnline.value = true
        agyError.value = null
        if (reconnectTimer) {
          clearTimeout(reconnectTimer)
          reconnectTimer = null
        }
      } else if (st === 'offline' || st === 'error') {
        agyOnline.value = false
        agyError.value = ev.error || 'agy connection closed'
        void scheduleReconnect()
      }
      break
    }
    case 'session/steering':
      if (ev.sessionId) {
        clearOptimisticMessage(String(ev.text || ''))
        ensureSessionItem(ev.sessionId)
        const text = String(ev.text || '')
        steeringSessions.value = { ...steeringSessions.value, [ev.sessionId]: text }
        setTimeout(() => {
          if (steeringSessions.value[ev.sessionId] === text) {
            const next = { ...steeringSessions.value }
            delete next[ev.sessionId]
            steeringSessions.value = next
          }
        }, 4000)
      }
      break
    case 'session/queued':
      if (ev.sessionId) {
        setQueued(
          ev.sessionId,
          Number(ev.count || 0),
          Array.isArray(ev.items) ? ev.items : undefined,
        )
      }
      break
    case 'voice/live':
      voiceLive.value = {
        level: Number(ev.level || 0),
        text: String(ev.text || ''),
        language: ev.language ?? voiceLive.value.language,
        recording: !!ev.recording,
      }
      break
    case 'session/user_message': {
      const opt = optimisticUserMessage.value
      if (opt && String(ev.message?.text ?? '') === opt.text && (!opt.sessionId || opt.sessionId === ev.sessionId)) {
        clearOptimisticMessage()
      }
      if (snap && ev.sessionId === snap.sessionId && ev.message) {
        if (!snap.messages.some((m) => m.id === ev.message.id)) snap.messages.push(ev.message)
      }
      if (ev.message?.text) {
        ensureSessionItem(ev.sessionId, String(ev.message.text).replace(/\s+/g, ' ').trim().slice(0, 80))
        const steer = steeringSessions.value[ev.sessionId]
        if (steer && steer === String(ev.message.text)) {
          const next = { ...steeringSessions.value }
          delete next[ev.sessionId]
          steeringSessions.value = next
        }
      }
      break
    }
    case 'session/running':
      if (ev.running) ensureSessionItem(ev.sessionId)
      setSessionRunning(ev.sessionId, !!ev.running)
      if (snap && ev.sessionId === snap.sessionId) snap.running = !!ev.running
      break
    case 'session/prompt_done': {
      const opt = optimisticUserMessage.value
      if (opt && (!opt.sessionId || opt.sessionId === ev.sessionId)) clearOptimisticMessage()
      const wasRunning = isSessionRunning(ev.sessionId) || !!(snap && ev.sessionId === snap.sessionId && snap.running)
      setSessionRunning(ev.sessionId, false)
      if (snap && ev.sessionId === snap.sessionId) {
        snap.running = false
        snap.stopReason = ev.stopReason ?? null
        if (ev.error) addErrorPart(snap, ev.error)
        const lastAssistant = [...snap.messages].reverse().find((m) => m.role === 'assistant')
        if (lastAssistant) {
          if (typeof ev.durationMs === 'number') lastAssistant.durationMs = ev.durationMs
          if (ev.usage) lastAssistant.turnUsage = ev.usage
        }
      }
      if (wasRunning && config.value?.soundEnabled !== false) {
        playDoneDing()
      }
      const isActive = snapshot.value?.sessionId === ev.sessionId
      if (!isActive) markUnread(ev.sessionId)
      const hidden = typeof document !== 'undefined' && (document.hidden || !document.hasFocus())
      if (wasRunning && hidden) {
        const session = sessions.value.find((s) => s.sessionId === ev.sessionId)
        const title = sessionDisplayTitle(ev.sessionId, session?.title)
        void api
          .post('/api/notify', {
            title: t('sessionFinishedTitle'),
            body: t('sessionFinishedBody', { title }),
          })
          .catch(() => {})
      }
      refreshSessions()
      void refreshGitStatus()
      break
    }
    case 'session/config':
      if (snap && ev.sessionId === snap.sessionId) applyConfigEvent(snap, ev)
      break
    case 'sessions/changed':
      if (ev.cwd === activeProject.value) refreshSessions()
      break
    case 'permission/request':
      if (ev.permission && !permissions.value.some((p) => p.id === ev.permission.id)) {
        permissions.value.push(ev.permission)
      }
      break
    case 'permission/resolved':
      permissions.value = permissions.value.filter((p) => p.id !== ev.id)
      break
    case 'config/changed':
      if (ev.config) {
        config.value = ev.config as Config
        applyEffects(config.value)
      }
      loadAccounts()
      break
    case 'accounts/changed':
      void loadAccounts()
      if (ev.reset) {
        clearRunningSessions()
        startNewDraft()
        refreshStatus()
        refreshSessions()
        refreshModels()
      }
      break
    case 'lagged':
      if (snap?.sessionId) {
        try {
          const fresh = await api.get<Snapshot>(`/api/sessions/${snap.sessionId}`)
          snapshot.value = fresh
        } catch {
          /* ignore */
        }
      }
      refreshSessions()
      break
    default:
      break
  }
}

export async function initApp() {
  try {
    const cfg = await api.get<Config>('/api/config')
    config.value = cfg
    applyEffects(cfg)
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
    return
  }
  syncDraftFromConfig()
  wsStop = connectEvents(
    (ev) => {
      void handleEvent(ev)
    },
    (connected) => {
      wsConnected.value = connected
    },
  )
  await refreshStatus()
  await Promise.all([refreshSessions(), refreshModels(), loadAccounts()])
  void refreshGitStatus()
  void refreshMcp()
  void checkAppUpdate(false)
}

export function disposeApp() {
  if (wsStop) wsStop()
  wsStop = null
  if (reconnectTimer) {
    clearTimeout(reconnectTimer)
    reconnectTimer = null
  }
}
