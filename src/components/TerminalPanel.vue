<script setup lang="ts">
import { computed, markRaw, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Plus, X, MessageSquarePlus, Terminal as TerminalIcon, Eraser, CircleStop } from 'lucide-vue-next'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import '@xterm/xterm/css/xterm.css'
import {
  activeProject,
  insertComposerText,
  terminalOpen,
  toast,
  updateHostContext,
} from '../lib/store'
import { apiToken } from '../lib/api'
import { t } from '../lib/i18n'
import { registerTerminalContext } from '../lib/terminalContext'

interface TermTab {
  id: number
  title: string
  term: Terminal | null
  fit: FitAddon | null
  ws: WebSocket | null
  connected: boolean
  decoder: TextDecoder
  resizeObs: ResizeObserver | null
  el: HTMLElement | null
  resizeTimer: ReturnType<typeof setTimeout> | null
  ctxTimer: ReturnType<typeof setTimeout> | null
}

let nextTabId = 1
const tabs = ref<TermTab[]>([])
const activeId = ref(0)
const active = computed<TermTab | null>(() => {
  if (!tabs.value.length) return null
  return tabs.value.find((x) => x.id === activeId.value) || tabs.value[0]
})

function makeTab(): TermTab {
  const id = nextTabId++
  return {
    id,
    title: `bash ${id}`,
    term: null,
    fit: null,
    ws: null,
    connected: false,
    decoder: new TextDecoder(),
    resizeObs: null,
    el: null,
    resizeTimer: null,
    ctxTimer: null,
  }
}

function ensureTab() {
  if (!tabs.value.length) addTab()
}

function addTab() {
  const tab = makeTab()
  tabs.value.push(tab)
  activeId.value = tab.id
  nextTick(() => fitActive())
}

function attachTerminal(tab: TermTab, el: any) {
  if (!el) return
  if (tab.el === el && tab.term) return
  tab.el = el as HTMLElement
  if (tab.term) return
  const styles = getComputedStyle(document.documentElement)
  const bg = styles.getPropertyValue('--code-bg').trim() || '#101114'
  const fg = styles.getPropertyValue('--text').trim() || '#ececef'
  const accent = styles.getPropertyValue('--accent').trim() || '#7aa2ff'
  const term = markRaw(
    new Terminal({
      fontFamily: '"JetBrains Mono Variable", "Vazirmatn Variable", ui-monospace, SFMono-Regular, monospace',
      fontSize: 12,
      lineHeight: 1.45,
      cursorBlink: true,
      scrollback: 5000,
      theme: {
        background: bg,
        foreground: fg,
        cursor: accent,
        selectionBackground: 'rgba(122, 162, 255, 0.3)',
      },
    }),
  )
  const fit = markRaw(new FitAddon())
  term.loadAddon(fit)
  term.open(tab.el)
  tab.term = term
  tab.fit = fit
  connectTab(tab)
  term.onData((data) => {
    const ws = tab.ws
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify({ type: 'input', data }))
    }
  })
  const obs = new ResizeObserver(() => {
    if (tab.resizeTimer) clearTimeout(tab.resizeTimer)
    tab.resizeTimer = setTimeout(() => {
      if (tab.el && tab.el.clientWidth > 0 && tab.el.clientHeight > 0) {
        try {
          fit.fit()
          sendResize(tab)
        } catch {
          /* ignore */
        }
      }
    }, 80)
  })
  obs.observe(tab.el)
  tab.resizeObs = obs
  setTimeout(() => fitActive(), 30)
}

function connectTab(tab: TermTab) {
  if (tab.ws && (tab.ws.readyState === WebSocket.OPEN || tab.ws.readyState === WebSocket.CONNECTING)) {
    return
  }
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:'
  const params = new URLSearchParams({
    token: apiToken,
    cwd: activeProject.value || '',
    cols: String(tab.term?.cols || 120),
    rows: String(tab.term?.rows || 30),
  })
  const ws = new WebSocket(`${proto}//${location.host}/ws/terminal?${params.toString()}`)
  ws.binaryType = 'arraybuffer'
  tab.ws = ws
  ws.onopen = () => {
    tab.connected = true
    sendResize(tab)
    fitActive()
  }
  ws.onmessage = (ev) => {
    if (typeof ev.data === 'string') {
      tab.term?.write(ev.data)
    } else if (ev.data instanceof ArrayBuffer) {
      const text = tab.decoder.decode(new Uint8Array(ev.data), { stream: true })
      tab.term?.write(text)
    }
    if (tab.ctxTimer) clearTimeout(tab.ctxTimer)
    tab.ctxTimer = setTimeout(() => {
      updateHostContext({
        terminalOutput: {
          tab: tab.title,
          output: terminalText(tab).slice(-8000),
        },
      })
    }, 800)
  }
  ws.onclose = () => {
    tab.connected = false
    tab.term?.write('\r\n\x1b[90m[disconnected]\x1b[0m\r\n')
  }
  ws.onerror = () => {
    /* handled by onclose */
  }
}

function sendResize(tab: TermTab) {
  const ws = tab.ws
  if (!ws || ws.readyState !== WebSocket.OPEN || !tab.term) return
  ws.send(JSON.stringify({ type: 'resize', cols: tab.term.cols, rows: tab.term.rows }))
}

function fitActive() {
  const tab = active.value
  if (!tab || !terminalOpen.value) return
  nextTick(() => {
    if (!tab.el || !tab.fit) return
    try {
      if (tab.el.clientWidth > 0 && tab.el.clientHeight > 0) {
        tab.fit.fit()
        sendResize(tab)
      }
      tab.term?.focus()
    } catch {
      /* ignore */
    }
  })
}

function disposeTab(tab: TermTab) {
  if (tab.resizeTimer) clearTimeout(tab.resizeTimer)
  if (tab.ctxTimer) clearTimeout(tab.ctxTimer)
  tab.resizeObs?.disconnect()
  tab.ws?.close()
  tab.ws = null
  tab.connected = false
  tab.term?.dispose()
  tab.term = null
  tab.fit = null
  tab.el = null
}

function closeTab(id: number) {
  const idx = tabs.value.findIndex((x) => x.id === id)
  if (idx < 0) return
  const [tab] = tabs.value.splice(idx, 1)
  if (tab) disposeTab(tab)
  if (!tabs.value.length) {
    addTab()
  } else if (activeId.value === id) {
    activeId.value = tabs.value[Math.max(0, idx - 1)].id
    nextTick(() => fitActive())
  }
}

function clearTab() {
  active.value?.term?.clear()
}

function sendCtrlC() {
  const tab = active.value
  if (tab?.ws && tab.ws.readyState === WebSocket.OPEN) {
    tab.ws.send(JSON.stringify({ type: 'input', data: '\x03' }))
    tab.term?.focus()
  }
}

function terminalText(tab: TermTab): string {
  const term = tab.term
  if (!term) return ''
  const buf = term.buffer.active
  const lines: string[] = []
  const start = Math.max(0, buf.length - 200)
  for (let i = start; i < buf.length; i++) {
    const line = buf.getLine(i)
    if (line) lines.push(line.translateToString(true))
  }
  return lines.join('\n').trim()
}

function sendOutputToComposer() {
  const tab = active.value
  if (!tab) return
  const text = terminalText(tab)
  if (!text) return
  insertComposerText(`Terminal output:\n${text.slice(-6000)}`)
  toast(t('terminalInserted'), 'success')
}

watch(terminalOpen, (open) => {
  if (open) {
    ensureTab()
    nextTick(() => fitActive())
  }
})

watch(activeId, () => {
  nextTick(() => fitActive())
})

function activeTerm() {
  return active.value?.term || null
}

onMounted(() => {
  registerTerminalContext({
    hasSelection: () => !!activeTerm()?.hasSelection(),
    getSelection: () => activeTerm()?.getSelection() || '',
    clearSelection: () => activeTerm()?.clearSelection(),
    selectAll: () => activeTerm()?.selectAll(),
    paste: (text: string) => {
      const term = activeTerm()
      if (!term) return false
      term.focus()
      term.paste(text)
      return true
    },
  })
})

onBeforeUnmount(() => {
  registerTerminalContext(null)
  for (const tab of tabs.value) disposeTab(tab)
})
</script>

<template>
  <Transition name="terminal">
    <section
      v-show="terminalOpen"
      class="flex h-[252px] shrink-0 flex-col border-t border-border bg-panel"
      data-terminal-panel
    >
      <!-- tabs bar -->
      <div class="flex shrink-0 items-center gap-1 border-b border-border/70 bg-panel2/40 px-2 py-1.5">
        <div class="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto">
          <div
            v-for="tab in tabs"
            :key="tab.id"
            class="flex shrink-0 items-center gap-1 rounded-lg px-2 py-1 text-[11px] transition-colors"
            :class="tab.id === active?.id ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-panel2 hover:text-text'"
          >
            <button type="button" class="flex items-center gap-1.5" @click="activeId = tab.id; nextTick(() => fitActive())">
              <TerminalIcon class="h-3 w-3" />
              <span class="mono">{{ tab.title }}</span>
              <span class="h-1.5 w-1.5 rounded-full" :class="tab.connected ? 'bg-success' : 'bg-muted/50'"></span>
            </button>
            <button
              type="button"
              class="rounded p-0.5 opacity-60 transition-colors hover:bg-panel3 hover:opacity-100"
              :title="t('close')"
              @click="closeTab(tab.id)"
            >
              <X class="h-2.5 w-2.5" />
            </button>
          </div>
          <button
            type="button"
            class="rounded-lg p-1.5 text-muted transition-colors hover:bg-panel2 hover:text-text"
            :title="t('terminalNewTab')"
            @click="addTab()"
          >
            <Plus class="h-3.5 w-3.5" />
          </button>
        </div>
        <div class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            class="inline-flex items-center gap-1.5 rounded-lg border border-border bg-panel2 px-2 py-1 text-[10.5px] text-muted transition-colors hover:border-accent/35 hover:text-accent disabled:opacity-40"
            :disabled="!active"
            :title="t('terminalSendToAgent')"
            @click="sendOutputToComposer()"
          >
            <MessageSquarePlus class="h-3 w-3" />
            <span class="hidden md:inline">{{ t('terminalSendToAgent') }}</span>
          </button>
          <button
            type="button"
            class="rounded-lg p-1.5 text-muted transition-colors hover:bg-panel2 hover:text-danger"
            :title="t('terminalCancel')"
            @click="sendCtrlC()"
          >
            <CircleStop class="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            class="rounded-lg p-1.5 text-muted transition-colors hover:bg-panel2 hover:text-text"
            :title="t('terminalClear')"
            @click="clearTab()"
          >
            <Eraser class="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            class="rounded-lg p-1.5 text-muted transition-colors hover:bg-panel2 hover:text-text"
            :title="t('closePanel')"
            @click="terminalOpen = false"
          >
            <X class="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <!-- real PTY terminals -->
      <div class="relative min-h-0 flex-1 overflow-hidden bg-code-bg">
        <div
          v-for="tab in tabs"
          v-show="tab.id === active?.id"
          :key="tab.id"
          :ref="(el) => attachTerminal(tab, el)"
          class="terminal-host h-full w-full"
        ></div>
      </div>
    </section>
  </Transition>
</template>
