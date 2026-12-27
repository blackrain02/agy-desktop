<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, watch } from 'vue'
import { X, RefreshCw, Plug, Settings } from 'lucide-vue-next'
import {
  activeProject,
  displayProjectPath,
  mcpData,
  mcpError,
  mcpLoading,
  mcpOpen,
  refreshMcp,
  settingsAgyRequest,
  settingsOpen,
} from '../lib/store'
import { t } from '../lib/i18n'

const servers = computed<any[]>(() => mcpData.value?.servers || [])

function refresh() {
  void refreshMcp()
}
function close() {
  mcpOpen.value = false
}
function openSettings() {
  settingsAgyRequest.value = true
  settingsOpen.value = true
  mcpOpen.value = false
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && mcpOpen.value) close()
}
watch(mcpOpen, (open) => {
  if (open) refresh()
})
watch(
  () => activeProject.value,
  () => {
    if (mcpOpen.value) refresh()
  },
)
onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="mcpOpen"
        class="fixed inset-0 z-[58] bg-black/40 backdrop-blur-[1px]"
        @mousedown.self="close()"
      ></div>
    </Transition>
    <Transition name="drawer">
      <aside
        v-if="mcpOpen"
        class="fixed right-0 top-0 z-[59] flex h-full w-[430px] max-w-[94vw] flex-col border-l border-border bg-panel shadow-[var(--shadow)]"
        data-mcp-drawer
      >
        <div class="flex items-center justify-between gap-2 border-b border-border/70 px-4 py-3.5">
          <div class="flex min-w-0 items-center gap-2.5">
            <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent">
              <Plug class="h-4 w-4" />
            </div>
            <div class="min-w-0">
              <div class="text-sm font-bold">{{ t('mcpTitle') }}</div>
              <div class="mt-0.5 truncate text-[10.5px] text-muted" dir="ltr">{{ displayProjectPath(activeProject) }}</div>
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-1">
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
              :title="t('refresh')"
              @click="refresh()"
            >
              <RefreshCw class="h-3.5 w-3.5" :class="mcpLoading ? 'spin' : ''" />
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
          <div v-if="mcpLoading && !mcpData" class="flex flex-col gap-2">
            <div
              v-for="i in 4"
              :key="i"
              class="flex items-start gap-2.5 rounded-xl border border-border/70 bg-panel2/25 px-3 py-2.5"
            >
              <div class="skeleton h-8 w-8 shrink-0 rounded-lg"></div>
              <div class="min-w-0 flex-1">
                <div class="skeleton h-3" :style="{ width: 30 + ((i * 17) % 35) + '%' }"></div>
                <div class="skeleton mt-2 h-2.5 w-2/3"></div>
              </div>
            </div>
          </div>
          <div
            v-else-if="mcpError"
            class="rounded-xl border border-danger/30 bg-danger-soft p-3 text-[11.5px] leading-6 text-danger"
          >
            <div class="font-semibold">{{ t('changesError') }}</div>
            <div class="break-words opacity-90">{{ mcpError }}</div>
            <button
              type="button"
              class="mt-2 rounded-lg border border-danger/30 px-2.5 py-1 text-[11px] hover:bg-danger/15"
              @click="refresh()"
            >
              {{ t('refresh') }}
            </button>
          </div>
          <div
            v-else-if="servers.length === 0"
            class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-xs text-muted"
          >
            <Plug class="h-6 w-6 opacity-40" />
            <span>{{ t('mcpEmpty') }}</span>
          </div>
          <div v-else class="flex flex-col gap-2">
            <div
              v-for="s in servers"
              :key="s.scope + ':' + s.name"
              class="flex items-start gap-2.5 rounded-xl border border-border/70 bg-panel2/25 px-3 py-2.5"
            >
              <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-border bg-panel text-accent">
                <Plug class="h-3.5 w-3.5" />
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex flex-wrap items-center gap-1.5">
                  <span class="mono truncate text-xs font-semibold text-text" dir="ltr">{{ s.name }}</span>
                  <span
                    class="shrink-0 rounded px-1.5 py-0.5 text-[9.5px]"
                    :class="s.scope === 'project' ? 'bg-accent-soft text-accent' : 'bg-panel2 text-muted'"
                  >{{ s.scope === 'project' ? t('mcpProjectScope') : t('mcpGlobalScope') }}</span>
                  <span class="shrink-0 rounded bg-panel2 px-1.5 py-0.5 text-[9.5px] text-muted">{{ s.type }}</span>
                </div>
                <div class="mono mt-1 truncate text-[10.5px] text-muted" dir="ltr">{{ s.commandLine || s.url || '—' }}</div>
              </div>
            </div>
          </div>
        </div>

        <div class="flex items-center justify-between gap-3 border-t border-border/70 px-4 py-3">
          <span class="mono truncate text-[10px] text-muted" dir="ltr">{{ mcpData?.projectFile || '.mcp.json' }}</span>
          <button
            type="button"
            class="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-border bg-panel2 px-3 py-1.5 text-[11px] font-medium text-text transition-colors hover:border-accent/40 hover:text-accent"
            @click="openSettings"
          >
            <Settings class="h-3.5 w-3.5" />
            {{ t('mcpManage') }}
          </button>
        </div>
      </aside>
    </Transition>
  </Teleport>
</template>
