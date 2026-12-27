<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, watch } from 'vue'
import { X, RefreshCw, Bell, LoaderCircle, ShieldAlert, CircleAlert, MessageSquare } from 'lucide-vue-next'
import {
  agentViewData,
  agentViewError,
  agentViewLoading,
  agentViewOpen,
  displayProjectPath,
  openGlobalSession,
  permissions,
  refreshAgentView,
  sessionDisplayTitle,
  sessions,
  unreadSessions,
} from '../lib/store'
import { formatTime, t } from '../lib/i18n'

interface ViewRow {
  sessionId: string
  cwd: string
  title: string
  running: boolean
  pendingPermissions: number
  queuedCount: number
  unread: boolean
  error: string | null
  updatedAt?: number | string
  priority: number
}

const rows = computed<ViewRow[]>(() => {
  const byId = new Map<string, ViewRow>()
  for (const s of agentViewData.value || []) {
    const unread = !!unreadSessions.value[s.sessionId]
    const pending = Number(s.pendingPermissions || 0)
    const err = s.error ? String(s.error) : null
    const running = !!s.running
    const queuedCount = Number(s.queuedCount || 0)
    const priority = pending > 0 ? 4 : err ? 3 : running ? 2 : unread ? 1 : 0
    byId.set(s.sessionId, {
      sessionId: s.sessionId,
      cwd: s.cwd || '',
      title: sessionDisplayTitle(s.sessionId, s.title),
      running,
      pendingPermissions: pending,
      queuedCount,
      unread,
      error: err,
      updatedAt: s.updatedAt,
      priority,
    })
  }
  for (const p of permissions.value) {
    const existing = byId.get(p.sessionId)
    if (existing) {
      existing.pendingPermissions = Math.max(existing.pendingPermissions, 1)
      existing.priority = 4
    }
  }
  for (const id of Object.keys(unreadSessions.value)) {
    if (byId.has(id)) continue
    const found = sessions.value.find((s) => s.sessionId === id)
    byId.set(id, {
      sessionId: id,
      cwd: found?.cwd || '',
      title: sessionDisplayTitle(id, found?.title),
      running: false,
      pendingPermissions: 0,
      queuedCount: 0,
      unread: true,
      error: null,
      updatedAt: found?.updatedAt,
      priority: 1,
    })
  }
  return Array.from(byId.values())
    .filter((r) => r.priority > 0)
    .sort((a, b) => b.priority - a.priority)
})

function close() {
  agentViewOpen.value = false
}

async function openRow(row: ViewRow) {
  close()
  await openGlobalSession({ sessionId: row.sessionId, cwd: row.cwd || undefined })
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && agentViewOpen.value) close()
}

watch(agentViewOpen, (open) => {
  if (open) void refreshAgentView()
})
onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="agentViewOpen"
        class="fixed inset-0 z-[66] flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
        @mousedown.self="close()"
      >
        <div
          class="flex max-h-[80vh] w-full max-w-xl flex-col overflow-hidden rounded-2xl border border-border bg-panel shadow-[var(--shadow)]"
          data-agent-view-modal
        >
          <div class="flex items-center justify-between gap-2 border-b border-border/70 px-5 py-4">
            <div class="flex items-center gap-2.5">
              <div class="flex h-8 w-8 items-center justify-center rounded-xl bg-accent-soft text-accent">
                <Bell class="h-4 w-4" />
              </div>
              <div class="text-sm font-bold">{{ t('agentViewTitle') }}</div>
            </div>
            <div class="flex items-center gap-1">
              <button
                type="button"
                class="rounded-lg p-1.5 text-muted hover:bg-panel2 hover:text-text"
                :title="t('refresh')"
                @click="refreshAgentView()"
              >
                <RefreshCw class="h-3.5 w-3.5" :class="agentViewLoading ? 'spin' : ''" />
              </button>
              <button
                type="button"
                class="rounded-lg p-1.5 text-muted hover:bg-panel2 hover:text-text"
                @click="close()"
              >
                <X class="h-4 w-4" />
              </button>
            </div>
          </div>

          <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
            <div
              v-if="agentViewError"
              class="rounded-xl border border-danger/30 bg-danger-soft p-3 text-xs text-danger"
            >
              {{ agentViewError }}
            </div>
            <div
              v-else-if="rows.length === 0"
              class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-xs text-muted"
            >
              <Bell class="h-6 w-6 opacity-40" />
              <span>{{ t('agentViewEmpty') }}</span>
            </div>
            <div v-else class="flex flex-col gap-2">
              <button
                v-for="r in rows"
                :key="r.sessionId"
                type="button"
                class="flex w-full items-start gap-3 rounded-xl border border-border/70 bg-panel2/30 px-3 py-2.5 text-start transition-colors hover:border-accent/40 hover:bg-panel2/70"
                @click="openRow(r)"
              >
                <ShieldAlert v-if="r.pendingPermissions > 0" class="mt-0.5 h-4 w-4 shrink-0 text-warn" />
                <CircleAlert v-else-if="r.error" class="mt-0.5 h-4 w-4 shrink-0 text-danger" />
                <LoaderCircle v-else-if="r.running" class="spin mt-0.5 h-4 w-4 shrink-0 text-accent" />
                <MessageSquare v-else class="mt-0.5 h-4 w-4 shrink-0 text-accent" />
                <span class="min-w-0 flex-1">
                  <span class="flex flex-wrap items-center gap-1.5">
                    <span class="truncate text-xs font-semibold">{{ r.title }}</span>
                    <span v-if="r.pendingPermissions > 0" class="rounded bg-warn/15 px-1.5 py-0.5 text-[9.5px] font-medium text-warn">{{ t('agentViewNeedsYou') }}</span>
                    <span v-if="r.running" class="rounded bg-accent-soft px-1.5 py-0.5 text-[9.5px] font-medium text-accent">{{ t('agentViewRunning') }}</span>
                    <span v-if="r.unread" class="rounded bg-accent-soft px-1.5 py-0.5 text-[9.5px] font-medium text-accent">{{ t('agentViewUnread') }}</span>
                    <span v-if="r.error" class="rounded bg-danger-soft px-1.5 py-0.5 text-[9.5px] font-medium text-danger">{{ t('agentViewError') }}</span>
                    <span v-if="r.queuedCount > 0" class="rounded bg-panel2 px-1.5 py-0.5 text-[9.5px] text-muted">{{ t('agentViewQueued', { count: r.queuedCount }) }}</span>
                  </span>
                  <span class="mono mt-0.5 block truncate text-[10px] text-muted" dir="ltr">{{ displayProjectPath(r.cwd) }}</span>
                  <span v-if="r.error" class="mt-1 block truncate text-[10.5px] text-danger">{{ r.error }}</span>
                </span>
                <span v-if="r.updatedAt" class="shrink-0 text-[10px] text-muted">{{ formatTime(r.updatedAt) }}</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
