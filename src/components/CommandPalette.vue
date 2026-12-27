<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  Search,
  Plus,
  Settings,
  Users,
  GitFork,
  FileDiff,
  FolderTree,
  SquareTerminal,
  FolderKanban,
  Plug,
  Bell,
  FolderOpen,
  MessageSquare,
} from 'lucide-vue-next'
import {
  accountsOpen,
  activeProject,
  config,
  displayProjectPath,
  openGlobalSession,
  paletteOpen,
  projectModalOpen,
  selectProject,
  sessionDisplayTitle,
  sessions,
  settingsOpen,
  startNewDraft,
  toggleAgentView,
  toggleChanges,
  toggleFilesPanel,
  toggleMcpPanel,
  toggleTerminalPanel,
  toggleWorkspacePanel,
  worktreeModalOpen,
} from '../lib/store'
import { api } from '../lib/api'
import { t } from '../lib/i18n'

interface PaletteItem {
  key: string
  group: 'action' | 'project' | 'session'
  label: string
  meta?: string
  icon: any
  run: () => void | Promise<void>
}

const query = ref('')
const inputEl = ref<HTMLInputElement | null>(null)
const activeIdx = ref(0)
const globalHits = ref<{ sessionId: string; cwd?: string; title?: string }[]>([])
let timer: ReturnType<typeof setTimeout> | null = null
let seq = 0

function close() {
  paletteOpen.value = false
}

const actions = computed<PaletteItem[]>(() => [
  { key: 'act:new', group: 'action', label: t('newSession'), icon: Plus, run: () => startNewDraft() },
  { key: 'act:agentview', group: 'action', label: t('agentViewTitle'), icon: Bell, run: () => toggleAgentView() },
  { key: 'act:settings', group: 'action', label: t('settings'), icon: Settings, run: () => { settingsOpen.value = true } },
  { key: 'act:accounts', group: 'action', label: t('accountsTitle'), icon: Users, run: () => { accountsOpen.value = true } },
  { key: 'act:project', group: 'action', label: t('changeProject'), icon: FolderOpen, run: () => { projectModalOpen.value = true } },
  { key: 'act:worktree', group: 'action', label: t('newWorktree'), icon: GitFork, run: () => { worktreeModalOpen.value = true } },
  { key: 'act:changes', group: 'action', label: t('changesTitle'), icon: FileDiff, run: () => toggleChanges() },
  { key: 'act:files', group: 'action', label: t('filesTitle'), icon: FolderTree, run: () => toggleFilesPanel() },
  { key: 'act:terminal', group: 'action', label: t('terminalTitle'), icon: SquareTerminal, run: () => toggleTerminalPanel() },
  { key: 'act:workspace', group: 'action', label: t('workspaceTitle'), icon: FolderKanban, run: () => toggleWorkspacePanel() },
  { key: 'act:mcp', group: 'action', label: t('mcpTitle'), icon: Plug, run: () => toggleMcpPanel() },
])

const items = computed<PaletteItem[]>(() => {
  const q = query.value.trim().toLowerCase()
  const out: PaletteItem[] = []
  for (const a of actions.value) {
    if (!q || a.label.toLowerCase().includes(q)) out.push(a)
  }
  for (const p of config.value?.projects || []) {
    if (!q || p.toLowerCase().includes(q)) {
      const name = p.replace(/\/+$/, '').split('/').pop() || p
      out.push({
        key: `proj:${p}`,
        group: 'project',
        label: name,
        meta: displayProjectPath(p),
        icon: FolderOpen,
        run: () => { void selectProject(p) },
      })
    }
  }
  const seen = new Set<string>()
  for (const s of sessions.value) {
    const label = sessionDisplayTitle(s.sessionId, s.title)
    if (!q || label.toLowerCase().includes(q)) {
      seen.add(s.sessionId)
      out.push({
        key: `sess:${s.sessionId}`,
        group: 'session',
        label,
        meta: displayProjectPath(s.cwd || activeProject.value),
        icon: MessageSquare,
        run: () => { void openGlobalSession({ sessionId: s.sessionId, cwd: s.cwd || activeProject.value }) },
      })
    }
  }
  for (const s of globalHits.value) {
    if (seen.has(s.sessionId)) continue
    seen.add(s.sessionId)
    out.push({
      key: `gsess:${s.sessionId}`,
      group: 'session',
      label: sessionDisplayTitle(s.sessionId, s.title),
      meta: displayProjectPath(s.cwd),
      icon: MessageSquare,
      run: () => { void openGlobalSession({ sessionId: s.sessionId, cwd: s.cwd }) },
    })
  }
  return out.slice(0, 40)
})

function groupLabel(group: PaletteItem['group']): string {
  if (group === 'action') return t('paletteActions')
  if (group === 'project') return t('paletteProjects')
  return t('paletteSessions')
}

async function runItem(item: PaletteItem | undefined) {
  if (!item) return
  close()
  await item.run()
}

function onInputKeydown(e: KeyboardEvent) {
  if (e.isComposing) return
  const n = items.value.length
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    if (n) activeIdx.value = (activeIdx.value + 1) % n
  } else if (e.key === 'ArrowUp') {
    e.preventDefault()
    if (n) activeIdx.value = (activeIdx.value - 1 + n) % n
  } else if (e.key === 'Enter' && n) {
    e.preventDefault()
    void runItem(items.value[activeIdx.value])
  } else if (e.key === 'Escape') {
    e.preventDefault()
    close()
  }
}

watch(paletteOpen, (open) => {
  if (open) {
    query.value = ''
    globalHits.value = []
    activeIdx.value = 0
    nextTick(() => inputEl.value?.focus())
  } else {
    if (timer) {
      clearTimeout(timer)
      timer = null
    }
    seq++
    globalHits.value = []
  }
})

watch(query, (val) => {
  activeIdx.value = 0
  if (timer) {
    clearTimeout(timer)
    timer = null
  }
  const cur = ++seq
  const q = val.trim()
  if (!q) {
    globalHits.value = []
    return
  }
  timer = setTimeout(async () => {
    try {
      const res = await api.get(`/api/sessions/search?q=${encodeURIComponent(q)}`)
      if (cur !== seq || !paletteOpen.value) return
      globalHits.value = Array.isArray(res?.sessions) ? res.sessions : []
    } catch {
      if (cur === seq && paletteOpen.value) globalHits.value = []
    }
  }, 200)
})

watch(
  () => items.value.length,
  (n) => {
    if (activeIdx.value >= n) activeIdx.value = n ? n - 1 : 0
    if (activeIdx.value < 0) activeIdx.value = 0
  },
)

function onGlobalKey(e: KeyboardEvent) {
  const key = e.key.toLowerCase()
  if (key === 'escape' && paletteOpen.value) {
    e.preventDefault()
    close()
    return
  }
  // Use physical key codes so the shortcut also works on Persian/Arabic keyboard layouts.
  const ctrlK = (e.ctrlKey || e.metaKey) && !e.altKey && (e.code === 'KeyK' || key === 'k')
  const f1 = !e.ctrlKey && !e.metaKey && !e.altKey && (e.code === 'F1' || key === 'f1')
  if (ctrlK || f1) {
    const el = e.target instanceof Element ? e.target : null
    if (!paletteOpen.value && el?.closest('.xterm')) return
    e.preventDefault()
    paletteOpen.value = !paletteOpen.value
  }
}

onMounted(() => window.addEventListener('keydown', onGlobalKey))
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKey)
  if (timer) clearTimeout(timer)
})
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="paletteOpen"
        class="fixed inset-0 z-[72] flex items-start justify-center bg-black/55 px-4 pt-[12vh] backdrop-blur-[2px]"
        @mousedown.self="close()"
      >
        <div
          class="flex max-h-[68vh] w-full max-w-xl flex-col overflow-hidden rounded-2xl border border-border bg-panel shadow-[var(--shadow)]"
          data-command-palette
        >
          <div class="flex items-center gap-2.5 border-b border-border/70 px-4 py-3">
            <Search class="h-4 w-4 shrink-0 text-accent" />
            <input
              ref="inputEl"
              v-model="query"
              type="text"
              :placeholder="t('commandPalettePlaceholder')"
              class="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-muted/70"
              @keydown="onInputKeydown"
            />
            <kbd class="mono hidden rounded border border-border bg-panel2 px-1.5 py-0.5 text-[10px] text-muted sm:inline">Esc</kbd>
          </div>
          <div class="min-h-0 flex-1 overflow-y-auto p-2">
            <div v-if="items.length === 0" class="px-3 py-8 text-center text-xs text-muted">
              {{ t('commandPaletteEmpty') }}
            </div>
            <button
              v-for="(item, idx) in items"
              :key="item.key"
              type="button"
              class="flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-start text-xs transition-colors"
              :class="idx === activeIdx ? 'bg-accent-soft text-text' : 'text-text/85 hover:bg-panel2'"
              @mouseenter="activeIdx = idx"
              @click="runItem(item)"
            >
              <component :is="item.icon" class="h-3.5 w-3.5 shrink-0 text-muted" :class="idx === activeIdx ? 'text-accent' : ''" />
              <span class="min-w-0 flex-1 truncate font-medium">{{ item.label }}</span>
              <span v-if="item.meta" class="mono hidden max-w-[42%] truncate text-[10px] text-muted sm:inline" dir="ltr">{{ item.meta }}</span>
              <span class="shrink-0 rounded bg-panel2 px-1.5 py-0.5 text-[9.5px] text-muted">{{ groupLabel(item.group) }}</span>
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
