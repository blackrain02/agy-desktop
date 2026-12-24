<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { X, RefreshCw, GitBranch, FileDiff, ChevronDown } from 'lucide-vue-next'
import {
  activeProject,
  changesOpen,
  gitStatus,
  gitStatusError,
  gitStatusLoading,
  gitStatusRefreshing,
  refreshGitStatus,
} from '../lib/store'
import { api } from '../lib/api'
import { t } from '../lib/i18n'

interface ChangeItem {
  path: string
  status: string
  origPath?: string
}

interface DiffEntry {
  loading: boolean
  diff?: string
  truncated?: boolean
  error?: string
}

const expanded = ref<string | null>(null)
const diffState = ref<Record<string, DiffEntry>>({})

const total = computed(() => {
  const s = gitStatus.value
  if (!s?.isRepo) return 0
  return Number(
    s.total ?? (s.staged?.length || 0) + (s.unstaged?.length || 0) + (s.untracked?.length || 0),
  )
})

const sections = computed(() => {
  const s = gitStatus.value
  if (!s?.isRepo) return []
  const out: { key: string; label: string; staged: boolean; items: ChangeItem[] }[] = []
  if (s.staged?.length) out.push({ key: 'staged', label: t('stagedChanges'), staged: true, items: s.staged })
  if (s.unstaged?.length) out.push({ key: 'unstaged', label: t('unstagedChanges'), staged: false, items: s.unstaged })
  if (s.untracked?.length) out.push({ key: 'untracked', label: t('untrackedFiles'), staged: false, items: s.untracked })
  return out
})

function itemKey(secKey: string, item: ChangeItem) {
  return `${secKey}:${item.path}`
}

function splitPath(p: string) {
  const i = p.lastIndexOf('/')
  return i < 0 ? { dir: '', name: p } : { dir: p.slice(0, i), name: p.slice(i + 1) }
}

function statusClass(st: string) {
  switch (st) {
    case 'A':
      return 'bg-success/15 text-success'
    case 'D':
      return 'bg-danger-soft text-danger'
    case 'R':
    case 'C':
      return 'bg-accent-soft text-accent'
    case '?':
      return 'bg-success/10 text-success'
    case 'U':
      return 'bg-warn/15 text-warn'
    default:
      return 'bg-warn/10 text-warn'
  }
}

async function toggleDiff(secKey: string, staged: boolean, item: ChangeItem) {
  const key = itemKey(secKey, item)
  if (expanded.value === key) {
    expanded.value = null
    return
  }
  expanded.value = key
  if (diffState.value[key]?.diff !== undefined) return
  diffState.value = { ...diffState.value, [key]: { loading: true } }
  try {
    const res = await api.post<any>('/api/git/diff', {
      cwd: activeProject.value,
      path: item.path,
      staged,
    })
    diffState.value = {
      ...diffState.value,
      [key]: { loading: false, diff: String(res.diff || ''), truncated: !!res.truncated },
    }
  } catch (e: any) {
    diffState.value = {
      ...diffState.value,
      [key]: { loading: false, error: e?.message || String(e) },
    }
  }
}

function linesOf(diff: string) {
  return diff.split('\n')
}

function lineClass(line: string) {
  if (
    line.startsWith('+++') ||
    line.startsWith('---') ||
    line.startsWith('@@') ||
    line.startsWith('diff --git') ||
    line.startsWith('index ') ||
    line.startsWith('new file') ||
    line.startsWith('deleted file') ||
    line.startsWith('rename ') ||
    line.startsWith('similarity ') ||
    line.startsWith('Binary files')
  ) {
    return 'text-muted'
  }
  if (line.startsWith('+')) return 'text-success bg-success/10'
  if (line.startsWith('-')) return 'text-danger bg-danger/10'
  return 'text-text/80'
}

function refresh() {
  diffState.value = {}
  expanded.value = null
  void refreshGitStatus()
}

function close() {
  changesOpen.value = false
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && changesOpen.value) close()
}

watch(changesOpen, (open) => {
  if (open) refresh()
})

watch(
  () => activeProject.value,
  () => {
    diffState.value = {}
    expanded.value = null
    if (changesOpen.value) void refreshGitStatus()
  },
)

onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="changesOpen"
        class="fixed inset-0 z-[58] bg-black/40 backdrop-blur-[1px]"
        @mousedown.self="close()"
      ></div>
    </Transition>
    <Transition name="drawer">
      <aside
        v-if="changesOpen"
        class="fixed right-0 top-0 z-[59] flex h-full w-[416px] max-w-[94vw] flex-col border-l border-border bg-panel shadow-[var(--shadow)]"
        data-changes-drawer
      >
        <!-- header -->
        <div class="flex items-center justify-between gap-2 border-b border-border/70 px-4 py-3.5">
          <div class="flex min-w-0 items-center gap-2.5">
            <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent">
              <FileDiff class="h-4 w-4" />
            </div>
            <div class="min-w-0">
              <div class="text-sm font-bold">{{ t('changesTitle') }}</div>
              <div class="mt-0.5 flex items-center gap-1.5 text-[10.5px] text-muted">
                <template v-if="gitStatusLoading && !gitStatus">
                  <div class="skeleton h-2.5 w-28"></div>
                </template>
                <template v-else>
                  <GitBranch class="h-3 w-3 shrink-0" />
                  <span class="mono truncate" dir="ltr">{{ gitStatus?.branch || '—' }}</span>
                  <span v-if="total > 0">· {{ t('changedFilesCount', { count: total }) }}</span>
                </template>
              </div>
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-1">
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text disabled:opacity-50"
              :disabled="gitStatusRefreshing"
              :title="t('refresh')"
              @click="refresh()"
            >
              <RefreshCw class="h-3.5 w-3.5" :class="gitStatusRefreshing ? 'spin' : ''" />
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

        <!-- body -->
        <div class="min-h-0 flex-1 overflow-y-auto px-3 py-3">
          <!-- loading skeleton -->
          <div v-if="gitStatusLoading && !gitStatus" class="flex flex-col gap-4">
            <div v-for="g in 2" :key="g">
              <div class="mb-2 flex items-center justify-between px-1">
                <div class="skeleton h-2.5 w-20"></div>
                <div class="skeleton h-2.5 w-5"></div>
              </div>
              <div class="overflow-hidden rounded-xl border border-border/70 bg-panel2/25">
                <div
                  v-for="i in g === 1 ? 4 : 2"
                  :key="i"
                  class="flex items-center gap-2.5 border-b border-border/60 px-3 py-2 last:border-b-0"
                >
                  <div class="skeleton h-5 w-5 shrink-0 rounded-md"></div>
                  <div class="min-w-0 flex-1">
                    <div
                      class="skeleton h-3"
                      :style="{ width: 35 + ((i * 17) % 40) + '%' }"
                    ></div>
                    <div class="skeleton mt-1.5 h-2 w-24"></div>
                  </div>
                </div>
              </div>
            </div>
          </div>

          <!-- error -->
          <div
            v-else-if="gitStatusError"
            class="rounded-xl border border-danger/30 bg-danger-soft p-3 text-[11.5px] leading-6 text-danger"
          >
            <div class="font-semibold">{{ t('changesError') }}</div>
            <div class="break-words opacity-90">{{ gitStatusError }}</div>
            <button
              type="button"
              class="mt-2 rounded-lg border border-danger/30 px-2.5 py-1 text-[11px] hover:bg-danger/15"
              @click="refresh()"
            >
              {{ t('refresh') }}
            </button>
          </div>

          <!-- not a git repo -->
          <div
            v-else-if="gitStatus && !gitStatus.isRepo"
            class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-xs text-muted"
          >
            <GitBranch class="h-6 w-6 opacity-40" />
            <span>{{ t('notGitRepo') }}</span>
          </div>

          <!-- clean -->
          <div
            v-else-if="gitStatus && total === 0"
            class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-xs text-muted"
          >
            <FileDiff class="h-6 w-6 opacity-40" />
            <span>{{ t('noChanges') }}</span>
          </div>

          <!-- sections -->
          <div v-else class="flex flex-col gap-4">
            <div v-for="sec in sections" :key="sec.key">
              <div class="mb-1.5 flex items-center justify-between px-1">
                <span class="text-[10.5px] font-semibold uppercase tracking-wider text-muted">
                  {{ sec.label }}
                </span>
                <span class="mono text-[10px] text-muted">{{ sec.items.length }}</span>
              </div>
              <div class="overflow-hidden rounded-xl border border-border/70 bg-panel2/25">
                <div
                  v-for="(item, idx) in sec.items"
                  :key="sec.key + ':' + item.path + ':' + idx"
                  :class="idx ? 'border-t border-border/60' : ''"
                >
                  <button
                    type="button"
                    class="flex w-full items-center gap-2.5 px-3 py-2 text-start transition-colors hover:bg-panel2/60"
                    @click="toggleDiff(sec.key, sec.staged, item)"
                  >
                    <span
                      class="mono flex h-5 w-5 shrink-0 items-center justify-center rounded-md text-[10px] font-bold"
                      :class="statusClass(item.status)"
                    >{{ item.status }}</span>
                    <span class="min-w-0 flex-1">
                      <span class="block truncate text-[11.5px] font-medium text-text" dir="ltr">
                        {{ splitPath(item.path).name }}
                      </span>
                      <span
                        v-if="splitPath(item.path).dir"
                        class="mono mt-0.5 block truncate text-[10px] text-muted"
                        dir="ltr"
                      >{{ splitPath(item.path).dir }}</span>
                      <span
                        v-if="item.origPath"
                        class="mono mt-0.5 block truncate text-[10px] text-muted"
                        dir="ltr"
                      >← {{ item.origPath }}</span>
                    </span>
                    <ChevronDown
                      class="h-3.5 w-3.5 shrink-0 text-muted transition-transform"
                      :class="expanded === itemKey(sec.key, item) ? 'rotate-180' : ''"
                    />
                  </button>

                  <div
                    v-if="expanded === itemKey(sec.key, item)"
                    class="border-t border-border/60 bg-code-bg"
                  >
                    <div
                      v-if="diffState[itemKey(sec.key, item)]?.loading"
                      class="flex flex-col gap-2 p-3"
                    >
                      <div class="skeleton h-2.5 w-1/3"></div>
                      <div class="skeleton h-2.5 w-2/3"></div>
                      <div class="skeleton h-2.5 w-1/2"></div>
                      <div class="skeleton h-2.5 w-3/4"></div>
                      <div class="skeleton h-2.5 w-2/5"></div>
                    </div>
                    <div
                      v-else-if="diffState[itemKey(sec.key, item)]?.error"
                      class="p-3 text-[11px] leading-6 text-danger"
                    >
                      {{ diffState[itemKey(sec.key, item)]?.error }}
                    </div>
                    <div
                      v-else-if="!(diffState[itemKey(sec.key, item)]?.diff || '').trim()"
                      class="p-3 text-[11px] text-muted"
                    >
                      {{ t('noDiff') }}
                    </div>
                    <template v-else>
                      <pre
                        class="mono max-h-[22rem] overflow-auto p-3 text-[11px] leading-6"
                        dir="ltr"
                      ><span
                          v-for="(line, li) in linesOf(diffState[itemKey(sec.key, item)]?.diff || '')"
                          :key="li"
                          class="block whitespace-pre"
                          :class="lineClass(line)"
                        >{{ line || ' ' }}</span></pre>
                      <div
                        v-if="diffState[itemKey(sec.key, item)]?.truncated"
                        class="border-t border-border/60 px-3 py-1.5 text-[10.5px] text-muted"
                      >
                        {{ t('diffTruncated') }}
                      </div>
                    </template>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </aside>
    </Transition>
  </Teleport>
</template>
