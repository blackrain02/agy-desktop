<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import logoUrl from '../assets/antigravity-logo.svg'
import { t } from '../lib/i18n'

const isDesktopShell = typeof window !== 'undefined' && !!window.ipc?.postMessage
const maximized = ref(false)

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
    class="titlebar flex h-9 shrink-0 select-none items-center border-b border-border/70 bg-panel"
    data-titlebar
    @mousedown="onTitlebarMouseDown"
    @dblclick="onTitlebarDoubleClick"
  >
    <div class="flex min-w-0 items-center gap-2 ps-3">
      <img :src="logoUrl" alt="" class="pointer-events-none h-4 w-4 shrink-0 object-contain" draggable="false" />
      <span class="pointer-events-none truncate text-[11.5px] font-semibold tracking-wide text-text/90">agy desktop</span>
    </div>
    <div class="min-w-0 flex-1 self-stretch"></div>
    <div class="flex h-full shrink-0 items-center" data-no-drag>
      <button
        type="button"
        class="titlebar-btn flex h-full w-[46px] items-center justify-center text-muted transition-colors hover:bg-panel2 hover:text-text"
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
        class="titlebar-btn flex h-full w-[46px] items-center justify-center text-muted transition-colors hover:bg-panel2 hover:text-text"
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
        class="titlebar-btn titlebar-close flex h-full w-[46px] items-center justify-center text-muted transition-colors hover:bg-[#e81123] hover:text-white"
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
