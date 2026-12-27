<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, watch } from 'vue'
import {
  GitBranch,
  X,
  CircleAlert,
  LogIn,
  RefreshCw,
  LoaderCircle,
  CircleCheck,
  Copy,
  Download,
  FileDiff,
  Plug,
  FolderTree,
  SquareTerminal,
  FolderKanban,
  Bell,
} from 'lucide-vue-next'
import Sidebar from './components/Sidebar.vue'
import ChatView from './components/ChatView.vue'
import ContextMeter from './components/ContextMeter.vue'
import Composer from './components/Composer.vue'
import SettingsModal from './components/SettingsModal.vue'
import ProjectModal from './components/ProjectModal.vue'
import PermissionsModal from './components/PermissionsModal.vue'
import AccountsModal from './components/AccountsModal.vue'
import ChangesDrawer from './components/ChangesDrawer.vue'
import McpDrawer from './components/McpDrawer.vue'
import FilesDrawer from './components/FilesDrawer.vue'
import TerminalPanel from './components/TerminalPanel.vue'
import WorktreeModal from './components/WorktreeModal.vue'
import WorkspaceDrawer from './components/WorkspaceDrawer.vue'
import CommandPalette from './components/CommandPalette.vue'
import AgentViewModal from './components/AgentViewModal.vue'
import TitleBar from './components/TitleBar.vue'
import ContextMenu from './components/ContextMenu.vue'
import {
  activeProject,
  agyError,
  agyOnline,
  appUpdate,
  appUpdating,
  closeCurrent,
  config,
  copyText,
  creating,
  disposeApp,
  forkCurrent,
  initApp,
  installAppUpdate,
  loadingSession,
  openLogin,
  accountsOpen,
  changesOpen,
  filesOpen,
  gitStatus,
  mcpData,
  mcpOpen,
  permissions,
  projectModalOpen,
  settingsOpen,
  stopPrompt,
  reconnectAgy,
  refreshStatus,
  running,
  snapshot,
  sessions,
  status,
  toasts,
  terminalOpen,
  toggleChanges,
  toggleWorkspacePanel,
  workspaceOpen,
  worktreeModalOpen,
  toggleFilesPanel,
  toggleMcpPanel,
  toggleTerminalPanel,
  unreadSessions,
  agentViewOpen,
  paletteOpen,
  toggleAgentView,
  displayProjectPath,
  sidebarCollapsed,
  runningSessions,
} from './lib/store'
import { t } from './lib/i18n'

const pageTitle = computed(() => {
  const snap = snapshot.value
  if (!snap) return t('newSession')
  const custom = config.value?.sessionTitles?.[snap.sessionId]
  if (custom) return custom
  let title = String(snap.title || '').trim()
  if (!title) {
    const item = sessions.value.find((s) => s.sessionId === snap.sessionId)
    title = String(item?.title || '').trim()
  }
  if (!title) {
    for (const msg of snap.messages || []) {
      if (msg?.role !== 'user') continue
      const text = String(msg.text || '').replace(/\s+/g, ' ').trim()
      if (text) {
        title = text.slice(0, 80)
        break
      }
    }
  }
  return title || t('newSession')
})

const unreadCount = computed(() => Object.keys(unreadSessions.value).length)
const changesCount = computed(() => {
  const g = gitStatus.value
  if (!g?.isRepo) return 0
  return Number(g.total ?? (g.staged?.length || 0) + (g.unstaged?.length || 0) + (g.untracked?.length || 0))
})
const mcpCount = computed(() => (mcpData.value?.servers || []).length)
const needsYouCount = computed(() => {
  const ids = new Set<string>([
    ...permissions.value.map((p) => p.sessionId),
    ...Object.keys(unreadSessions.value),
    ...Object.keys(runningSessions.value),
  ])
  return ids.size
})
watch(unreadCount, (n) => {
  document.title = n > 0 ? `(${n}) agy desktop` : 'agy desktop'
}, { immediate: true })

const taskbarBusy = computed(
  () =>
    creating.value ||
    running.value ||
    Object.values(runningSessions.value).some(Boolean),
)
watch(
  taskbarBusy,
  (busy) => {
    try {
      window.ipc?.postMessage(busy ? 'taskbar:busy' : 'taskbar:idle')
    } catch {
      /* ignore */
    }
  },
  { immediate: true },
)

function exportCurrentSession() {
  const snap = snapshot.value
  if (!snap) return
  const title = config.value?.sessionTitles?.[snap.sessionId] || snap.title || t('untitled')
  const lines: string[] = [`# ${title}`, '']
  for (const msg of snap.messages || []) {
    if (msg.role === 'user') {
      lines.push('## User', '')
      lines.push(msg.text || '', '')
      continue
    }
    lines.push('## agy', '')
    for (const part of msg.parts || []) {
      if (part.type === 'text') lines.push(part.text || '', '')
      else if (part.type === 'thought') lines.push(`> Thought: ${String(part.text || '').replace(/\n/g, ' ')}`, '')
      else if (part.type === 'error') lines.push(`> Error: ${part.message || ''}`, '')
      else if (part.type === 'tool') {
        const status = part.status || 'pending'
        const name = part.name || 'tool'
        const summary = part.title || part.rawInput?.CommandLine || part.rawInput?.Path || ''
        lines.push(`- **${name}** (${status}) ${summary}`)
        const texts = Array.isArray(part.content)
          ? part.content.filter((c: any) => c?.type === 'content' && c.content?.type === 'text').map((c: any) => c.content.text)
          : []
        if (texts.length) {
          lines.push('', '```', ...texts.join('\n').split('\n'), '```')
        }
        lines.push('')
      } else if (part.type === 'plan') {
        lines.push('### Plan', '')
        for (const e of part.entries || []) lines.push(`- [${e.status}] ${e.content}`)
        lines.push('')
      }
    }
  }
  const md = lines.join('\n')
  const blob = new Blob([md], { type: 'text/markdown;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = `${(title || 'session').replace(/[\\/:*?"<>|]+/g, '_').slice(0, 60)}.md`
  document.body.appendChild(a)
  a.click()
  a.remove()
  setTimeout(() => URL.revokeObjectURL(url), 2000)
}

async function copySessionId() {
  if (!snapshot.value?.sessionId) return
  const ok = await copyText(snapshot.value.sessionId)
  if (ok) toasts.value.push({ id: Date.now(), type: 'success', message: t('copied') })
}

function onGlobalKeydown(e: KeyboardEvent) {
  if (e.key !== 'Escape' || e.defaultPrevented) return
  if (!running.value) return
  if (
    settingsOpen.value ||
    projectModalOpen.value ||
    accountsOpen.value ||
    permissions.value.length > 0 ||
    changesOpen.value ||
    mcpOpen.value ||
    filesOpen.value ||
    worktreeModalOpen.value ||
    workspaceOpen.value ||
    paletteOpen.value ||
    agentViewOpen.value
  ) {
    return
  }
  e.preventDefault()
  void stopPrompt()
}

onMounted(() => {
  void initApp()
  window.addEventListener('keydown', onGlobalKeydown)
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKeydown)
  disposeApp()
})
</script>

<template>
  <div class="flex h-screen w-screen flex-col overflow-hidden bg-bg text-text">
    <TitleBar />

    <div class="flex min-h-0 min-w-0 flex-1 overflow-hidden">
      <div
        class="sidebar-shell"
        :class="{ 'sidebar-shell-collapsed': sidebarCollapsed }"
        :inert="sidebarCollapsed"
      >
        <Sidebar />
      </div>

      <main class="flex min-w-0 flex-1 flex-col">
      <!-- top banners -->
      <div
        v-if="status && !status.agyFound"
        class="flex items-center gap-2.5 border-b border-danger/25 bg-danger-soft px-4 py-2.5 text-xs text-danger"
      >
        <CircleAlert class="h-4 w-4 shrink-0" />
        <span class="min-w-0 flex-1 leading-6">{{ status.error || t('error') }}</span>
        <button
          type="button"
          class="rounded-lg border border-danger/30 px-2.5 py-1 text-[11px] hover:bg-danger/15"
          @click="refreshStatus()"
        >
          {{ t('refresh') }}
        </button>
      </div>

      <div
        v-else-if="status && !status.loggedIn"
        class="flex flex-wrap items-center gap-2.5 border-b border-warn/25 bg-warn/10 px-4 py-2.5 text-xs text-text"
      >
        <LogIn class="h-4 w-4 shrink-0 text-warn" />
        <div class="min-w-0 flex-1">
          <span class="font-semibold">{{ t('loginTitle') }}</span>
          <span class="ms-2 hidden text-[11px] text-muted md:inline">{{ t('loginDesc') }}</span>
        </div>
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-lg border border-accent/35 bg-accent-soft px-2.5 py-1.5 text-[11px] font-medium text-accent hover:bg-accent/20"
          @click="openLogin()"
        >
          <LogIn class="h-3.5 w-3.5" />
          {{ t('loginButton') }}
        </button>
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-lg border border-border bg-panel2 px-2.5 py-1.5 text-[11px] text-muted hover:text-text"
          @click="refreshStatus()"
        >
          <RefreshCw class="h-3.5 w-3.5" />
          {{ t('loginCheck') }}
        </button>
      </div>

      <div
        v-if="!agyOnline"
        class="flex items-center gap-2.5 border-b border-danger/30 bg-danger-soft px-4 py-2.5 text-xs text-danger"
      >
        <CircleAlert class="h-4 w-4 shrink-0" />
        <span class="min-w-0 flex-1 leading-6">{{ t('agyDisconnected') }} <span class="opacity-75">{{ agyError }}</span></span>
        <button
          type="button"
          class="rounded-lg border border-danger/30 px-2.5 py-1 text-[11px] hover:bg-danger/15"
          @click="reconnectAgy()"
        >
          {{ t('reconnect') }}
        </button>
      </div>

      <div
        v-if="appUpdate?.updateAvailable"
        class="flex flex-wrap items-center gap-2.5 border-b border-accent/30 bg-accent-soft px-4 py-2.5 text-xs text-text"
      >
        <span class="min-w-0 flex-1">{{ t('appUpdateAvailable', { version: appUpdate.latest }) }}</span>
        <button
          type="button"
          :disabled="appUpdating"
          class="inline-flex items-center gap-1.5 rounded-lg bg-accent px-2.5 py-1.5 text-[11px] font-semibold text-[#0b1020] hover:bg-accent-strong disabled:opacity-50"
          @click="installAppUpdate()"
        >
          <LoaderCircle v-if="appUpdating" class="spin h-3.5 w-3.5" />
          {{ appUpdating ? t('appUpdateInstalling') : t('appUpdateButton') }}
        </button>
      </div>

      <!-- header -->
      <header
        class="flex h-[54px] shrink-0 items-center justify-between gap-3 border-b border-border/70 bg-bg/80 px-5 backdrop-blur"
      >
        <div class="flex min-w-0 items-center gap-2.5">
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <template v-if="loadingSession">
                <div class="skeleton h-4 w-48"></div>
              </template>
              <template v-else>
                <h1 class="truncate text-sm font-semibold">{{ pageTitle }}</h1>
                <LoaderCircle v-if="running || creating" class="spin h-3.5 w-3.5 shrink-0 text-accent" />
              </template>
            </div>
            <div class="flex items-center gap-1.5 text-[10.5px] text-muted">
              <div v-if="loadingSession" class="skeleton h-2.5 w-40"></div>
              <span v-else class="truncate" dir="ltr">{{ displayProjectPath(activeProject) }}</span>
            </div>
          </div>
        </div>

        <div class="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            class="relative rounded-lg p-2 transition-colors"
            :class="
              agentViewOpen
                ? 'bg-panel2 text-text'
                : 'text-muted hover:bg-panel2 hover:text-text'
            "
            :title="t('agentViewTitle')"
            data-agent-view-button
            @click="toggleAgentView()"
          >
            <Bell class="h-3.5 w-3.5" />
            <span
              v-if="needsYouCount > 0"
              class="absolute -end-1 -top-1 flex h-4 min-w-4 items-center justify-center rounded-full bg-warn px-1 text-[9px] font-bold leading-none text-[#0b1020]"
            >{{ needsYouCount > 99 ? '99+' : needsYouCount }}</span>
          </button>
          <button
            v-if="activeProject"
            type="button"
            class="relative rounded-lg p-2 transition-colors"
            :class="
              mcpOpen
                ? 'bg-panel2 text-text'
                : 'text-muted hover:bg-panel2 hover:text-text'
            "
            :title="t('mcpTitle')"
            data-mcp-button
            @click="toggleMcpPanel()"
          >
            <Plug class="h-3.5 w-3.5" />
            <span
              v-if="mcpCount > 0"
              class="absolute -end-1 -top-1 flex h-4 min-w-4 items-center justify-center rounded-full bg-accent px-1 text-[9px] font-bold leading-none text-[#0b1020]"
            >{{ mcpCount > 99 ? '99+' : mcpCount }}</span>
          </button>
          <button
            v-if="activeProject"
            type="button"
            class="relative rounded-lg p-2 transition-colors"
            :class="
              changesOpen
                ? 'bg-panel2 text-text'
                : 'text-muted hover:bg-panel2 hover:text-text'
            "
            :title="t('changesTitle')"
            data-changes-button
            @click="toggleChanges()"
          >
            <FileDiff class="h-3.5 w-3.5" />
            <span
              v-if="changesCount > 0"
              class="absolute -end-1 -top-1 flex h-4 min-w-4 items-center justify-center rounded-full bg-accent px-1 text-[9px] font-bold leading-none text-[#0b1020]"
            >{{ changesCount > 99 ? '99+' : changesCount }}</span>
          </button>
          <button
            v-if="activeProject"
            type="button"
            class="rounded-lg p-2 transition-colors"
            :class="
              filesOpen
                ? 'bg-panel2 text-text'
                : 'text-muted hover:bg-panel2 hover:text-text'
            "
            :title="t('filesTitle')"
            data-files-button
            @click="toggleFilesPanel()"
          >
            <FolderTree class="h-3.5 w-3.5" />
          </button>
          <button
            v-if="activeProject"
            type="button"
            class="rounded-lg p-2 transition-colors"
            :class="
              terminalOpen
                ? 'bg-panel2 text-text'
                : 'text-muted hover:bg-panel2 hover:text-text'
            "
            :title="t('terminalTitle')"
            data-terminal-button
            @click="toggleTerminalPanel()"
          >
            <SquareTerminal class="h-3.5 w-3.5" />
          </button>
          <button
            v-if="activeProject"
            type="button"
            class="rounded-lg p-2 transition-colors"
            :class="
              workspaceOpen
                ? 'bg-panel2 text-text'
                : 'text-muted hover:bg-panel2 hover:text-text'
            "
            :title="t('workspaceTitle')"
            data-workspace-button
            @click="toggleWorkspacePanel()"
          >
            <FolderKanban class="h-3.5 w-3.5" />
          </button>
          <ContextMeter v-if="snapshot?.sessionId || loadingSession" compact />
          <template v-if="snapshot?.sessionId && !loadingSession">
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
              :title="t('exportMarkdown')"
              @click="exportCurrentSession()"
            >
              <Download class="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
              :title="t('copySessionId')"
              @click="copySessionId()"
            >
              <Copy class="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
              :title="t('fork')"
              @click="forkCurrent()"
            >
              <GitBranch class="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-danger-soft hover:text-danger"
              :title="t('closeSession')"
              @click="closeCurrent()"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </template>
        </div>
      </header>

        <ChatView />
        <TerminalPanel />
        <Composer />
      </main>
    </div>

    <!-- modals -->
    <ContextMenu />
    <PermissionsModal />
    <SettingsModal />
    <ProjectModal />
    <AccountsModal />
    <ChangesDrawer />
    <McpDrawer />
    <FilesDrawer />
    <WorktreeModal />
    <WorkspaceDrawer />
    <CommandPalette />
    <AgentViewModal />

    <!-- toasts -->
    <Teleport to="body">
      <div class="pointer-events-none fixed bottom-4 end-4 z-[100] flex flex-col gap-2">
        <TransitionGroup name="toast">
          <div
            v-for="toast in toasts"
            :key="toast.id"
            class="pointer-events-auto flex max-w-sm items-start gap-2 rounded-xl border px-3.5 py-2.5 text-xs leading-6 shadow-[var(--shadow)]"
            :class="{
              'border-accent/30 bg-panel text-text': toast.type === 'info',
              'border-danger/30 bg-panel text-danger': toast.type === 'error',
              'border-success/30 bg-panel text-success': toast.type === 'success',
            }"
            @click="toasts = toasts.filter((x) => x.id !== toast.id)"
          >
            <CircleCheck v-if="toast.type === 'success'" class="mt-0.5 h-3.5 w-3.5 shrink-0" />
            <CircleAlert v-else class="mt-0.5 h-3.5 w-3.5 shrink-0" />
            <span class="break-words">{{ toast.message }}</span>
          </div>
        </TransitionGroup>
      </div>
    </Teleport>
  </div>
</template>
