<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  X,
  RefreshCw,
  GitBranch,
  FileDiff,
  ChevronDown,
  Check,
  Undo2,
  Trash2,
  MessageSquarePlus,
  LoaderCircle,
  Send,
} from 'lucide-vue-next'
import {
  activeProject,
  changesOpen,
  gitStatus,
  gitStatusError,
  gitStatusLoading,
  gitStatusRefreshing,
  refreshGitStatus,
  sendPrompt,
  toast,
  updateHostContext,
} from '../lib/store'
import { api } from '../lib/api'
import { t } from '../lib/i18n'

interface ChangeItem {
  path: string
  status: string
  origPath?: string
}

interface DiffLine {
  text: string
  cls: string
  lineNo: number | null
  side?: 'old' | 'new'
  header: boolean
}

interface DiffEntry {
  loading: boolean
  diff?: string
  truncated?: boolean
  error?: string
  lines?: DiffLine[]
}

const expanded = ref<string | null>(null)
const diffState = ref<Record<string, DiffEntry>>({})
const busy = ref<Record<string, boolean>>({})
const activeComment = ref<{ path: string; line: number; side: 'old' | 'new'; text: string } | null>(null)
const comments = ref<Record<string, { line: number; side: 'old' | 'new'; text: string }[]>>({})
const commitMessage = ref('')
const committing = ref(false)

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

const stagedCount = computed(() => gitStatus.value?.staged?.length || 0)
const pendingCommentCount = computed(() =>
  Object.values(comments.value).reduce((sum, list) => sum + list.length, 0),
)
const canCommit = computed(() => stagedCount.value > 0 && commitMessage.value.trim().length > 0)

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

function isHeaderLine(line: string) {
  return (
    line.startsWith('+++') ||
    line.startsWith('---') ||
    line.startsWith('diff --git') ||
    line.startsWith('index ') ||
    line.startsWith('new file') ||
    line.startsWith('deleted file') ||
    line.startsWith('rename ') ||
    line.startsWith('similarity ') ||
    line.startsWith('Binary files')
  )
}

function parseDiffLines(diff: string): DiffLine[] {
  const out: DiffLine[] = []
  let oldLine = 0
  let newLine = 0
  for (const line of diff.split('\n')) {
    const hunk = line.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/)
    if (hunk) {
      oldLine = Number(hunk[1])
      newLine = Number(hunk[2])
      out.push({ text: line, cls: 'text-muted', lineNo: null, header: true })
      continue
    }
    if (isHeaderLine(line)) {
      out.push({ text: line, cls: 'text-muted', lineNo: null, header: true })
      continue
    }
    if (line.startsWith('+')) {
      out.push({ text: line, cls: 'text-success bg-success/10', lineNo: newLine, side: 'new', header: false })
      newLine++
      continue
    }
    if (line.startsWith('-')) {
      out.push({ text: line, cls: 'text-danger bg-danger/10', lineNo: oldLine, side: 'old', header: false })
      oldLine++
      continue
    }
    const isNoNewline = line.startsWith('\\ No newline')
    if (isNoNewline) {
      out.push({ text: line, cls: 'text-muted', lineNo: null, header: true })
      continue
    }
    out.push({ text: line, cls: 'text-text/80', lineNo: newLine, side: 'new', header: false })
    oldLine++
    newLine++
  }
  return out
}

async function toggleDiff(secKey: string, staged: boolean, item: ChangeItem) {
  const key = itemKey(secKey, item)
  if (expanded.value === key) {
    expanded.value = null
    return
  }
  expanded.value = key
  activeComment.value = null
  if (diffState.value[key]?.diff !== undefined) return
  diffState.value = { ...diffState.value, [key]: { loading: true } }
  try {
    const res = await api.post<any>('/api/git/diff', {
      cwd: activeProject.value,
      path: item.path,
      staged,
    })
    const diff = String(res.diff || '')
    diffState.value = {
      ...diffState.value,
      [key]: {
        loading: false,
        diff,
        truncated: !!res.truncated,
        lines: parseDiffLines(diff),
      },
    }
  } catch (e: any) {
    diffState.value = {
      ...diffState.value,
      [key]: { loading: false, error: e?.message || String(e) },
    }
  }
}

function resetDiffs() {
  diffState.value = {}
  expanded.value = null
  activeComment.value = null
}

function setBusy(key: string, on: boolean) {
  const next = { ...busy.value }
  if (on) next[key] = true
  else delete next[key]
  busy.value = next
}

async function stageItem(item: ChangeItem) {
  const key = `stage:${item.path}`
  if (busy.value[key]) return
  setBusy(key, true)
  try {
    await api.post('/api/git/stage', { cwd: activeProject.value, paths: [item.path] })
    resetDiffs()
    await refreshGitStatus()
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    setBusy(key, false)
  }
}

async function unstageItem(item: ChangeItem) {
  const key = `unstage:${item.path}`
  if (busy.value[key]) return
  setBusy(key, true)
  try {
    await api.post('/api/git/unstage', { cwd: activeProject.value, paths: [item.path] })
    resetDiffs()
    await refreshGitStatus()
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    setBusy(key, false)
  }
}

async function discardItem(secKey: string, item: ChangeItem) {
  if (!confirm(t('discardConfirm', { path: item.path }))) return
  const key = `discard:${item.path}`
  if (busy.value[key]) return
  setBusy(key, true)
  try {
    await api.post('/api/git/discard', {
      cwd: activeProject.value,
      paths: [item.path],
      untracked: secKey === 'untracked',
    })
    const next = { ...comments.value }
    delete next[item.path]
    comments.value = next
    resetDiffs()
    await refreshGitStatus()
    toast(t('discarded'), 'success')
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    setBusy(key, false)
  }
}

async function commit() {
  if (!canCommit.value || committing.value) return
  committing.value = true
  try {
    await api.post('/api/git/commit', {
      cwd: activeProject.value,
      message: commitMessage.value.trim(),
    })
    commitMessage.value = ''
    resetDiffs()
    await refreshGitStatus()
    toast(t('commitSuccess'), 'success')
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    committing.value = false
  }
}

function startComment(item: ChangeItem, line: DiffLine) {
  if (line.header || line.lineNo == null) return
  activeComment.value = { path: item.path, line: line.lineNo, side: line.side || 'new', text: '' }
}

function addComment(path: string) {
  const draft = activeComment.value
  if (!draft || draft.path !== path) return
  const text = draft.text.trim()
  if (!text) return
  const list = comments.value[path] ? [...comments.value[path]] : []
  list.push({ line: draft.line, side: draft.side, text })
  comments.value = { ...comments.value, [path]: list }
  activeComment.value = null
}

function removeComment(path: string, idx: number) {
  const list = comments.value[path] ? [...comments.value[path]] : []
  list.splice(idx, 1)
  const next = { ...comments.value }
  if (list.length) next[path] = list
  else delete next[path]
  comments.value = next
}

async function sendComments() {
  const lines: string[] = []
  for (const [path, list] of Object.entries(comments.value)) {
    for (const c of list) {
      lines.push(`- ${path} (${c.side === 'old' ? 'old' : 'new'} line ${c.line}) — ${c.text}`)
    }
  }
  if (!lines.length) return
  const prompt = `Please review these comments on the current project changes and fix them:\n${lines.join('\n')}`
  comments.value = {}
  activeComment.value = null
  changesOpen.value = false
  try {
    await sendPrompt([{ type: 'text', text: prompt }])
    toast(t('commentsSent'), 'success')
  } catch {
    /* toast shown in store */
  }
}

function refresh() {
  resetDiffs()
  void refreshGitStatus()
}

function close() {
  changesOpen.value = false
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && changesOpen.value) close()
}

watch(
  [comments, gitStatus],
  () => {
    const list: { path: string; side: string; line: number; text: string }[] = []
    for (const [path, arr] of Object.entries(comments.value)) {
      for (const c of arr) list.push({ path, side: c.side, line: c.line, text: c.text })
    }
    updateHostContext({
      diffComments: list,
      changedFiles: gitStatus.value?.isRepo
        ? {
            branch: gitStatus.value.branch || '',
            staged: gitStatus.value.staged || [],
            unstaged: gitStatus.value.unstaged || [],
            untracked: gitStatus.value.untracked || [],
          }
        : null,
    })
  },
  { deep: true },
)

watch(changesOpen, (open) => {
  if (open) refresh()
})

watch(
  () => activeProject.value,
  () => {
    diffState.value = {}
    expanded.value = null
    activeComment.value = null
    comments.value = {}
    commitMessage.value = ''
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
        class="fixed right-0 top-0 z-[59] flex h-full w-[440px] max-w-[94vw] flex-col border-l border-border bg-panel shadow-[var(--shadow)]"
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
                    <div class="skeleton h-3" :style="{ width: 35 + ((i * 17) % 40) + '%' }"></div>
                    <div class="skeleton mt-1.5 h-2 w-24"></div>
                  </div>
                </div>
              </div>
            </div>
          </div>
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
          <div
            v-else-if="gitStatus && !gitStatus.isRepo"
            class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-xs text-muted"
          >
            <GitBranch class="h-6 w-6 opacity-40" />
            <span>{{ t('notGitRepo') }}</span>
          </div>
          <div
            v-else-if="gitStatus && total === 0"
            class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-xs text-muted"
          >
            <FileDiff class="h-6 w-6 opacity-40" />
            <span>{{ t('noChanges') }}</span>
          </div>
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
                  <div class="flex items-center gap-0.5 pe-1.5 transition-colors hover:bg-panel2/50">
                    <button
                      type="button"
                      class="flex min-w-0 flex-1 items-center gap-2.5 px-3 py-2 text-start"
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
                    <button
                      v-if="sec.staged"
                      type="button"
                      class="rounded-md p-1.5 text-muted transition-colors hover:bg-panel3 hover:text-text disabled:opacity-40"
                      :disabled="!!busy['unstage:' + item.path]"
                      :title="t('unstage')"
                      @click="unstageItem(item)"
                    >
                      <LoaderCircle v-if="busy['unstage:' + item.path]" class="spin h-3 w-3" />
                      <Undo2 v-else class="h-3 w-3" />
                    </button>
                    <template v-else>
                      <button
                        type="button"
                        class="rounded-md p-1.5 text-muted transition-colors hover:bg-panel3 hover:text-success disabled:opacity-40"
                        :disabled="!!busy['stage:' + item.path]"
                        :title="t('stage')"
                        @click="stageItem(item)"
                      >
                        <LoaderCircle v-if="busy['stage:' + item.path]" class="spin h-3 w-3" />
                        <Check v-else class="h-3 w-3" />
                      </button>
                      <button
                        type="button"
                        class="rounded-md p-1.5 text-muted transition-colors hover:bg-danger-soft hover:text-danger disabled:opacity-40"
                        :disabled="!!busy['discard:' + item.path]"
                        :title="t('discard')"
                        @click="discardItem(sec.key, item)"
                      >
                        <LoaderCircle v-if="busy['discard:' + item.path]" class="spin h-3 w-3" />
                        <Trash2 v-else class="h-3 w-3" />
                      </button>
                    </template>
                  </div>

                  <!-- comments summary even when collapsed -->
                  <div
                    v-if="comments[item.path]?.length && expanded !== itemKey(sec.key, item)"
                    class="flex flex-wrap items-center gap-1.5 border-t border-border/40 bg-panel/40 px-3 py-1.5"
                  >
                    <MessageSquarePlus class="h-3 w-3 text-accent" />
                    <span class="text-[10px] text-muted">{{ comments[item.path].length }}</span>
                    <span
                      v-for="(c, ci) in comments[item.path]"
                      :key="ci"
                      class="max-w-full truncate rounded bg-panel2 px-1.5 py-0.5 text-[10px] text-muted"
                    >{{ c.side === 'old' ? 'old ' : '' }}{{ c.line }}: {{ c.text }}</span>
                  </div>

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
                      <div class="mono max-h-[22rem] overflow-auto py-1 text-[11px] leading-6" dir="ltr">
                        <button
                          v-for="(line, li) in diffState[itemKey(sec.key, item)]?.lines || []"
                          :key="li"
                          type="button"
                          class="flex w-full items-start px-0 text-left whitespace-pre"
                          :class="[
                            line.cls,
                            line.header ? 'cursor-default' : 'hover:ring-1 hover:ring-inset hover:ring-accent/40',
                            activeComment && activeComment.path === item.path && activeComment.line === line.lineNo && !line.header
                              ? 'ring-1 ring-inset ring-accent/60'
                              : '',
                          ]"
                          @click="startComment(item, line)"
                        >
                          <span class="w-10 shrink-0 select-none border-r border-border/40 pe-1.5 text-right text-[10px] text-muted/50">
                            {{ line.lineNo ?? '' }}
                          </span>
                          <span class="min-w-0 flex-1 whitespace-pre ps-2">{{ line.text || ' ' }}</span>
                        </button>
                      </div>
                      <div
                        v-if="diffState[itemKey(sec.key, item)]?.truncated"
                        class="border-t border-border/60 px-3 py-1.5 text-[10.5px] text-muted"
                      >
                        {{ t('diffTruncated') }}
                      </div>

                      <div
                        v-if="comments[item.path]?.length"
                        class="border-t border-border/60 bg-panel/60 p-2.5"
                      >
                        <div
                          v-for="(c, ci) in comments[item.path]"
                          :key="ci"
                          class="mb-1.5 flex items-start gap-2 rounded-lg border border-border/60 bg-panel2/40 px-2.5 py-1.5 text-[11px]"
                        >
                          <span class="mono shrink-0 text-accent">{{ c.side === 'old' ? 'old ' : '' }}{{ c.line }}</span>
                          <span class="min-w-0 flex-1 break-words leading-5">{{ c.text }}</span>
                          <button
                            type="button"
                            class="shrink-0 rounded p-0.5 text-muted hover:text-danger"
                            :title="t('removeComment')"
                            @click="removeComment(item.path, ci)"
                          >
                            <X class="h-3 w-3" />
                          </button>
                        </div>
                      </div>

                      <div
                        v-if="activeComment && activeComment.path === item.path"
                        class="border-t border-border/60 bg-panel p-2.5"
                      >
                        <div class="mb-1.5 text-[10.5px] text-muted">
                          {{ t('commentLine', { line: activeComment.line }) }}
                        </div>
                        <div class="flex items-center gap-2">
                          <input
                            v-model="activeComment.text"
                            :placeholder="t('commentPlaceholder')"
                            class="min-w-0 flex-1 rounded-md border border-border bg-panel2 px-2.5 py-1.5 text-[11px] outline-none focus:border-accent/50"
                            @keydown.enter.prevent="addComment(item.path)"
                          />
                          <button
                            type="button"
                            class="inline-flex shrink-0 items-center gap-1 rounded-lg bg-accent px-2.5 py-1.5 text-[10.5px] font-semibold text-[#0b1020] hover:bg-accent-strong"
                            @click="addComment(item.path)"
                          >
                            <MessageSquarePlus class="h-3 w-3" />
                            {{ t('addComment') }}
                          </button>
                        </div>
                      </div>
                    </template>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>

        <!-- commit / comments footer -->
        <div
          v-if="gitStatus?.isRepo"
          class="shrink-0 border-t border-border/70 bg-panel p-3"
        >
          <div class="mb-2 flex items-center justify-between text-[10.5px] text-muted">
            <span>{{ t('stagedCount', { count: stagedCount }) }}</span>
            <span v-if="pendingCommentCount > 0" class="text-accent">
              {{ t('sendComments', { count: pendingCommentCount }) }}
            </span>
          </div>
          <textarea
            v-model="commitMessage"
            rows="2"
            :placeholder="t('commitPlaceholder')"
            class="mb-2 w-full resize-none rounded-lg border border-border bg-panel2 px-2.5 py-2 text-[11.5px] leading-6 outline-none focus:border-accent/50"
            @keydown.ctrl.enter.prevent="commit()"
            @keydown.meta.enter.prevent="commit()"
          ></textarea>
          <div class="flex items-center gap-2">
            <button
              v-if="pendingCommentCount > 0"
              type="button"
              class="inline-flex items-center gap-1.5 rounded-lg border border-accent/35 bg-accent-soft px-2.5 py-1.5 text-[11px] font-medium text-accent transition-colors hover:bg-accent/20 disabled:opacity-40"
              @click="sendComments()"
            >
              <Send class="h-3 w-3" />
              {{ t('sendComments', { count: pendingCommentCount }) }}
            </button>
            <button
              type="button"
              class="ms-auto inline-flex items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-[11px] font-semibold text-[#0b1020] transition-colors hover:bg-accent-strong disabled:opacity-35"
              :disabled="!canCommit || committing"
              @click="commit()"
            >
              <LoaderCircle v-if="committing" class="spin h-3.5 w-3.5" />
              {{ committing ? t('committing') : t('commit') }}
            </button>
          </div>
        </div>
      </aside>
    </Transition>
  </Teleport>
</template>
