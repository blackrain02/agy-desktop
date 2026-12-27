<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  X,
  RefreshCw,
  FolderTree,
  Folder,
  FolderUp,
  FileText,
  FileImage,
  ChevronRight,
  ArrowLeft,
  Save,
  Eye,
  Pencil,
  LoaderCircle,
} from 'lucide-vue-next'
import {
  activeProject,
  filesHasUnsaved,
  filesOpen,
  filesOpenFileRequest,
  openFileInFilesDrawer,
  refreshMcp,
  toast,
  updateHostContext,
} from '../lib/store'
import { api, apiToken } from '../lib/api'
import { t } from '../lib/i18n'
import MarkdownView from './MarkdownView.vue'

const currentPath = ref('')
const parentPath = ref<string | null>(null)
const entries = ref<{ name: string; path: string; isDir: boolean }[]>([])
const loading = ref(false)
const error = ref<string | null>(null)

const editorEl = ref<HTMLTextAreaElement | null>(null)
const selectedPath = ref<string | null>(null)
const fileLoading = ref(false)
const fileData = ref<any | null>(null)
const editingText = ref('')
const originalText = ref('')
const viewMode = ref<'edit' | 'preview'>('edit')
const saving = ref(false)

const rootPath = computed(() => (activeProject.value || '/').replace(/\/+$/, '') || '/')
const relativePath = computed(() => {
  const p = currentPath.value || ''
  if (p === rootPath.value) return '.'
  if (p.startsWith(rootPath.value + '/')) return p.slice(rootPath.value.length + 1)
  return p
})
const selectedName = computed(() => {
  const p = selectedPath.value || ''
  const parts = p.split('/')
  return parts[parts.length - 1] || p
})
const ext = computed(() => {
  const p = selectedPath.value || ''
  const idx = p.lastIndexOf('.')
  return idx >= 0 ? p.slice(idx + 1).toLowerCase() : ''
})
const isImage = computed(() => !!fileData.value?.isImage || ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp', 'ico'].includes(ext.value))
const isPdf = computed(() => fileData.value?.mime === 'application/pdf' || ext.value === 'pdf')
const isMarkdown = computed(() => ['md', 'markdown', 'mdx'].includes(ext.value))
const isHtml = computed(() => ['html', 'htm'].includes(ext.value))
const isText = computed(() => !isImage.value && !isPdf.value && !!fileData.value)
const dirty = computed(() => isText.value && editingText.value !== originalText.value)
const canPreview = computed(() => isMarkdown.value || isHtml.value)
const atRoot = computed(() => (currentPath.value || '').replace(/\/+$/, '') === rootPath.value)

function rawUrl(path: string) {
  return `/api/fs/raw?path=${encodeURIComponent(path)}&token=${encodeURIComponent(apiToken)}`
}

async function loadDir(path: string) {
  loading.value = true
  error.value = null
  selectedPath.value = null
  fileData.value = null
  try {
    const res = await api.get<any>(`/api/fs/list?path=${encodeURIComponent(path)}`)
    currentPath.value = res.path || path
    parentPath.value = res.parent ?? null
    entries.value = Array.isArray(res.entries) ? res.entries : []
  } catch (e: any) {
    error.value = e?.message || String(e)
    entries.value = []
  } finally {
    loading.value = false
  }
}

function goUp() {
  if (!currentPath.value || atRoot.value) return
  const p = currentPath.value.replace(/\/+$/, '')
  const idx = p.lastIndexOf('/')
  const target = idx <= 0 ? '/' : p.slice(0, idx)
  loadDir(target || '/')
}

function openEntry(entry: { path: string; isDir: boolean }) {
  if (entry.isDir) void loadDir(entry.path)
  else void openFile(entry.path)
}

async function openFile(path: string) {
  selectedPath.value = path
  fileLoading.value = true
  fileData.value = null
  error.value = null
  try {
    const res = await api.get<any>(`/api/fs/read?path=${encodeURIComponent(path)}`)
    fileData.value = res
    const text = String(res?.text || '')
    editingText.value = text
    originalText.value = text
    const lower = path.toLowerCase()
    viewMode.value =
      lower.endsWith('.md') || lower.endsWith('.markdown') || lower.endsWith('.html') || lower.endsWith('.htm')
        ? 'preview'
        : 'edit'
  } catch (e: any) {
    error.value = e?.message || String(e)
  } finally {
    fileLoading.value = false
  }
}

function confirmDiscard(): boolean {
  return !dirty.value || confirm(t('unsavedChangesConfirm'))
}

function isSensitiveFile(path: string): boolean {
  const name = (path.split('/').pop() || '').toLowerCase()
  return (
    name === '.env' ||
    name.startsWith('.env.') ||
    ['.pem', '.key', '.p12', '.pfx', '.crt'].some((ext) => name.endsWith(ext)) ||
    name.startsWith('id_rsa') ||
    name.startsWith('id_ed25519') ||
    name.includes('secret') ||
    name.includes('credential')
  )
}

function pushActiveFileContext() {
  if (selectedPath.value && fileData.value) {
    const sensitive = isSensitiveFile(selectedPath.value)
    updateHostContext({
      activeFile: {
        path: selectedPath.value,
        content: sensitive ? null : isText.value ? editingText.value : null,
        mime: fileData.value.mime || '',
        redacted: sensitive,
      },
    })
  } else {
    updateHostContext({ activeFile: null })
  }
}

function backToList() {
  if (!confirmDiscard()) return
  selectedPath.value = null
  fileData.value = null
  error.value = null
  originalText.value = ''
  editingText.value = ''
}

function closePanel() {
  if (!confirmDiscard()) return
  filesHasUnsaved.value = false
  filesOpen.value = false
}

function onEditorKeydown(e: KeyboardEvent) {
  if (e.key !== 'Tab') return
  const el = editorEl.value
  if (!el) return
  e.preventDefault()
  const start = el.selectionStart ?? 0
  const end = el.selectionEnd ?? 0
  const value = editingText.value
  if (e.shiftKey) {
    const lineStart = value.lastIndexOf('\n', Math.max(0, start - 1)) + 1
    const nextNl = value.indexOf('\n', end)
    const lineEnd = nextNl < 0 ? value.length : nextNl
    const block = value.slice(lineStart, lineEnd)
    const updated = block
      .split('\n')
      .map((l) => l.replace(/^ {1,2}/, ''))
      .join('\n')
    editingText.value = value.slice(0, lineStart) + updated + value.slice(lineEnd)
    nextTick(() => {
      el.focus()
      const pos = Math.max(lineStart, start - 2)
      el.setSelectionRange(pos, pos)
    })
  } else {
    const indent = '  '
    editingText.value = value.slice(0, start) + indent + value.slice(end)
    nextTick(() => {
      el.focus()
      const pos = start + indent.length
      el.setSelectionRange(pos, pos)
    })
  }
}

async function saveFile() {
  if (!selectedPath.value || !isText.value || saving.value) return
  saving.value = true
  try {
    await api.post('/api/fs/write', { path: selectedPath.value, content: editingText.value })
    originalText.value = editingText.value
    if (selectedPath.value.endsWith('/.mcp.json') || selectedPath.value.endsWith('/mcp.json')) {
      void refreshMcp()
    }
    toast(t('filesSaved'), 'success')
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    saving.value = false
  }
}

function refresh() {
  if (selectedPath.value) {
    if (!confirmDiscard()) return
    void openFile(selectedPath.value)
  } else if (currentPath.value) void loadDir(currentPath.value)
  else void loadDir(rootPath.value)
}

function onKeydown(e: KeyboardEvent) {
  if (!filesOpen.value) return
  if (e.key === 'Escape') {
    if (selectedPath.value) backToList()
    else closePanel()
    return
  }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's' && selectedPath.value && isText.value) {
    e.preventDefault()
    void saveFile()
  }
}

watch(filesOpenFileRequest, async (req) => {
  if (!req) return
  filesOpenFileRequest.value = null
  if (dirty.value && filesHasUnsaved.value && !confirm(t('unsavedChangesConfirm'))) return
  filesOpen.value = true
  await nextTick()
  await loadDir(rootPath.value)
  await openFile(req)
})

watch([selectedPath, editingText, fileData], () => {
  pushActiveFileContext()
})

watch(filesOpen, (open) => {
  if (!open) filesHasUnsaved.value = false
  if (open && selectedPath.value && fileData.value) pushActiveFileContext()
  else updateHostContext({ activeFile: null })
  if (open) {
    if (!currentPath.value || !currentPath.value.startsWith(rootPath.value)) {
      backToList()
      void loadDir(rootPath.value)
    } else if (!selectedPath.value && !entries.value.length) {
      void loadDir(currentPath.value)
    }
  }
})

watch(
  dirty,
  (v) => {
    filesHasUnsaved.value = !!v && filesOpen.value
  },
  { immediate: true },
)

watch(
  () => activeProject.value,
  () => {
    // If the store already confirmed the project switch, filesHasUnsaved is false and we must
    // not ask a second time. Only prompt for switches initiated outside the store guard.
    if (dirty.value && filesHasUnsaved.value && !confirm(t('unsavedChangesConfirm'))) {
      // Keep the unsaved buffer intact instead of discarding it on Cancel.
      return
    }
    filesHasUnsaved.value = false
    selectedPath.value = null
    fileData.value = null
    error.value = null
    originalText.value = ''
    editingText.value = ''
    entries.value = []
    currentPath.value = ''
    if (filesOpen.value) void loadDir(rootPath.value)
  },
)

onMounted(() => window.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
  filesHasUnsaved.value = false
})
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="filesOpen"
        class="fixed inset-0 z-[58] bg-black/40 backdrop-blur-[1px]"
        @mousedown.self="closePanel()"
      ></div>
    </Transition>
    <Transition name="drawer">
      <aside
        v-if="filesOpen"
        class="fixed right-0 top-0 z-[59] flex h-full w-[560px] max-w-[96vw] flex-col border-l border-border bg-panel shadow-[var(--shadow)]"
        data-files-drawer
      >
        <div class="flex items-center justify-between gap-2 border-b border-border/70 px-4 py-3.5">
          <div class="flex min-w-0 items-center gap-2.5">
            <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent">
              <FolderTree class="h-4 w-4" />
            </div>
            <div class="min-w-0">
              <div class="truncate text-sm font-bold">
                {{ selectedPath ? selectedName : t('filesTitle') }}
              </div>
              <div class="mono mt-0.5 truncate text-[10.5px] text-muted" dir="ltr">
                {{ selectedPath || relativePath }}
              </div>
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-1">
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
              :title="t('refresh')"
              @click="refresh()"
            >
              <RefreshCw class="h-3.5 w-3.5" :class="loading || fileLoading ? 'spin' : ''" />
            </button>
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
              :title="t('closePanel')"
              @click="closePanel()"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <!-- directory listing -->
        <div v-if="!selectedPath" class="min-h-0 flex-1 overflow-y-auto px-3 py-3">
          <div class="mb-2 flex items-center gap-2">
            <button
              type="button"
              class="rounded-lg border border-border bg-panel2 p-2 text-muted transition-colors hover:text-text disabled:opacity-40"
              :disabled="atRoot"
              :title="t('filesUp')"
              @click="goUp()"
            >
              <FolderUp class="h-3.5 w-3.5" />
            </button>
            <div class="mono min-w-0 flex-1 truncate rounded-lg border border-border/70 bg-code-bg/60 px-3 py-2 text-[11px] text-muted" dir="ltr">
              {{ relativePath }}
            </div>
          </div>

          <div v-if="loading" class="flex flex-col gap-1 p-1">
            <div v-for="i in 8" :key="i" class="flex items-center gap-2 px-2.5 py-2">
              <div class="skeleton h-3.5 w-3.5 shrink-0 rounded"></div>
              <div class="skeleton h-3" :style="{ width: 25 + ((i * 17) % 48) + '%' }"></div>
            </div>
          </div>
          <div
            v-else-if="error"
            class="rounded-xl border border-danger/30 bg-danger-soft p-3 text-[11.5px] leading-6 text-danger"
          >
            {{ error }}
          </div>
          <div
            v-else-if="entries.length === 0"
            class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-xs text-muted"
          >
            <FolderTree class="h-6 w-6 opacity-40" />
            <span>{{ t('filesEmpty') }}</span>
          </div>
          <div v-else class="overflow-hidden rounded-xl border border-border/70 bg-panel2/20">
            <button
              v-for="(entry, idx) in entries"
              :key="entry.path"
              type="button"
              class="flex w-full items-center gap-2.5 px-3 py-2 text-start text-xs transition-colors hover:bg-panel2/70"
              :class="idx ? 'border-t border-border/50' : ''"
              @click="openEntry(entry)"
            >
              <Folder v-if="entry.isDir" class="h-4 w-4 shrink-0 text-accent/85" />
              <FileImage
                v-else-if="['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp', 'ico'].includes(entry.name.split('.').pop()?.toLowerCase() || '')"
                class="h-4 w-4 shrink-0 text-muted"
              />
              <FileText v-else class="h-4 w-4 shrink-0 text-muted" />
              <span class="min-w-0 flex-1 truncate" :class="entry.isDir ? 'font-medium text-text' : 'text-text/85'" dir="ltr">
                {{ entry.name }}
              </span>
              <ChevronRight v-if="entry.isDir" class="h-3.5 w-3.5 shrink-0 text-muted" />
            </button>
          </div>
        </div>

        <!-- file view -->
        <div v-else class="flex min-h-0 flex-1 flex-col">
          <div class="flex shrink-0 flex-wrap items-center gap-2 border-b border-border/60 px-3 py-2">
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-lg border border-border bg-panel2 px-2.5 py-1.5 text-[11px] text-muted transition-colors hover:text-text"
              @click="backToList()"
            >
              <ArrowLeft class="h-3.5 w-3.5" />
              {{ t('filesTitle') }}
            </button>
            <template v-if="canPreview">
              <button
                type="button"
                class="inline-flex items-center gap-1 rounded-lg border px-2.5 py-1.5 text-[11px] transition-colors"
                :class="viewMode === 'edit' ? 'border-accent/50 bg-accent-soft text-accent' : 'border-border bg-panel2 text-muted hover:text-text'"
                @click="viewMode = 'edit'"
              >
                <Pencil class="h-3 w-3" />
                {{ t('filesEdit') }}
              </button>
              <button
                type="button"
                class="inline-flex items-center gap-1 rounded-lg border px-2.5 py-1.5 text-[11px] transition-colors"
                :class="viewMode === 'preview' ? 'border-accent/50 bg-accent-soft text-accent' : 'border-border bg-panel2 text-muted hover:text-text'"
                @click="viewMode = 'preview'"
              >
                <Eye class="h-3 w-3" />
                {{ t('filesPreview') }}
              </button>
            </template>
            <button
              v-if="isText"
              type="button"
              class="ms-auto inline-flex items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-[11px] font-semibold text-[#0b1020] transition-colors hover:bg-accent-strong disabled:opacity-40"
              :disabled="!dirty || saving"
              @click="saveFile()"
            >
              <LoaderCircle v-if="saving" class="spin h-3.5 w-3.5" />
              <Save v-else class="h-3.5 w-3.5" />
              {{ t('filesSave') }}
            </button>
          </div>

          <div class="min-h-0 flex-1 overflow-auto p-3">
            <div v-if="fileLoading" class="flex flex-col gap-2 p-1">
              <div class="skeleton h-3 w-1/3"></div>
              <div class="skeleton h-3 w-2/3"></div>
              <div class="skeleton h-3 w-1/2"></div>
              <div class="skeleton h-3 w-3/4"></div>
              <div class="skeleton h-3 w-2/5"></div>
            </div>
            <div
              v-else-if="error"
              class="rounded-xl border border-danger/30 bg-danger-soft p-3 text-[11.5px] leading-6 text-danger"
            >
              {{ error }}
            </div>
            <template v-else-if="fileData">
              <div v-if="isImage" class="flex min-h-[300px] items-center justify-center rounded-xl border border-border bg-code-bg/50 p-3">
                <img :src="rawUrl(selectedPath || '')" class="max-h-[520px] max-w-full object-contain" alt="" />
              </div>
              <iframe
                v-else-if="isPdf"
                :src="rawUrl(selectedPath || '')"
                class="h-[520px] w-full rounded-xl border border-border bg-white"
              ></iframe>
              <template v-else-if="isText">
                <div v-if="canPreview && viewMode === 'preview'" class="rounded-xl border border-border bg-panel2/30 p-4">
                  <MarkdownView v-if="isMarkdown" :source="editingText" />
                  <iframe
                    v-else-if="isHtml"
                    :srcdoc="editingText"
                    class="h-[500px] w-full rounded-lg border border-border bg-white"
                    sandbox="allow-scripts" referrerpolicy="no-referrer"
                  ></iframe>
                </div>
                <textarea
                  v-else
                  v-model="editingText"
                  dir="ltr"
                  spellcheck="false"
                  class="mono h-[560px] w-full resize-none rounded-xl border border-border bg-code-bg p-3 text-[12px] leading-6 outline-none focus:border-accent/40"
                ></textarea>
              </template>
              <div
                v-else
                class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-xs text-muted"
              >
                <FileText class="h-6 w-6 opacity-40" />
                <span>{{ t('filesBinary') }}</span>
              </div>
            </template>
          </div>
        </div>
      </aside>
    </Transition>
  </Teleport>
</template>
