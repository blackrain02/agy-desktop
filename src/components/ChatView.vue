<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { ArrowDown, FolderOpen, X } from 'lucide-vue-next'
import logoUrl from '../assets/antigravity-logo.svg'
import {
  activeProject,
  creating,
  displayProjectPath,
  loadingSession,
  optimisticUserMessage,
  queuedItems,
  quickSend,
  removeQueuedMessage,
  running,
  snapshot,
  steeringSessions,
} from '../lib/store'
import { t, formatTime } from '../lib/i18n'
import { textDir } from '../lib/bidi'
import MessageItem from './MessageItem.vue'

const scroller = ref<HTMLElement | null>(null)
const atBottom = ref(true)

const optimisticMessage = computed(() => {
  const msg = optimisticUserMessage.value
  if (!msg) return null
  const sid = snapshot.value?.sessionId
  if (sid && msg.sessionId && msg.sessionId !== sid) return null
  return msg
})
const messages = computed(() => {
  const base = snapshot.value?.messages || []
  const pending = optimisticMessage.value
  if (!pending) return base
  if (base.some((m) => m.id === pending.id)) return base
  const last = base[base.length - 1]
  if (last && last.role === 'user' && last.text === pending.text) return base
  return [...base, pending]
})
const hasMessages = computed(() => messages.value.length > 0)
const working = computed(() => running.value || creating.value || !!optimisticMessage.value)
const queuedMessages = computed(() => {
  const id = snapshot.value?.sessionId
  return id ? queuedItems.value[id] || [] : []
})

// Heavy sessions: only mount the latest page of messages at once.
const PAGE_SIZE = 40
const visibleCount = ref(PAGE_SIZE)
const hiddenCount = computed(() => Math.max(0, messages.value.length - visibleCount.value))
const visibleMessages = computed(() => {
  if (hiddenCount.value <= 0) return messages.value
  return messages.value.slice(messages.value.length - visibleCount.value)
})
function showEarlier() {
  const el = scroller.value
  const prevHeight = el?.scrollHeight || 0
  visibleCount.value += PAGE_SIZE
  nextTick(() => {
    if (!el) return
    el.scrollTop = el.scrollHeight - prevHeight + el.scrollTop
  })
}

const lastAssistant = computed(() => {
  const msgs = messages.value
  for (let i = msgs.length - 1; i >= 0; i--) {
    if (msgs[i].role === 'assistant') return msgs[i]
  }
  return null
})

const activeTool = computed<any | null>(() => {
  if (!running.value) return null
  const msgs = messages.value
  for (let i = msgs.length - 1; i >= 0; i--) {
    const m = msgs[i]
    if (m.role !== 'assistant') continue
    for (let j = m.parts.length - 1; j >= 0; j--) {
      const p = m.parts[j]
      if (p.type === 'tool' && p.status === 'in_progress') return p
    }
    break
  }
  return null
})

const turnElapsed = ref(0)
let turnStartedAt = 0
let turnTimer: ReturnType<typeof setInterval> | null = null

function startTurnTimer() {
  if (turnTimer) return
  turnStartedAt = Date.now()
  turnElapsed.value = 0
  turnTimer = setInterval(() => {
    turnElapsed.value = Math.floor((Date.now() - turnStartedAt) / 1000)
  }, 1000)
}
function stopTurnTimer() {
  if (turnTimer) {
    clearInterval(turnTimer)
    turnTimer = null
  }
}
watch(
  working,
  (val) => {
    if (val) startTurnTimer()
    else stopTurnTimer()
  },
  { immediate: true },
)
onBeforeUnmount(stopTurnTimer)

const turnElapsedLabel = computed(() => {
  const m = Math.floor(turnElapsed.value / 60)
  const s = turnElapsed.value % 60
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`
})

const activeSteering = computed(() => {
  const id = snapshot.value?.sessionId
  return id ? steeringSessions.value[id] || '' : ''
})

const activityLabel = computed(() => {
  if (activeSteering.value) return t('sendingImmediately')
  const tool = activeTool.value
  if (tool) {
    const name = tool.title || tool.name || 'tool'
    return t('runningTool', { name })
  }
  return t('working')
})

const activityKey = computed(() => {
  if (activeSteering.value) return `steering:${activeSteering.value.slice(0, 40)}`
  const tool = activeTool.value
  if (!tool) return 'working'
  return `tool:${tool.id || tool.toolCallId || tool.name || 'tool'}`
})

function scrollToBottom(smooth = false) {
  const el = scroller.value
  if (!el) return
  el.scrollTo({ top: el.scrollHeight, behavior: smooth ? 'smooth' : 'auto' })
  atBottom.value = true
}

function onScroll() {
  const el = scroller.value
  if (!el) return
  const distance = el.scrollHeight - el.clientHeight - Math.abs(el.scrollTop)
  atBottom.value = distance < 120
}

// Shallow signature instead of a deep watcher over the whole messages array (tool outputs/diffs
// can be huge). Tracks new messages, streaming text length and active part status/count.
const scrollSignature = computed(() => {
  const msgs = messages.value
  const last = msgs[msgs.length - 1]
  if (!last) return '0'
  const parts = last.parts || []
  const partSig = parts
    .map((p: any) => `${p.type}:${(p.text || '').length}:${p.status || ''}:${p.content?.length || 0}`)
    .join(',')
  return `${msgs.length}|${parts.length}|${partSig}`
})
watch(scrollSignature, async () => {
  await nextTick()
  if (atBottom.value) scrollToBottom()
})

watch(
  () => snapshot.value?.sessionId,
  async () => {
    visibleCount.value = PAGE_SIZE
    atBottom.value = true
    await nextTick()
    scrollToBottom()
  },
)

watch(
  () => snapshot.value?.running,
  async (val) => {
    if (val) {
      atBottom.value = true
      await nextTick()
      scrollToBottom()
    }
  },
)

function fmt(n: any): string {
  const v = Number(n || 0)
  if (v >= 1_000_000) return (v / 1_000_000).toFixed(1) + 'M'
  if (v >= 1000) return (v / 1000).toFixed(1) + 'k'
  return String(v)
}

const usageLine = computed(() => {
  const snap = snapshot.value
  if (!snap || snap.running) return ''
  const tu = snap.usage?.turnUsage
  if (!tu) return ''
  return t('turnUsage', {
    input: fmt(tu.inputTokens),
    output: fmt(tu.outputTokens),
    cached: fmt(tu.cachedReadTokens),
  })
})

const projectName = computed(() => {
  const p = activeProject.value.replace(/\/+$/, '')
  return p.split('/').pop() || p
})

function openFolder() {
  if (!activeProject.value) return
  import('../lib/api').then(({ api }) => api.post('/api/open', { path: activeProject.value }).catch(() => {}))
}

</script>

<template>
  <div class="relative flex min-h-0 flex-1 flex-col">
    <div ref="scroller" class="min-h-0 flex-1 overflow-y-auto" @scroll="onScroll">
      <!-- loading previous session skeleton -->
      <div v-if="loadingSession" class="mx-auto w-full max-w-[840px] px-6 pb-8 pt-7">
        <div class="mb-5 flex items-center justify-between border-b border-border/70 pb-3">
          <div class="skeleton h-4 w-52"></div>
          <div class="skeleton h-3 w-24"></div>
        </div>
        <div class="mb-7 flex flex-col items-end gap-2">
          <div class="skeleton h-16 w-[48%] rounded-2xl"></div>
          <div class="skeleton h-2.5 w-16"></div>
        </div>
        <div class="mb-4 flex items-center gap-2">
          <div class="skeleton h-7 w-7 rounded-lg"></div>
          <div class="skeleton h-3 w-24"></div>
        </div>
        <div class="flex flex-col gap-2.5 ps-1">
          <div class="skeleton h-9 w-full rounded-xl"></div>
          <div class="skeleton h-14 w-full rounded-xl"></div>
          <div class="skeleton h-14 w-full rounded-xl"></div>
          <div class="skeleton h-3.5 w-[88%]"></div>
          <div class="skeleton h-3.5 w-[70%]"></div>
          <div class="skeleton h-3.5 w-[52%]"></div>
        </div>
      </div>

      <!-- empty state -->
      <div
        v-else-if="!hasMessages"
        class="mx-auto flex min-h-full w-full max-w-[760px] flex-col items-center justify-center px-6 py-10 text-center"
      >
        <div class="mb-5 flex h-16 w-16 items-center justify-center">
          <img :src="logoUrl" alt="agy" class="h-14 w-14 object-contain" />
        </div>
        <h1 class="mb-2 text-2xl font-bold tracking-tight">{{ t('emptyTitle') }}</h1>
        <p class="mb-1 max-w-lg text-sm leading-7 text-muted">
          {{ t('emptySubtitle', { path: projectName }) }}
        </p>
        <button
          type="button"
          class="mono mb-7 inline-flex max-w-full items-center gap-1.5 rounded-full border border-border bg-panel2/60 px-3 py-1 text-[11px] text-muted transition-colors hover:text-text"
          dir="ltr"
          @click="openFolder()"
        >
          <FolderOpen class="h-3 w-3 shrink-0" />
          <span class="truncate" dir="ltr">{{ displayProjectPath(activeProject) }}</span>
        </button>
        <div class="grid w-full max-w-[600px] gap-2.5 sm:grid-cols-3">
          <button
            type="button"
            class="rounded-xl border border-border bg-panel2/40 px-3.5 py-3 text-start text-xs leading-6 text-text/85 transition-colors hover:border-accent/35 hover:bg-panel2"
            @click="quickSend(t('suggestion1'))"
          >
            {{ t('suggestion1') }}
          </button>
          <button
            type="button"
            class="rounded-xl border border-border bg-panel2/40 px-3.5 py-3 text-start text-xs leading-6 text-text/85 transition-colors hover:border-accent/35 hover:bg-panel2"
            @click="quickSend(t('suggestion2'))"
          >
            {{ t('suggestion2') }}
          </button>
          <button
            type="button"
            class="rounded-xl border border-border bg-panel2/40 px-3.5 py-3 text-start text-xs leading-6 text-text/85 transition-colors hover:border-accent/35 hover:bg-panel2"
            @click="quickSend(t('suggestion3'))"
          >
            {{ t('suggestion3') }}
          </button>
        </div>
      </div>

      <!-- messages -->
      <div v-else class="mx-auto w-full max-w-[840px] px-6 pb-8 pt-7">
        <div v-if="snapshot?.title" class="mb-5 flex items-center justify-between gap-3 border-b border-border/70 pb-3">
          <h2 class="truncate text-sm font-semibold text-text/90">{{ snapshot.title }}</h2>
          <span v-if="snapshot.updatedAt" class="shrink-0 text-[10.5px] text-muted">
            {{ formatTime(snapshot.updatedAt) }}
          </span>
        </div>
        <div v-if="hiddenCount > 0" class="mb-5 flex justify-center">
          <button
            type="button"
            class="rounded-full border border-border bg-panel2/60 px-3.5 py-1.5 text-[11px] text-muted transition-colors hover:border-accent/35 hover:text-text"
            @click="showEarlier()"
          >
            {{ t('showEarlierMessages', { count: hiddenCount }) }}
          </button>
        </div>
        <template v-for="(msg, idx) in visibleMessages" :key="msg.id">
          <MessageItem
            :message="msg"
            :running="running"
            :is-last="!hiddenCount && idx === visibleMessages.length - 1"
          />
        </template>

        <Transition name="activity">
          <div v-if="working" class="mb-6 flex items-center gap-2.5 ps-1">
            <div
              class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-panel2/70 ring-1 ring-border"
            >
              <img :src="logoUrl" alt="agy" class="h-5 w-5 object-contain" />
            </div>
            <div class="dot-pulse flex shrink-0 items-center"><span></span><span></span><span></span></div>
            <span class="min-w-0 flex-1 truncate text-xs text-muted">
              <Transition name="fade" mode="out-in">
                <span :key="activityKey" class="inline-block max-w-full truncate align-bottom">{{ activityLabel }}</span>
              </Transition>
            </span>
            <span class="mono shrink-0 rounded-md border border-border bg-panel2/60 px-1.5 py-0.5 text-[10.5px] text-muted" dir="ltr">
              {{ turnElapsedLabel }}
            </span>
          </div>
        </Transition>

        <div
          v-for="q in queuedMessages"
          :key="q.id"
          class="message-in mb-4 flex flex-col items-end gap-1.5"
        >
          <div
            class="max-w-[88%] rounded-2xl rounded-ee-md border border-dashed border-accent/35 bg-panel2/45 px-4 py-3 text-[0.93rem] leading-8 text-text/85"
            :dir="textDir(q.text || '')"
          >
            <div class="mb-1 flex items-center justify-end gap-1.5 text-[10px] font-medium text-accent">
              <span>{{ t('queuedLabel') }}</span>
              <button
                type="button"
                class="rounded p-0.5 text-muted transition-colors hover:bg-danger-soft hover:text-danger"
                :title="t('removeQueued')"
                @click="removeQueuedMessage(snapshot?.sessionId || '', q.id)"
              >
                <X class="h-3 w-3" />
              </button>
            </div>
            <p style="white-space: pre-wrap">{{ q.text }}</p>
          </div>
        </div>

        <div class="mt-2 flex flex-wrap items-center gap-3 ps-1 text-[10.5px] text-muted">
          <span v-if="usageLine">{{ usageLine }}</span>
          <span v-if="snapshot?.stopReason === 'cancelled'">{{ t('stopped') }}</span>
        </div>
      </div>
    </div>

    <Transition name="fade">
      <button
        v-if="!atBottom && hasMessages"
        type="button"
        class="absolute bottom-[132px] end-1/2 z-10 flex h-9 w-9 translate-x-1/2 items-center justify-center rounded-full border border-border bg-panel text-muted shadow-[var(--shadow)] transition-colors hover:text-text rtl:-translate-x-1/2"
        @click="scrollToBottom(true)"
      >
        <ArrowDown class="h-4 w-4" />
      </button>
    </Transition>
  </div>
</template>
