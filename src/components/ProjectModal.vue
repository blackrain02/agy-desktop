<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { X, Folder, FolderOpen, ArrowUp, Trash2, Check, Plus } from 'lucide-vue-next'
import { api } from '../lib/api'
import {
  activeProject,
  addProject,
  config,
  projectModalOpen,
  removeProject,
  selectProject,
  status,
  toast,
} from '../lib/store'
import { t } from '../lib/i18n'

const currentPath = ref('')
const parentPath = ref<string | null>(null)
const pathInput = ref('')
const entries = ref<{ name: string; path: string; isDir: boolean }[]>([])
const loading = ref(false)
const error = ref<string | null>(null)

const folders = computed(() => entries.value.filter((e) => e.isDir))

async function load(path?: string) {
  loading.value = true
  error.value = null
  try {
    const res = await api.get(`/api/fs/list?path=${encodeURIComponent(path || '')}`)
    currentPath.value = res.path || ''
    pathInput.value = currentPath.value
    parentPath.value = res.parent ?? null
    entries.value = Array.isArray(res.entries) ? res.entries : []
  } catch (e: any) {
    error.value = e?.message || String(e)
    entries.value = []
  } finally {
    loading.value = false
  }
}

watch(projectModalOpen, (open) => {
  if (open) {
    const start = activeProject.value || status.value?.home || ''
    pathInput.value = start
    load(start)
  }
})

function go(path: string) {
  load(path)
}

async function chooseCurrent() {
  if (!currentPath.value) return
  const ok = await addProject(currentPath.value)
  if (!ok) return
  projectModalOpen.value = false
  toast(t('saved'), 'success')
}

async function chooseExisting(path: string) {
  const ok = await selectProject(path)
  if (!ok) return
  projectModalOpen.value = false
}
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="projectModalOpen"
        class="fixed inset-0 z-[65] flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
        @mousedown.self="projectModalOpen = false"
      >
        <div
          class="flex max-h-[86vh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-border bg-panel shadow-[var(--shadow)]"
        >
          <div class="flex items-center justify-between border-b border-border/70 px-5 py-4">
            <div>
              <div class="text-sm font-bold">{{ t('projectModalTitle') }}</div>
              <div class="mt-0.5 text-[11px] text-muted">{{ t('projectModalHint') }}</div>
            </div>
            <button
              type="button"
              class="rounded-lg p-1.5 text-muted hover:bg-panel2 hover:text-text"
              @click="projectModalOpen = false"
            >
              <X class="h-4 w-4" />
            </button>
          </div>

          <div class="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-5 py-4">
            <!-- existing projects -->
            <div v-if="(config?.projects?.length || 0) > 0">
              <div class="mb-2 text-[11px] font-semibold text-muted">{{ t('existingProjects') }}</div>
              <div class="flex flex-col gap-1.5">
                <div
                  v-for="p in config?.projects || []"
                  :key="p"
                  class="flex items-center justify-between gap-2 rounded-xl border border-border bg-panel2/40 px-3 py-2"
                >
                  <button
                    type="button"
                    class="flex min-w-0 flex-1 items-center gap-2 text-start text-xs hover:text-accent"
                    @click="chooseExisting(p)"
                  >
                    <FolderOpen class="h-3.5 w-3.5 shrink-0 text-accent" />
                    <span class="mono min-w-0 flex-1 truncate" dir="ltr">{{ p }}</span>
                    <Check v-if="p === activeProject" class="h-3.5 w-3.5 shrink-0 text-accent" />
                  </button>
                  <button
                    v-if="(config?.projects?.length || 0) > 1"
                    type="button"
                    class="rounded-md p-1.5 text-muted hover:bg-panel3 hover:text-danger"
                    @click="removeProject(p)"
                  >
                    <Trash2 class="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            </div>

            <!-- browser -->
            <div class="flex min-h-0 flex-1 flex-col">
              <div class="mb-2 text-[11px] font-semibold text-muted">{{ t('project') }}</div>
              <div class="mb-2 flex items-center gap-2">
                <button
                  type="button"
                  class="rounded-lg border border-border bg-panel2 p-2 text-muted hover:text-text disabled:opacity-40"
                  :disabled="!parentPath"
                  :title="t('parentFolder')"
                  @click="parentPath && go(parentPath)"
                >
                  <ArrowUp class="h-3.5 w-3.5" />
                </button>
                <input
                  v-model="pathInput"
                  dir="ltr"
                  :placeholder="t('pathPlaceholder')"
                  class="mono min-w-0 flex-1 rounded-lg border border-border bg-panel2/60 px-3 py-2 text-xs outline-none focus:border-accent/50"
                  @keydown.enter.prevent="go(pathInput)"
                />
                <button
                  type="button"
                  class="rounded-lg border border-border bg-panel2 px-3 py-2 text-xs hover:bg-panel3"
                  @click="go(pathInput)"
                >
                  {{ t('go') }}
                </button>
              </div>

              <div
                class="min-h-[180px] flex-1 overflow-y-auto rounded-xl border border-border bg-code-bg/60 p-1.5"
              >
                <div v-if="loading" class="flex flex-col gap-1 p-1">
                  <div v-for="i in 7" :key="i" class="flex items-center gap-2 px-2.5 py-1.5">
                    <div class="skeleton h-3.5 w-3.5 shrink-0 rounded"></div>
                    <div
                      class="skeleton h-3"
                      :style="{ width: 24 + ((i * 17) % 48) + '%' }"
                    ></div>
                  </div>
                </div>
                <div
                  v-else-if="error"
                  class="px-3 py-6 text-center text-xs leading-6 text-danger"
                >
                  {{ error }}
                </div>
                <div
                  v-else-if="folders.length === 0"
                  class="px-3 py-6 text-center text-xs text-muted"
                >
                  {{ t('noFolders') }}
                </div>
                <button
                  v-for="f in folders"
                  :key="f.path"
                  type="button"
                  class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-start text-xs transition-colors hover:bg-panel2"
                  @click="go(f.path)"
                >
                  <Folder class="h-3.5 w-3.5 shrink-0 text-accent/80" />
                  <span class="truncate">{{ f.name }}</span>
                </button>
              </div>
            </div>
          </div>

          <div class="flex items-center justify-between gap-2 border-t border-border/70 px-5 py-3">
            <button
              type="button"
              class="rounded-xl px-3 py-2 text-xs text-muted hover:bg-panel2 hover:text-text"
              @click="projectModalOpen = false"
            >
              {{ t('cancel') }}
            </button>
            <button
              type="button"
              class="inline-flex items-center gap-2 rounded-xl bg-accent px-4 py-2 text-xs font-semibold text-[#0b1020] transition-colors hover:bg-accent-strong disabled:opacity-40"
              :disabled="!currentPath"
              @click="chooseCurrent()"
            >
              <Plus class="h-3.5 w-3.5" />
              {{ t('selectFolder') }}
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
