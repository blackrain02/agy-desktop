<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, watch } from 'vue'
import {
  X,
  RefreshCw,
  FolderKanban,
  FileText,
  Sparkles,
  Plug,
  FileDiff,
  FolderTree,
  CircleCheck,
  CircleAlert,
} from 'lucide-vue-next'
import {
  activeProject,
  displayProjectPath,
  changesOpen,
  filesOpen,
  openFileInFilesDrawer,
  refreshWorkspaceContext,
  snapshot,
  workspaceData,
  workspaceError,
  workspaceLoading,
  workspaceOpen,
} from '../lib/store'
import { t } from '../lib/i18n'

const data = computed<any>(() => workspaceData.value)
const files = computed<any[]>(() => data.value?.files || [])
const skills = computed<any[]>(() => data.value?.skills || [])
const mcpServers = computed<any[]>(() => data.value?.mcp?.servers || [])
const git = computed<any>(() => data.value?.git || null)
const changedFiles = computed<any[]>(() => {
  const g = git.value
  if (!g?.isRepo) return []
  const out: { path: string; status: string; group: string }[] = []
  for (const f of g.staged || []) out.push({ ...f, group: 'staged' })
  for (const f of g.unstaged || []) out.push({ ...f, group: 'unstaged' })
  for (const f of g.untracked || []) out.push({ ...f, group: 'untracked' })
  return out
})

const SUBAGENT_TOOLS = new Set([
  'invoke_subagent',
  'manage_subagents',
  'manage_task',
  'schedule',
  'run_workflow',
])
const subagentsAndTasks = computed(() => {
  const msgs = snapshot.value?.messages || []
  const out: { id: string; name: string; label: string; status: string }[] = []
  for (const m of msgs) {
    for (const p of m.parts || []) {
      if (p?.type !== 'tool') continue
      const name = String(p.name || '')
      if (!SUBAGENT_TOOLS.has(name)) continue
      const raw = p.rawInput || p.args || {}
      const label =
        raw.Role ||
        raw.Description ||
        raw.Prompt?.slice?.(0, 60) ||
        raw.Action ||
        p.title ||
        name
      out.push({
        id: String(p.id || p.toolCallId || out.length),
        name,
        label: String(label),
        status: String(p.status || 'pending'),
      })
    }
  }
  return out.reverse().slice(0, 16)
})

function refresh() {
  void refreshWorkspaceContext()
}
function close() {
  workspaceOpen.value = false
}
function openFile(path: string) {
  workspaceOpen.value = false
  openFileInFilesDrawer(path)
}
function openFiles() {
  workspaceOpen.value = false
  filesOpen.value = true
}
function openChanges() {
  workspaceOpen.value = false
  changesOpen.value = true
}
function statusClass(st: string) {
  if (st === 'A' || st === '?') return 'bg-success/15 text-success'
  if (st === 'D') return 'bg-danger-soft text-danger'
  if (st === 'R' || st === 'C') return 'bg-accent-soft text-accent'
  return 'bg-warn/10 text-warn'
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && workspaceOpen.value) close()
}

watch(workspaceOpen, (open) => {
  if (open) refresh()
})
watch(
  () => activeProject.value,
  () => {
    if (workspaceOpen.value) refresh()
  },
)
onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="workspaceOpen"
        class="fixed inset-0 z-[58] bg-black/40 backdrop-blur-[1px]"
        @mousedown.self="close()"
      ></div>
    </Transition>
    <Transition name="drawer">
      <aside
        v-if="workspaceOpen"
        class="fixed right-0 top-0 z-[59] flex h-full w-[440px] max-w-[94vw] flex-col border-l border-border bg-panel shadow-[var(--shadow)]"
        data-workspace-drawer
      >
        <div class="flex items-center justify-between gap-2 border-b border-border/70 px-4 py-3.5">
          <div class="flex min-w-0 items-center gap-2.5">
            <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent">
              <FolderKanban class="h-4 w-4" />
            </div>
            <div class="min-w-0">
              <div class="text-sm font-bold">{{ t('workspaceTitle') }}</div>
              <div class="mono mt-0.5 truncate text-[10.5px] text-muted" dir="ltr">{{ displayProjectPath(activeProject) }}</div>
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-1">
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
              :title="t('refresh')"
              @click="refresh()"
            >
              <RefreshCw class="h-3.5 w-3.5" :class="workspaceLoading ? 'spin' : ''" />
            </button>
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
              :title="t('closePanel')"
              @click="close()"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div class="min-h-0 flex-1 overflow-y-auto px-3 py-3">
          <div v-if="workspaceLoading && !data" class="flex flex-col gap-3">
            <div class="rounded-xl border border-border/70 bg-panel2/25 p-3">
              <div class="skeleton mb-2 h-3 w-32"></div>
              <div class="skeleton mb-2 h-8 w-full rounded-lg"></div>
              <div class="skeleton h-8 w-2/3 rounded-lg"></div>
            </div>
            <div class="rounded-xl border border-border/70 bg-panel2/25 p-3">
              <div class="skeleton mb-2 h-3 w-24"></div>
              <div class="skeleton h-3 w-1/2"></div>
            </div>
          </div>
          <div
            v-else-if="workspaceError"
            class="rounded-xl border border-danger/30 bg-danger-soft p-3 text-[11.5px] leading-6 text-danger"
          >
            {{ workspaceError }}
          </div>
          <template v-else-if="data">
            <!-- context files & rules -->
            <div class="mb-3 rounded-xl border border-border/70 bg-panel2/25 p-3">
              <div class="mb-2 flex items-center justify-between">
                <span class="text-[10.5px] font-semibold uppercase tracking-wider text-muted">
                  {{ t('workspaceContextFiles') }}
                </span>
                <span
                  class="inline-flex items-center gap-1 text-[10px]"
                  :class="data.persianRulesEnabled ? 'text-success' : 'text-muted'"
                >
                  <CircleCheck v-if="data.persianRulesEnabled" class="h-3 w-3" />
                  <CircleAlert v-else class="h-3 w-3" />
                  {{ data.persianRulesEnabled ? t('workspaceRulesEnabled') : t('workspaceRulesDisabled') }}
                </span>
              </div>
              <div class="flex flex-col gap-1">
                <div
                  v-for="f in files"
                  :key="f.name"
                  class="flex items-center gap-2 rounded-lg border border-border/60 bg-panel px-2.5 py-1.5 text-[11px]"
                >
                  <FileText class="h-3.5 w-3.5 shrink-0 text-muted" />
                  <span class="mono min-w-0 flex-1 truncate" dir="ltr">{{ f.name }}</span>
                  <span v-if="!f.exists" class="shrink-0 text-[10px] text-muted">{{ t('workspaceMissing') }}</span>
                  <button
                    v-else
                    type="button"
                    class="shrink-0 rounded-md border border-border px-1.5 py-0.5 text-[10px] text-muted hover:text-accent"
                    @click="openFile(f.path)"
                  >
                    {{ t('workspaceOpen') }}
                  </button>
                </div>
              </div>
              <div class="mt-2 flex flex-wrap gap-1.5 text-[10px] text-muted">
                <span v-if="data.sandboxEnabled" class="rounded bg-warn/10 px-1.5 py-0.5 text-warn">sandbox</span>
                <span v-if="!data.includeDefaultCustomizations" class="rounded bg-panel2 px-1.5 py-0.5">no default customizations</span>
                <span v-if="data.extraDirs?.length" class="rounded bg-panel2 px-1.5 py-0.5">
                  +{{ data.extraDirs.length }} extra dir(s)
                </span>
                <span class="rounded px-1.5 py-0.5" :class="data.ideMcpEnabled && data.ideMcpPort ? 'bg-accent-soft text-accent' : 'bg-panel2'">
                  IDE MCP {{ data.ideMcpEnabled && data.ideMcpPort ? `on :${data.ideMcpPort}` : 'off' }}
                </span>
              </div>
            </div>

            <!-- MCP -->
            <div class="mb-3 rounded-xl border border-border/70 bg-panel2/25 p-3">
              <div class="mb-2 flex items-center gap-1.5 text-[10.5px] font-semibold uppercase tracking-wider text-muted">
                <Plug class="h-3 w-3" />
                {{ t('workspaceMcp') }} ({{ mcpServers.length }})
              </div>
              <div v-if="mcpServers.length === 0" class="text-[11px] text-muted">{{ t('mcpEmpty') }}</div>
              <div v-for="s in mcpServers" :key="s.scope + ':' + s.name" class="mb-1 flex items-center gap-2 text-[11px] last:mb-0">
                <span class="mono truncate font-medium" dir="ltr">{{ s.name }}</span>
                <span
                  class="shrink-0 rounded px-1 py-0.5 text-[9.5px]"
                  :class="s.scope === 'project' ? 'bg-accent-soft text-accent' : 'bg-panel2 text-muted'"
                >{{ s.scope === 'project' ? t('mcpProjectScope') : t('mcpGlobalScope') }}</span>
                <span
                  class="ms-auto shrink-0 rounded px-1 py-0.5 text-[9.5px]"
                  :class="s.enabled === false ? 'bg-panel2 text-muted' : 'bg-success/10 text-success'"
                >{{ s.enabled === false ? 'inactive' : 'active' }}</span>
              </div>
            </div>

            <!-- skills -->
            <div class="mb-3 rounded-xl border border-border/70 bg-panel2/25 p-3">
              <div class="mb-2 flex items-center gap-1.5 text-[10.5px] font-semibold uppercase tracking-wider text-muted">
                <Sparkles class="h-3 w-3" />
                {{ t('workspaceSkills') }} ({{ skills.length }})
              </div>
              <div v-if="skills.length === 0" class="text-[11px] text-muted">{{ t('noFiles') }}</div>
              <div class="flex flex-wrap gap-1.5">
                <span
                  v-for="sk in skills.slice(0, 24)"
                  :key="sk.name"
                  class="mono rounded border border-border bg-panel px-1.5 py-0.5 text-[10px] text-text/85"
                  dir="ltr"
                  :title="sk.description || ''"
                >{{ sk.name }}</span>
                <span v-if="skills.length > 24" class="text-[10px] text-muted">+{{ skills.length - 24 }}</span>
              </div>
            </div>

            <!-- subagents & background tasks -->
            <div v-if="subagentsAndTasks.length" class="mb-3 rounded-xl border border-border/70 bg-panel2/25 p-3">
              <div class="mb-2 text-[10.5px] font-semibold uppercase tracking-wider text-muted">
                {{ t('subagentsAndTasks') }} ({{ subagentsAndTasks.length }})
              </div>
              <div class="flex flex-col gap-1.5">
                <div
                  v-for="item in subagentsAndTasks"
                  :key="item.id"
                  class="flex items-center gap-2 rounded-lg border border-border/60 bg-panel px-2.5 py-1.5 text-[11px]"
                >
                  <span class="mono shrink-0 text-[10px] text-accent" dir="ltr">{{ item.name }}</span>
                  <span class="min-w-0 flex-1 truncate text-text/85">{{ item.label }}</span>
                  <span
                    class="shrink-0 rounded px-1.5 py-0.5 text-[9.5px]"
                    :class="{
                      'bg-accent-soft text-accent': item.status === 'in_progress',
                      'bg-success/10 text-success': item.status === 'completed',
                      'bg-danger-soft text-danger': item.status === 'failed' || item.status === 'error',
                      'bg-panel2 text-muted': item.status !== 'in_progress' && item.status !== 'completed' && item.status !== 'failed' && item.status !== 'error',
                    }"
                  >{{ item.status }}</span>
                </div>
              </div>
            </div>

            <!-- changes / artifacts -->
            <div class="rounded-xl border border-border/70 bg-panel2/25 p-3">
              <div class="mb-2 flex items-center justify-between gap-2">
                <div class="flex items-center gap-1.5 text-[10.5px] font-semibold uppercase tracking-wider text-muted">
                  <FileDiff class="h-3 w-3" />
                  {{ t('workspaceChanges') }}
                </div>
                <button
                  type="button"
                  class="rounded-md border border-border px-2 py-0.5 text-[10px] text-muted hover:text-accent"
                  @click="openChanges()"
                >
                  {{ t('workspaceOpenChanges') }}
                </button>
              </div>
              <template v-if="git?.isRepo">
                <div class="mb-2 flex flex-wrap items-center gap-2 text-[10.5px] text-muted">
                  <span class="mono rounded bg-panel px-1.5 py-0.5" dir="ltr">{{ git.branch || '—' }}</span>
                  <span>{{ t('changedFilesCount', { count: changedFiles.length }) }}</span>
                </div>
                <div v-if="changedFiles.length === 0" class="text-[11px] text-muted">{{ t('noChanges') }}</div>
                <div v-for="f in changedFiles.slice(0, 12)" :key="f.group + f.path" class="mb-1 flex items-center gap-2 text-[11px] last:mb-0">
                  <span class="mono flex h-4 w-4 shrink-0 items-center justify-center rounded text-[9px] font-bold" :class="statusClass(f.status)">{{ f.status }}</span>
                  <span class="min-w-0 flex-1 truncate" dir="ltr">{{ displayProjectPath(f.path) }}</span>
                </div>
                <div v-if="changedFiles.length > 12" class="mt-1 text-[10px] text-muted">+{{ changedFiles.length - 12 }}</div>
              </template>
              <div v-else class="text-[11px] text-muted">{{ t('notGitRepo') }}</div>
            </div>
          </template>
        </div>

        <div class="flex items-center justify-between gap-2 border-t border-border/70 px-4 py-3">
          <button
            type="button"
            class="inline-flex items-center gap-1.5 rounded-lg border border-border bg-panel2 px-2.5 py-1.5 text-[11px] text-muted hover:text-text"
            @click="openFiles()"
          >
            <FolderTree class="h-3.5 w-3.5" />
            {{ t('workspaceOpenFiles') }}
          </button>
          <button
            type="button"
            class="inline-flex items-center gap-1.5 rounded-lg border border-border bg-panel2 px-2.5 py-1.5 text-[11px] text-muted hover:text-text"
            @click="openChanges()"
          >
            <FileDiff class="h-3.5 w-3.5" />
            {{ t('workspaceOpenChanges') }}
          </button>
        </div>
      </aside>
    </Transition>
  </Teleport>
</template>
