<script setup lang="ts">
import { ref, watch } from 'vue'
import { X, GitBranch, LoaderCircle } from 'lucide-vue-next'
import {
  activeProject,
  displayProjectPath,
  createWorktreeSession,
  toast,
  worktreeModalOpen,
} from '../lib/store'
import { t } from '../lib/i18n'

const branch = ref('')
const name = ref('')
const creating = ref(false)

watch(worktreeModalOpen, (open) => {
  if (open) {
    branch.value = ''
    name.value = ''
  }
})

async function submit() {
  if (creating.value) return
  creating.value = true
  try {
    const res = await createWorktreeSession(name.value, branch.value)
    worktreeModalOpen.value = false
    toast(t('worktreeCreated', { branch: res.branch }), 'success')
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    creating.value = false
  }
}
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="worktreeModalOpen"
        class="fixed inset-0 z-[64] flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
        @mousedown.self="worktreeModalOpen = false"
      >
        <div class="w-full max-w-md overflow-hidden rounded-2xl border border-border bg-panel shadow-[var(--shadow)]">
          <div class="flex items-center justify-between border-b border-border/70 px-5 py-4">
            <div class="flex items-center gap-2.5">
              <div class="flex h-8 w-8 items-center justify-center rounded-xl bg-accent-soft text-accent">
                <GitBranch class="h-4 w-4" />
              </div>
              <div>
                <div class="text-sm font-bold">{{ t('worktreeTitle') }}</div>
                <div class="mono mt-0.5 max-w-[260px] truncate text-[10.5px] text-muted" dir="ltr">{{ displayProjectPath(activeProject) }}</div>
              </div>
            </div>
            <button
              type="button"
              class="rounded-lg p-1.5 text-muted hover:bg-panel2 hover:text-text"
              @click="worktreeModalOpen = false"
            >
              <X class="h-4 w-4" />
            </button>
          </div>
          <div class="px-5 py-4">
            <p class="mb-4 text-xs leading-6 text-muted">{{ t('worktreeDesc') }}</p>
            <div class="mb-3">
              <label class="mb-1.5 block text-xs font-medium">{{ t('worktreeBranch') }}</label>
              <input
                v-model="branch"
                dir="ltr"
                placeholder="agy/feature-name"
                class="mono w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                @keydown.enter.prevent="submit()"
              />
            </div>
            <div>
              <label class="mb-1.5 block text-xs font-medium">{{ t('worktreeName') }}</label>
              <input
                v-model="name"
                dir="ltr"
                placeholder="feature-name"
                class="mono w-full rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                @keydown.enter.prevent="submit()"
              />
            </div>
          </div>
          <div class="flex items-center justify-end gap-2 border-t border-border/70 px-5 py-3">
            <button
              type="button"
              class="rounded-xl px-3.5 py-2 text-xs text-muted hover:bg-panel2 hover:text-text"
              @click="worktreeModalOpen = false"
            >
              {{ t('cancel') }}
            </button>
            <button
              type="button"
              :disabled="creating"
              class="inline-flex items-center gap-1.5 rounded-xl bg-accent px-4 py-2 text-xs font-semibold text-[#0b1020] hover:bg-accent-strong disabled:opacity-50"
              @click="submit()"
            >
              <LoaderCircle v-if="creating" class="spin h-3.5 w-3.5" />
              <GitBranch v-else class="h-3.5 w-3.5" />
              {{ t('worktreeCreate') }}
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
