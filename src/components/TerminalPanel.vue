<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { Plus, X, LoaderCircle, Trash2, MessageSquarePlus, Terminal as TerminalIcon } from 'lucide-vue-next'
import { activeProject, insertComposerText, terminalOpen, toast } from '../lib/store'
import { api } from '../lib/api'
import { t } from '../lib/i18n'

interface TermLine {
  kind: 'cmd' | 'out' | 'err' | 'meta'
  text: string
}

interface TermTab {
  id: number
  title: string
  lines: TermLine[]
  running: boolean
  runId: string | null
  input: string
  history: string[]
  historyIdx: number
}

let nextTabId = 1
function makeTab(): TermTab {
  const id = nextTabId++
  return {
    id,
    title: `bash ${id}`,
    lines: [],
    running: false,
    runId: null,
    input: '',
    history: [],
    historyIdx: -1,
  }
}

const tabs = ref<TermTab[]>([])
const activeId = ref<number>(0)
const scroller = ref<HTMLElement | null>(null)
const inputEl = ref<HTMLInputElement | null>(null)

const active = computed<TermTab | null>(() => {
  if (!tabs.value.length) return null
  return tabs.value.find((x) => x.id === activeId.value) || tabs.value[0]
})

function ensureTab() {
  if (!tabs.value.length) {
    const tab = makeTab()
    tabs.value.push(tab)
    activeId.value = tab.id
  }
}

function addTab() {
  const tab = makeTab()
  tabs.value.push(tab)
  activeId.value = tab.id
  nextTick(() => {
    inputEl.value?.focus()
    scroller.value?.scrollTo({ top: scroller.value.scrollHeight })
  })
}

function closeTab(id: number) {
  const idx = tabs.value.findIndex((x) => x.id === id)
  if (idx < 0) return
  tabs.value.splice(idx, 1)
  if (!tabs.value.length) {
    const tab = makeTab()
    tabs.value.push(tab)
    activeId.value = tab.id
  } else if (activeId.value === id) {
    activeId.value = tabs.value[Math.max(0, idx - 1)].id
  }
}

function scrollBottom() {
  nextTick(() => {
    const el = scroller.value
    if (el) el.scrollTop = el.scrollHeight
  })
}

async function runCommand() {
  ensureTab()
  const tab = active.value
  if (!tab || tab.running) return
  const cmd = tab.input.trim()
  if (!cmd) return
  tab.history.push(cmd)
  tab.historyIdx = -1
  tab.input = ''
  tab.running = true
  tab.runId = `${tab.id}:${Date.now()}:${Math.random().toString(36).slice(2)}`
  tab.lines.push({ kind: 'cmd', text: `$ ${cmd}` })
  scrollBottom()
  try {
    const res = await api.post<any>('/api/terminal/run', {
      id: tab.runId,
      cwd: activeProject.value,
      command: cmd,
      timeoutSecs: 300,
    })
    const out = String(res?.output || '')
    if (out) tab.lines.push({ kind: res?.code === 0 ? 'out' : 'err', text: out.replace(/\n$/, '') })
    if (res?.cancelled) tab.lines.push({ kind: 'meta', text: t('terminalCancelled') })
    else if (res?.timedOut) tab.lines.push({ kind: 'meta', text: t('terminalTimeout') })
    if (res?.truncated) tab.lines.push({ kind: 'meta', text: '… output truncated' })
    if (!res?.cancelled && typeof res?.code === 'number' && res.code !== 0) {
      tab.lines.push({ kind: 'meta', text: t('terminalExit', { code: res.code }) })
    }
  } catch (e: any) {
    tab.lines.push({ kind: 'err', text: e?.message || String(e) })
  } finally {
    tab.running = false
    tab.runId = null
    scrollBottom()
    nextTick(() => inputEl.value?.focus())
  }
}

async function cancelRun() {
  const tab = active.value
  if (!tab?.running || !tab.runId) return
  try {
    await api.post('/api/terminal/cancel', { id: tab.runId })
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  }
}

function onKeydown(e: KeyboardEvent) {
  const tab = active.value
  if (!tab) return
  if (e.key === 'ArrowUp') {
    if (!tab.history.length) return
    e.preventDefault()
    if (tab.historyIdx === -1) tab.historyIdx = tab.history.length - 1
    else if (tab.historyIdx > 0) tab.historyIdx--
    tab.input = tab.history[tab.historyIdx] || ''
    return
  }
  if (e.key === 'ArrowDown') {
    if (tab.historyIdx === -1) return
    e.preventDefault()
    if (tab.historyIdx < tab.history.length - 1) {
      tab.historyIdx++
      tab.input = tab.history[tab.historyIdx] || ''
    } else {
      tab.historyIdx = -1
      tab.input = ''
    }
  }
}

function clearTab() {
  const tab = active.value
  if (tab) tab.lines = []
}

function sendOutputToComposer() {
  const tab = active.value
  if (!tab) return
  const lastCmdIdx = [...tab.lines].map((l) => l.kind).lastIndexOf('cmd')
  if (lastCmdIdx < 0) return
  const cmd = tab.lines[lastCmdIdx].text.replace(/^\$\s*/, '')
  const output = tab.lines
    .slice(lastCmdIdx + 1)
    .filter((l) => l.kind !== 'meta')
    .map((l) => l.text)
    .join('\n')
    .trim()
  if (!output) return
  insertComposerText(`I ran this command in the project:\n$ ${cmd}\n\nOutput:\n${output}`)
  toast(t('terminalInserted'), 'success')
}

watch(terminalOpen, (open) => {
  if (open) {
    ensureTab()
    scrollBottom()
    nextTick(() => inputEl.value?.focus())
  }
})

watch(activeId, () => {
  scrollBottom()
  nextTick(() => inputEl.value?.focus())
})
</script>

<template>
  <Transition name="terminal">
    <section
      v-if="terminalOpen"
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
            <button type="button" class="flex items-center gap-1.5" @click="activeId = tab.id">
              <TerminalIcon class="h-3 w-3" />
              <span class="mono">{{ tab.title }}</span>
              <LoaderCircle v-if="tab.running" class="spin h-3 w-3" />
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
            :disabled="!active || active.lines.length === 0"
            :title="t('terminalSendToAgent')"
            @click="sendOutputToComposer()"
          >
            <MessageSquarePlus class="h-3 w-3" />
            <span class="hidden md:inline">{{ t('terminalSendToAgent') }}</span>
          </button>
          <button
            type="button"
            class="rounded-lg p-1.5 text-muted transition-colors hover:bg-panel2 hover:text-text"
            :title="t('terminalClear')"
            @click="clearTab()"
          >
            <Trash2 class="h-3.5 w-3.5" />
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

      <!-- output -->
      <div
        ref="scroller"
        class="mono min-h-0 flex-1 overflow-auto px-3 py-2 text-[11.5px] leading-6"
        dir="ltr"
      >
        <div v-if="!active || active.lines.length === 0" class="text-muted/70">
          {{ t('terminalTitle') }} · {{ activeProject }}
        </div>
        <div
          v-for="(line, i) in active?.lines || []"
          :key="i"
          class="whitespace-pre-wrap break-words"
          :class="{
            'text-accent': line.kind === 'cmd',
            'text-text/85': line.kind === 'out',
            'text-danger': line.kind === 'err',
            'text-muted text-[10.5px]': line.kind === 'meta',
          }"
        >{{ line.text }}</div>
        <div v-if="active?.running" class="flex items-center gap-2 text-[11px] text-muted">
          <LoaderCircle class="spin h-3 w-3" />
          {{ t('terminalRunning') }}
          <button
            type="button"
            class="rounded-md border border-danger/30 bg-danger-soft px-2 py-0.5 text-[10px] text-danger transition-colors hover:bg-danger/20"
            @click="cancelRun()"
          >
            {{ t('terminalCancel') }}
          </button>
        </div>
      </div>

      <!-- input -->
      <div class="flex shrink-0 items-center gap-2 border-t border-border/70 bg-code-bg/60 px-3 py-2">
        <span class="mono shrink-0 text-xs text-accent" dir="ltr">$</span>
        <input
          ref="inputEl"
          :value="active?.input || ''"
          dir="ltr"
          class="mono min-w-0 flex-1 bg-transparent text-[11.5px] text-text outline-none placeholder:text-muted/60"
          :placeholder="t('terminalPlaceholder')"
          :disabled="active?.running"
          @input="active && (active.input = ($event.target as HTMLInputElement).value)"
          @keydown.enter.prevent="runCommand()"
          @keydown="onKeydown"
        />
      </div>
    </section>
  </Transition>
</template>
