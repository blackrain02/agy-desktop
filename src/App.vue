<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from 'vue'
import {
  GitBranch,
  X,
  CircleAlert,
  LogIn,
  RefreshCw,
  LoaderCircle,
  CircleCheck,
  Copy,
} from 'lucide-vue-next'
import Sidebar from './components/Sidebar.vue'
import ChatView from './components/ChatView.vue'
import Composer from './components/Composer.vue'
import SettingsModal from './components/SettingsModal.vue'
import ProjectModal from './components/ProjectModal.vue'
import PermissionsModal from './components/PermissionsModal.vue'
import AccountsModal from './components/AccountsModal.vue'
import {
  activeProject,
  closeCurrent,
  config,
  copyText,
  creating,
  disposeApp,
  forkCurrent,
  initApp,
  loadingSession,
  openLogin,
  refreshStatus,
  running,
  snapshot,
  status,
  toasts,
} from './lib/store'
import { t } from './lib/i18n'

const pageTitle = computed(() => {
  const snap = snapshot.value
  if (!snap) return t('newSession')
  return config.value?.sessionTitles?.[snap.sessionId] || snap.title || t('newSession')
})

async function copySessionId() {
  if (!snapshot.value?.sessionId) return
  const ok = await copyText(snapshot.value.sessionId)
  if (ok) toasts.value.push({ id: Date.now(), type: 'success', message: t('copied') })
}

onMounted(() => {
  void initApp()
})
onBeforeUnmount(() => disposeApp())
</script>

<template>
  <div class="flex h-screen w-screen overflow-hidden bg-bg text-text">
    <Sidebar />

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
              <span v-else class="truncate" dir="ltr">{{ activeProject }}</span>
            </div>
          </div>
        </div>

        <div class="flex shrink-0 items-center gap-1.5">
          <template v-if="snapshot?.sessionId && !loadingSession">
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
      <Composer />
    </main>

    <!-- modals -->
    <PermissionsModal />
    <SettingsModal />
    <ProjectModal />
    <AccountsModal />

    <!-- toasts -->
    <Teleport to="body">
      <div class="pointer-events-none fixed bottom-4 end-4 z-[100] flex flex-col gap-2">
        <TransitionGroup name="fade">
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
