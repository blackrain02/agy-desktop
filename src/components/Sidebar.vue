<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import {
  Plus,
  Settings,
  FolderOpen,
  MessageSquare,
  Search,
  RefreshCw,
  LogIn,
  Trash2,
  CircleAlert,
  Users,
  Pin,
  Pencil,
  LoaderCircle,
  GitFork,
  ChevronDown,
  Minimize2,
} from 'lucide-vue-next'
import {
  accountsOpen,
  activeAccountName,
  activeProject,
  compactSession,
  compactingSessions,
  config,
  deleteSession,
  isSessionRunning,
  loadSession,
  loadingSession,
  openGlobalSession,
  projectModalOpen,
  refreshSessions,
  refreshStatus,
  renameSession,
  sessionDisplayTitle,
  sessions,
  sessionsError,
  sessionsLoading,
  settingsOpen,
  snapshot,
  sortedSessions,
  startNewDraft,
  status,
  togglePinSession,
  unreadSessions,
  worktreeModalOpen,
} from '../lib/store'
import { api } from '../lib/api'
import { formatTime, t } from '../lib/i18n'
import logoUrl from '../assets/antigravity-logo.svg'

const search = ref('')
const editingId = ref<string | null>(null)
const editTitle = ref('')
const globalResults = ref<any[]>([])
const globalSearching = ref(false)
let searchTimer: ReturnType<typeof setTimeout> | null = null
let searchSeq = 0

watch(search, (val) => {
  const q = val.trim()
  if (searchTimer) clearTimeout(searchTimer)
  if (!q) {
    globalResults.value = []
    globalSearching.value = false
    return
  }
  globalSearching.value = true
  const seq = ++searchSeq
  searchTimer = setTimeout(async () => {
    try {
      const res = await api.get(`/api/sessions/search?q=${encodeURIComponent(q)}`)
      if (seq !== searchSeq) return
      const localIds = new Set(sessions.value.map((s) => s.sessionId))
      const activeCwd = (activeProject.value || '').replace(/\/+$/, '')
      globalResults.value = (Array.isArray(res.sessions) ? res.sessions : []).filter(
        (s: any) =>
          !localIds.has(s.sessionId) &&
          (!s.cwd || String(s.cwd).replace(/\/+$/, '') !== activeCwd),
      )
    } catch {
      if (seq === searchSeq) globalResults.value = []
    } finally {
      if (seq === searchSeq) globalSearching.value = false
    }
  }, 220)
})

async function openGlobalSessionFromSearch(s: any) {
  const id = s?.sessionId
  const cwd = s?.cwd
  search.value = ''
  if (id) await openGlobalSession({ sessionId: id, cwd })
}

onBeforeUnmount(() => {
  if (searchTimer) clearTimeout(searchTimer)
})

function basename(path: string): string {
  if (!path) return ''
  const clean = path.replace(/\/+$/, '')
  const parts = clean.split('/')
  return parts[parts.length - 1] || path
}

function titleOf(s: { sessionId: string; title?: string }): string {
  return sessionDisplayTitle(s.sessionId, s.title)
}

function isPinned(id: string): boolean {
  return (config.value?.pinnedSessions || []).includes(id)
}

const ordered = computed(() => {
  const q = search.value.trim().toLowerCase()
  const arr = sortedSessions.value.filter((s) => !q || titleOf(s).toLowerCase().includes(q))
  return [...arr].sort((a, b) => {
    const pa = isPinned(a.sessionId) ? 1 : 0
    const pb = isPinned(b.sessionId) ? 1 : 0
    return pb - pa
  })
})

const activeId = computed(() => snapshot.value?.sessionId || '')

function startRename(s: { sessionId: string; title?: string }) {
  editingId.value = s.sessionId
  editTitle.value = config.value?.sessionTitles?.[s.sessionId] || s.title || ''
  nextTick(() => {
    const el = document.querySelector<HTMLInputElement>('[data-rename-input]')
    el?.focus()
    el?.select()
  })
}

function cancelRename() {
  editingId.value = null
  editTitle.value = ''
}

async function commitRename(s: { sessionId: string; title?: string }) {
  if (editingId.value !== s.sessionId) return
  const value = editTitle.value.trim()
  editingId.value = null
  const current = config.value?.sessionTitles?.[s.sessionId] || s.title || ''
  if (value === current) return
  await renameSession(s.sessionId, value)
}

async function togglePin(s: { sessionId: string }) {
  await togglePinSession(s.sessionId)
}

async function removeSession(s: { sessionId: string; title?: string }) {
  const title = titleOf(s)
  if (!confirm(t('deleteSessionConfirm', { title }))) return
  await deleteSession(s.sessionId, activeProject.value)
}

async function runCompactSession(s: { sessionId: string }) {
  await compactSession(s.sessionId, activeProject.value)
}
</script>

<template>
  <aside class="flex h-full w-[282px] shrink-0 flex-col border-e border-border bg-panel">
    <!-- brand -->
    <div class="flex items-center justify-between px-4 pb-2 pt-4">
      <div class="flex h-9 w-9 shrink-0 items-center justify-center" title="agy desktop">
        <img :src="logoUrl" alt="agy" class="h-9 w-9 object-contain" />
      </div>
      <button
        type="button"
        class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
        :title="t('settings')"
        @click="settingsOpen = true"
      >
        <Settings class="h-4 w-4" />
      </button>
    </div>

    <!-- new session + project switcher -->
    <div class="relative px-3 pb-3 pt-1">
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          class="flex shrink-0 items-center justify-center gap-1 rounded-xl border border-accent/35 bg-accent-soft px-2.5 py-2 text-[11px] font-semibold text-accent transition-colors hover:bg-accent/20"
          @click="startNewDraft()"
        >
          <Plus class="h-3.5 w-3.5" />
          {{ t('newSession') }}
        </button>
        <button
          type="button"
          class="flex min-w-0 flex-1 items-center gap-1.5 rounded-xl border border-border bg-panel2/60 px-2.5 py-2 text-start transition-colors hover:bg-panel2"
          :title="t('changeProject')"
          @click="projectModalOpen = true"
        >
          <FolderOpen class="h-3.5 w-3.5 shrink-0 text-accent" />
          <span class="min-w-0 flex-1 truncate text-[11px] font-semibold">{{
            basename(activeProject) || t('project')
          }}</span>
          <ChevronDown class="h-3 w-3 shrink-0 text-muted" />
        </button>
        <button
          type="button"
          class="flex shrink-0 items-center justify-center rounded-xl border border-border bg-panel2/60 p-2 text-muted transition-colors hover:border-accent/35 hover:text-accent"
          :title="t('newWorktree')"
          data-worktree-button
          @click="worktreeModalOpen = true"
        >
          <GitFork class="h-3.5 w-3.5" />
        </button>
      </div>
    </div>

    <!-- sessions -->
    <div class="flex min-h-0 flex-1 flex-col">
      <div class="flex items-center justify-between px-4 pb-2">
        <span class="text-[11px] font-semibold uppercase tracking-wider text-muted">
          {{ t('sessions') }}
        </span>
        <button
          type="button"
          class="rounded-md p-1.5 text-muted transition-colors hover:bg-panel2 hover:text-text"
          :title="t('refresh')"
          @click="refreshSessions()"
        >
          <RefreshCw class="h-3.5 w-3.5" />
        </button>
      </div>
      <div class="px-3 pb-2">
        <div class="relative">
          <Search class="absolute start-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-muted" />
          <input
            v-model="search"
            type="text"
            :placeholder="t('searchSessions')"
            class="w-full rounded-lg border border-border bg-panel2/50 py-1.5 pe-2.5 ps-8 text-xs outline-none placeholder:text-muted/70 focus:border-accent/50"
          />
        </div>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        <div v-if="sessionsLoading && sortedSessions.length === 0" class="px-1 pt-1">
          <div v-for="i in 5" :key="i" class="mb-1 flex items-start gap-2.5 px-2.5 py-2">
            <div class="skeleton mt-0.5 h-3.5 w-3.5 shrink-0 rounded-md"></div>
            <div class="min-w-0 flex-1">
              <div class="skeleton h-3" :style="{ width: 55 + ((i * 17) % 35) + '%' }"></div>
              <div class="skeleton mt-1.5 h-2 w-1/3"></div>
            </div>
          </div>
        </div>
        <div
          v-else-if="sessionsError"
          class="mx-2 mt-1 flex items-start gap-2 rounded-lg border border-danger/30 bg-danger-soft p-2.5 text-[11px] leading-5 text-danger"
        >
          <CircleAlert class="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span class="break-words">{{ sessionsError }}</span>
        </div>
        <div
          v-else-if="ordered.length === 0 && !search.trim()"
          class="flex flex-col items-center gap-1 px-4 py-10 text-center text-xs text-muted"
        >
          <MessageSquare class="mb-1 h-5 w-5 opacity-50" />
          <div class="font-medium">{{ t('noSessions') }}</div>
          <div class="text-[11px] opacity-80">{{ t('noSessionsHint') }}</div>
        </div>

        <div
          v-for="s in ordered"
          :key="s.sessionId"
          class="group relative mb-0.5 rounded-lg transition-colors"
          :class="s.sessionId === activeId ? 'bg-accent-soft text-text' : 'text-text/85 hover:bg-panel2'"
        >
          <div v-if="editingId === s.sessionId" class="flex items-center gap-2 px-2.5 py-1.5">
            <MessageSquare class="h-3.5 w-3.5 shrink-0 text-accent" />
            <input
              v-model="editTitle"
              data-rename-input
              type="text"
              :placeholder="t('renameSessionPrompt')"
              class="min-w-0 flex-1 rounded-md border border-accent/50 bg-panel px-2 py-1 text-xs outline-none"
              @click.stop
              @keydown.enter.prevent="commitRename(s)"
              @keydown.esc.prevent="cancelRename()"
              @blur="commitRename(s)"
            />
          </div>
          <template v-else>
            <button
              type="button"
              :disabled="loadingSession"
              class="flex w-full items-start gap-2.5 rounded-lg px-2.5 py-2 pe-2 text-start disabled:opacity-60"
              @click="loadSession(s.sessionId)"
            >
              <MessageSquare
                class="mt-0.5 h-3.5 w-3.5 shrink-0"
                :class="s.sessionId === activeId ? 'text-accent' : 'text-muted'"
              />
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5">
                  <Pin
                    v-if="isPinned(s.sessionId)"
                    class="h-3 w-3 shrink-0 fill-current text-accent"
                  />
                  <span
                    class="min-w-0 flex-1 truncate text-xs font-medium"
                    :class="unreadSessions[s.sessionId] && !isSessionRunning(s.sessionId) ? 'font-semibold text-text' : ''"
                  >{{ titleOf(s) }}</span>
                  <LoaderCircle
                    v-if="isSessionRunning(s.sessionId)"
                    class="spin h-3.5 w-3.5 shrink-0 text-accent"
                    :title="t('working')"
                  />
                  <span
                    v-else-if="unreadSessions[s.sessionId]"
                    class="h-2 w-2 shrink-0 rounded-full bg-accent"
                    :title="t('sessionFinishedTitle')"
                  ></span>
                </div>
                <div class="mt-0.5 truncate text-[10.5px] text-muted">
                  {{ formatTime(s.updatedAt) }}
                </div>
              </div>
            </button>
            <div
              class="absolute bottom-1.5 end-1 flex items-center gap-0.5 rounded-lg border border-border/70 bg-panel/95 p-0.5 opacity-0 shadow-sm transition-opacity focus-within:opacity-100 group-hover:opacity-100"
            >
              <button
                type="button"
                class="rounded-md p-1 text-muted transition-colors hover:bg-panel3 hover:text-accent"
                :class="isPinned(s.sessionId) ? 'text-accent' : ''"
                :title="isPinned(s.sessionId) ? t('unpin') : t('pin')"
                @click.stop="togglePin(s)"
              >
                <Pin class="h-3 w-3" :class="isPinned(s.sessionId) ? 'fill-current' : ''" />
              </button>
              <button
                type="button"
                class="rounded-md p-1 text-muted transition-colors hover:bg-panel3 hover:text-text"
                :title="t('rename')"
                @click.stop="startRename(s)"
              >
                <Pencil class="h-3 w-3" />
              </button>
              <button
                type="button"
                class="rounded-md p-1 text-muted transition-colors hover:bg-panel3 hover:text-text disabled:cursor-not-allowed disabled:opacity-35 disabled:hover:bg-transparent disabled:hover:text-muted"
                :title="isSessionRunning(s.sessionId) ? t('compactSessionIdleOnly') : t('compactSession')"
                :disabled="isSessionRunning(s.sessionId) || !!compactingSessions[s.sessionId]"
                @click.stop="runCompactSession(s)"
              >
                <LoaderCircle v-if="compactingSessions[s.sessionId]" class="spin h-3 w-3" />
                <Minimize2 v-else class="h-3 w-3" />
              </button>
              <button
                type="button"
                class="rounded-md p-1 text-muted transition-colors hover:bg-danger-soft hover:text-danger"
                :title="t('deleteSession')"
                @click.stop="removeSession(s)"
              >
                <Trash2 class="h-3 w-3" />
              </button>
            </div>
          </template>
        </div>

        <!-- global search results from other projects -->
        <div v-if="search.trim()">
          <div
            v-if="globalSearching && globalResults.length === 0"
            class="flex flex-col gap-1.5 px-2 pt-2"
          >
            <div v-for="i in 2" :key="i" class="flex items-start gap-2.5 px-1 py-1.5">
              <div class="skeleton mt-0.5 h-3.5 w-3.5 shrink-0 rounded-md"></div>
              <div class="min-w-0 flex-1">
                <div class="skeleton h-3 w-2/3"></div>
                <div class="skeleton mt-1.5 h-2 w-1/2"></div>
              </div>
            </div>
          </div>
          <template v-else-if="globalResults.length">
            <div
              class="mb-1 flex items-center justify-between px-2.5 pb-1 pt-2 text-[10.5px] font-semibold uppercase tracking-wider text-muted"
            >
              <span>{{ t('otherProjectsSessions') }}</span>
              <span class="mono">{{ globalResults.length }}</span>
            </div>
            <button
              v-for="s in globalResults"
              :key="'global:' + s.sessionId"
              type="button"
              class="mb-0.5 flex w-full items-start gap-2.5 rounded-lg px-2.5 py-2 text-start text-text/85 transition-colors hover:bg-panel2"
              @click="openGlobalSessionFromSearch(s)"
            >
              <MessageSquare class="mt-0.5 h-3.5 w-3.5 shrink-0 text-muted" />
              <span class="min-w-0 flex-1">
                <span class="block truncate text-xs font-medium">{{ titleOf(s) }}</span>
                <span class="mono mt-0.5 block truncate text-[10px] text-muted" dir="ltr">{{ s.cwd || '' }}</span>
              </span>
            </button>
          </template>
          <div
            v-else-if="!globalSearching && ordered.length === 0"
            class="flex flex-col items-center gap-1 px-4 py-8 text-center text-xs text-muted"
          >
            <MessageSquare class="mb-1 h-5 w-5 opacity-50" />
            <div class="font-medium">{{ t('noSearchResults') }}</div>
          </div>
        </div>
      </div>
    </div>

    <!-- footer -->
    <div class="border-t border-border p-3">
      <button
        v-if="status && !status.loggedIn"
        type="button"
        class="mb-2 flex w-full items-center gap-2 rounded-xl border border-danger/25 bg-danger-soft px-3 py-2 text-start text-[11px] text-danger transition-colors hover:bg-danger/15"
        @click="refreshStatus()"
      >
        <LogIn class="h-3.5 w-3.5 shrink-0" />
        <span class="min-w-0 flex-1 truncate font-medium">{{ t('notLoggedIn') }} · {{ t('loginCheck') }}</span>
      </button>
      <div v-else-if="status" class="mb-2 flex items-center justify-between gap-2 px-1 text-[11px] text-muted">
        <span class="flex items-center gap-1.5">
          <span class="h-1.5 w-1.5 rounded-full bg-success" />
          {{ t('loggedIn') }}
        </span>
        <span class="mono text-[10px]" dir="ltr">v{{ status.version }}</span>
      </div>
      <button
        type="button"
        class="mb-2 flex w-full items-center gap-2 rounded-xl border border-border bg-panel2/40 px-3 py-2 text-start transition-colors hover:bg-panel2"
        :title="t('accountsTitle')"
        @click="accountsOpen = true"
      >
        <Users class="h-3.5 w-3.5 shrink-0 text-accent" />
        <span class="min-w-0 flex-1 truncate text-[11px] font-medium" dir="ltr">{{
          activeAccountName || t('accounts')
        }}</span>
        <span class="shrink-0 text-[10px] text-muted">{{ t('switchAccount') }}</span>
      </button>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border bg-panel2/50 px-2.5 py-1.5 text-[11px] text-muted transition-colors hover:bg-panel2 hover:text-text"
          @click="settingsOpen = true"
        >
          <Settings class="h-3.5 w-3.5" />
          {{ t('settings') }}
        </button>
      </div>
    </div>
  </aside>
</template>
