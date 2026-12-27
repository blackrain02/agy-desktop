<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  Circle,
  CircleAlert,
  CircleCheck,
  PanelLeftClose,
  PanelLeftOpen,
  Search,
  Settings,
  UserRound,
} from 'lucide-vue-next'
import logoUrl from '../assets/antigravity-logo.svg'
import {
  accountsOpen,
  refreshStatus,
  settingsOpen,
  sidebarCollapsed,
  status,
  togglePalette,
  toggleSidebar,
} from '../lib/store'
import { t } from '../lib/i18n'

const isDesktopShell = typeof window !== 'undefined' && !!window.ipc?.postMessage
const maximized = ref(false)
const statusTitle = computed(() => {
  if (!status.value) return 'agy status'
  if (!status.value.loggedIn) return t('notLoggedIn')
  return status.value.version ? `${t('loggedIn')} · v${status.value.version}` : t('loggedIn')
})

function send(action: 'minimize' | 'toggle-maximize' | 'close' | 'drag') {
  try {
    window.ipc?.postMessage(`window:${action}`)
  } catch {
    /* ignore */
  }
}

function isControlTarget(target: EventTarget | null): boolean {
  return target instanceof Element && !!target.closest('button, input, select, textarea, a, [data-no-drag]')
}

function onTitlebarMouseDown(e: MouseEvent) {
  if (e.button !== 0 || e.detail >= 2) return
  if (isControlTarget(e.target)) return
  send('drag')
}

function onTitlebarDoubleClick(e: MouseEvent) {
  if (isControlTarget(e.target)) return
  send('toggle-maximize')
}

function openPalette() {
  togglePalette()
}

function minimize() {
  send('minimize')
}

function toggleMaximize() {
  send('toggle-maximize')
}

function close() {
  send('close')
}

function onWindowState(e: Event) {
  const detail = (e as CustomEvent<{ maximized?: boolean }>).detail
  if (detail && typeof detail.maximized === 'boolean') {
    maximized.value = detail.maximized
  }
}

onMounted(() => window.addEventListener('agy-window-state', onWindowState))
onBeforeUnmount(() => window.removeEventListener('agy-window-state', onWindowState))
</script>

<template>
  <header
    v-if="isDesktopShell"
    dir="ltr"
    class="titlebar relative flex h-10 shrink-0 select-none items-center border-b border-border/60"
    data-titlebar
    @mousedown="onTitlebarMouseDown"
    @dblclick="onTitlebarDoubleClick"
  >
    <div class="flex shrink-0 items-center gap-1 ps-2">
      <div class="flex h-7 w-7 shrink-0 items-center justify-center" title="agy desktop">
        <img
          :src="logoUrl"
          alt=""
          class="titlebar-logo pointer-events-none h-[18px] w-[18px] object-contain"
          draggable="false"
        />
      </div>
      <button
        type="button"
        class="titlebar-btn flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-panel2 hover:text-text"
        :title="t('settings')"
        :aria-label="t('settings')"
        data-titlebar-settings
        @click.stop="settingsOpen = true"
      >
        <Settings class="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        class="titlebar-btn flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-panel2 hover:text-text"
        :title="sidebarCollapsed ? t('expandSidebar') : t('collapseSidebar')"
        :aria-label="sidebarCollapsed ? t('expandSidebar') : t('collapseSidebar')"
        data-titlebar-sidebar
        @click.stop="toggleSidebar()"
      >
        <PanelLeftOpen v-if="sidebarCollapsed" class="h-3.5 w-3.5" />
        <PanelLeftClose v-else class="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        class="titlebar-btn flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-panel2 hover:text-text"
        :title="t('accountsTitle')"
        :aria-label="t('accountsTitle')"
        data-titlebar-accounts
        @click.stop="accountsOpen = true"
      >
        <UserRound class="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        class="titlebar-btn flex h-7 w-7 items-center justify-center rounded-lg transition-colors hover:bg-panel2"
        :title="statusTitle"
        :aria-label="statusTitle"
        data-titlebar-status
        @click.stop="refreshStatus()"
      >
        <CircleCheck v-if="status?.loggedIn" class="h-3.5 w-3.5 text-success" />
        <CircleAlert v-else-if="status" class="h-3.5 w-3.5 text-danger" />
        <Circle v-else class="h-3.5 w-3.5 text-muted/60" />
      </button>
    </div>

    <div class="flex min-w-0 flex-1 justify-center px-3">
      <button
        type="button"
        class="flex h-7 w-full max-w-[340px] items-center gap-2 rounded-xl border border-border/70 bg-panel2/50 px-2.5 text-[11px] text-muted transition-colors hover:border-accent/40 hover:bg-panel2 hover:text-text"
        :title="`${t('commandPalette')} (F1 · Ctrl+K)`"
        data-titlebar-command
        @click.stop="openPalette()"
      >
        <Search class="h-3 w-3 shrink-0 text-accent/80" />
        <span class="min-w-0 flex-1 truncate text-start" dir="auto">{{ t('commandPalettePlaceholder') }}</span>
        <kbd class="mono shrink-0 rounded-md border border-border bg-panel px-1.5 py-px text-[9px] text-muted">F1</kbd>
      </button>
    </div>

    <div class="flex h-full shrink-0 items-center gap-1 pe-2" data-no-drag>
      <button
        type="button"
        class="titlebar-btn flex h-7 w-8 items-center justify-center rounded-lg text-muted transition-colors hover:bg-panel2 hover:text-text"
        :title="t('windowMinimize')"
        :aria-label="t('windowMinimize')"
        data-titlebar-minimize
        @click.stop="minimize()"
      >
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
          <path d="M0 5.5h10" stroke="currentColor" stroke-width="1" />
        </svg>
      </button>
      <button
        type="button"
        class="titlebar-btn flex h-7 w-8 items-center justify-center rounded-lg text-muted transition-colors hover:bg-panel2 hover:text-text"
        :title="maximized ? t('windowRestore') : t('windowMaximize')"
        :aria-label="maximized ? t('windowRestore') : t('windowMaximize')"
        data-titlebar-maximize
        @click.stop="toggleMaximize()"
      >
        <svg v-if="maximized" width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
          <rect x="0.5" y="2.5" width="7" height="7" stroke="currentColor" stroke-width="1" />
          <path d="M2.5 2.5V0.5h7v7h-2" stroke="currentColor" stroke-width="1" />
        </svg>
        <svg v-else width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
          <rect x="0.5" y="0.5" width="9" height="9" stroke="currentColor" stroke-width="1" />
        </svg>
      </button>
      <button
        type="button"
        class="titlebar-btn flex h-7 w-8 items-center justify-center rounded-lg text-muted transition-colors hover:bg-[#e81123] hover:text-white"
        :title="t('windowClose')"
        :aria-label="t('windowClose')"
        data-titlebar-close
        @click.stop="close()"
      >
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
          <path d="M0.5 0.5l9 9M9.5 0.5l-9 9" stroke="currentColor" stroke-width="1" />
        </svg>
      </button>
    </div>
  </header>
</template>
