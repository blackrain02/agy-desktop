<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import {
  ChevronDown,
  FilePen,
  FileText,
  Terminal,
  Search,
  Trash2,
  Globe,
  Wrench,
  CircleCheck,
  CircleX,
  LoaderCircle,
  ExternalLink,
  Brain,
  FolderOpen,
} from 'lucide-vue-next'
import { t } from '../lib/i18n'
import { api } from '../lib/api'
import { toast } from '../lib/store'
import { calcDirection } from '../lib/bidi'

const props = defineProps<{ part: any; embedded?: boolean }>()

// All tool cards start collapsed; the user expands the ones they want to inspect.
const expanded = ref(false)

const status = computed<string>(() => props.part?.status || 'pending')

const elapsed = ref(0)
let timer: ReturnType<typeof setInterval> | null = null
let startedAt = 0

function startElapsed() {
  if (timer) return
  startedAt = Date.now()
  elapsed.value = 0
  timer = setInterval(() => {
    elapsed.value = Math.floor((Date.now() - startedAt) / 1000)
  }, 1000)
}
function stopElapsed() {
  if (timer) {
    clearInterval(timer)
    timer = null
  }
}
watch(
  status,
  (s) => {
    if (s === 'in_progress') {
      startElapsed()
    } else {
      stopElapsed()
    }
  },
  { immediate: true },
)
onBeforeUnmount(stopElapsed)

const statusText = computed(() => {
  if (status.value === 'in_progress' && elapsed.value > 0) {
    return `${statusLabel.value} · ${elapsed.value}s`
  }
  return statusLabel.value
})
const statusLabel = computed(() => {
  switch (status.value) {
    case 'in_progress':
      return t('toolRunning')
    case 'completed':
      return t('toolCompleted')
    case 'failed':
    case 'error':
      return t('toolFailed')
    default:
      return t('toolPending')
  }
})

const icon = computed(() => {
  const k = (props.part?.kind || '').toLowerCase()
  if (k === 'edit' || k === 'delete' || (props.part?.name || '').includes('write')) {
    return k === 'delete' ? Trash2 : FilePen
  }
  if (k === 'read' || (props.part?.name || '').includes('read')) return FileText
  if (k === 'execute') return Terminal
  if (k === 'search' || k === 'fetch') return k === 'fetch' ? Globe : Search
  if (k === 'think') return Brain
  if (k === 'move') return FolderOpen
  return Wrench
})

const summary = computed(() => {
  const p = props.part || {}
  const raw = p.rawInput || p.args || {}
  if (typeof raw.CommandLine === 'string' && raw.CommandLine.trim()) return raw.CommandLine
  if (p.title) return p.title
  if (typeof raw.Path === 'string') return raw.Path
  if (typeof raw.path === 'string') return raw.path
  if (typeof raw.Pattern === 'string') return raw.Pattern
  if (typeof raw.Query === 'string') return raw.Query
  if (typeof raw.DirectoryPath === 'string') return raw.DirectoryPath
  if (typeof raw.Action === 'string') {
    const task = typeof raw.TaskId === 'string' ? raw.TaskId.split('/').pop() : ''
    return task ? `${raw.Action} · ${task}` : raw.Action
  }
  return p.name || 'tool'
})

const diffs = computed<any[]>(() => {
  const content = props.part?.content
  if (!Array.isArray(content)) return []
  return content.filter((c: any) => c && c.type === 'diff')
})

const contentTexts = computed<string[]>(() => {
  const content = props.part?.content
  if (!Array.isArray(content)) return []
  return content
    .filter((c: any) => c && c.type === 'content' && c.content?.type === 'text')
    .map((c: any) => String(c.content.text || ''))
})

const contentImages = computed<string[]>(() => {
  const content = props.part?.content
  if (!Array.isArray(content)) return []
  return content
    .filter((c: any) => c && c.type === 'content' && c.content?.type === 'image' && c.content?.data)
    .map((c: any) => `data:${c.content.mimeType || 'image/png'};base64,${c.content.data}`)
})

const outputText = computed<string>(() => {
  const raw = props.part?.rawOutput
  if (typeof raw === 'string') return raw
  if (raw && typeof raw.output === 'string') return raw.output
  return ''
})

const hasRawInput = computed(() => !!(props.part?.rawInput || props.part?.args))

const hasBody = computed(
  () =>
    diffs.value.length > 0 ||
    contentTexts.value.length > 0 ||
    contentImages.value.length > 0 ||
    !!outputText.value ||
    hasRawInput.value,
)

function stringifyPreview(value: any, max = 12000): string {
  try {
    const s = JSON.stringify(
      value,
      (_key, val) => {
        if (typeof val === 'string' && val.length > 4000) {
          return `${val.slice(0, 4000)}… (${val.length} chars)`
        }
        return val
      },
      2,
    )
    return s.length > max ? `${s.slice(0, max)}\n…` : s
  } catch {
    return String(value).slice(0, max)
  }
}

const rawInputJson = computed(() => {
  const raw = props.part?.rawInput || props.part?.args
  if (!raw) return ''
  return stringifyPreview(raw)
})

interface DiffLine {
  type: 'same' | 'add' | 'del'
  text: string
}
interface DiffView {
  key: number
  path: string
  lines: DiffLine[]
  truncated: boolean
  totalLines: number
}

const MAX_DIFF_RENDER = 1200
const MAX_DP_LINES = 1200

function lineDiff(oldText: string, newText: string): { lines: DiffLine[]; truncated: boolean; totalLines: number } {
  const a = (oldText || '').split('\n')
  const b = (newText || '').split('\n')
  if (!oldText) {
    return {
      lines: b.slice(0, MAX_DIFF_RENDER).map((text) => ({ type: 'add' as const, text })),
      truncated: b.length > MAX_DIFF_RENDER,
      totalLines: b.length,
    }
  }
  if (a.length > MAX_DP_LINES || b.length > MAX_DP_LINES || a.length * b.length > 500000) {
    const lines: DiffLine[] = []
    for (const text of a.slice(0, 200)) lines.push({ type: 'del', text })
    if (a.length > 200) lines.push({ type: 'same', text: `… ${a.length - 200} more removed lines` })
    for (const text of b.slice(0, 800)) lines.push({ type: 'add', text })
    if (b.length > 800) lines.push({ type: 'same', text: `… ${b.length - 800} more added lines` })
    return { lines, truncated: true, totalLines: a.length + b.length }
  }
  const dp: number[][] = Array.from({ length: a.length + 1 }, () => new Array(b.length + 1).fill(0))
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1])
    }
  }
  const out: DiffLine[] = []
  let i = 0
  let j = 0
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) {
      out.push({ type: 'same', text: a[i] })
      i++
      j++
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      out.push({ type: 'del', text: a[i] })
      i++
    } else {
      out.push({ type: 'add', text: b[j] })
      j++
    }
  }
  while (i < a.length) out.push({ type: 'del', text: a[i++] })
  while (j < b.length) out.push({ type: 'add', text: b[j++] })
  return {
    lines: out.slice(0, MAX_DIFF_RENDER),
    truncated: out.length > MAX_DIFF_RENDER,
    totalLines: out.length,
  }
}

const diffViews = computed<DiffView[]>(() =>
  diffs.value.map((d: any, idx: number) => {
    const result = lineDiff(d.oldText || '', d.newText || '')
    return {
      key: idx,
      path: d.path || '',
      lines: result.lines,
      truncated: result.truncated,
      totalLines: result.totalLines,
    }
  }),
)

const textLimit = ref(5000)
const anyTextLong = computed(
  () =>
    contentTexts.value.some((txt) => txt.length > textLimit.value) ||
    outputText.value.length > textLimit.value,
)

function clipText(text: string): string {
  return text.length > textLimit.value ? `${text.slice(0, textLimit.value)}…` : text
}

function outputLines(text: string): { text: string; dir?: 'rtl' | 'ltr' }[] {
  return text.split('\n').map((line) => {
    const dir = calcDirection(line)
    return dir ? { text: line, dir } : { text: line }
  })
}

const summaryDir = computed(() => calcDirection(summary.value) || 'ltr')

async function openPath(path: string) {
  if (!path) return
  try {
    await api.post('/api/open', { path })
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  }
}
</script>

<template>
  <div
    class="tool-card relative overflow-hidden"
    :class="[
      embedded
        ? 'rounded-lg border border-border/60 bg-panel2/25'
        : 'rounded-xl border border-border bg-panel2/45',
      status === 'in_progress' ? 'tool-card-active' : '',
    ]"
  >
    <div v-if="status === 'in_progress'" class="tool-progress absolute inset-x-0 top-0 z-10 h-0.5"></div>
    <button
      type="button"
      class="flex w-full cursor-pointer items-center gap-2.5 px-3 py-2.5 text-start transition-colors hover:bg-panel2/70"
      :aria-expanded="expanded"
      @click="expanded = !expanded"
    >
      <span
        class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border bg-panel transition-colors duration-200"
        :class="{
          'border-accent/35 text-accent': status === 'in_progress',
          'border-success/30 text-success': status === 'completed',
          'border-danger/30 text-danger': status === 'failed' || status === 'error',
          'border-border text-muted': status !== 'in_progress' && status !== 'completed' && status !== 'failed' && status !== 'error',
        }"
      >
        <component :is="icon" class="h-3.5 w-3.5" />
      </span>
      <span class="min-w-0 flex-1">
        <span class="flex items-center gap-2">
          <span class="truncate text-xs font-semibold text-text">{{ part.name || 'tool' }}</span>
          <span
            class="inline-flex shrink-0 items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-medium transition-colors duration-200"
            :class="{
              'bg-accent-soft text-accent': status === 'in_progress',
              'bg-success/10 text-success': status === 'completed',
              'bg-danger-soft text-danger': status === 'failed' || status === 'error',
              'bg-panel3 text-muted': status !== 'in_progress' && status !== 'completed' && status !== 'failed' && status !== 'error',
            }"
          >
            <LoaderCircle v-if="status === 'in_progress'" class="spin h-2.5 w-2.5" />
            <CircleCheck v-else-if="status === 'completed'" class="h-2.5 w-2.5" />
            <CircleX v-else-if="status === 'failed' || status === 'error'" class="h-2.5 w-2.5" />
            {{ statusText }}
          </span>
        </span>
        <span class="mt-0.5 block truncate text-[11px] text-muted mono" :dir="summaryDir">{{ summary }}</span>
      </span>
      <ChevronDown
        class="h-4 w-4 shrink-0 text-muted transition-transform"
        :class="expanded ? 'rotate-180' : ''"
      />
    </button>

    <div v-if="expanded && (hasBody || status === 'in_progress')" class="reveal border-t border-border/70 px-3 py-2.5">
      <div
        v-if="status === 'in_progress'"
        class="mb-2 flex items-center gap-2 text-[11px] text-accent"
      >
        <LoaderCircle class="spin h-3 w-3 shrink-0" />
        <span class="font-medium">{{ t('working') }}</span>
        <span v-if="elapsed > 0" class="mono text-muted" dir="ltr">{{ elapsed }}s</span>
      </div>
      <!-- diffs -->
      <div v-for="dv in diffViews" :key="dv.key" class="mb-2.5 last:mb-0">
        <div class="mb-1.5 flex items-center justify-between gap-2">
          <span class="truncate text-[11px] text-muted mono" dir="ltr">{{ dv.path }}</span>
          <button
            v-if="dv.path.startsWith('/')"
            type="button"
            class="inline-flex shrink-0 items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] text-accent hover:bg-accent-soft"
            @click="openPath(dv.path)"
          >
            <ExternalLink class="h-3 w-3" />
            {{ t('openFile') }}
          </button>
        </div>
        <div
          class="code-block max-h-80 overflow-auto !m-0 !rounded-lg !text-[11.5px]"
          dir="ltr"
        >
          <div
            v-for="(ln, i) in dv.lines"
            :key="i"
            class="flex whitespace-pre px-3 font-mono leading-[1.7]"
            :class="{
              'bg-success/10 text-success': ln.type === 'add',
              'bg-danger/10 text-danger': ln.type === 'del',
            }"
          >
            <span class="w-4 shrink-0 select-none opacity-60">{{
              ln.type === 'add' ? '+' : ln.type === 'del' ? '-' : ' '
            }}</span>
            <span class="min-w-0 flex-1">{{ ln.text }}</span>
          </div>
          <div
            v-if="dv.truncated"
            class="border-t border-border/70 px-3 py-2 text-[10.5px] text-muted"
            dir="ltr"
          >
            … diff truncated ({{ dv.totalLines }} lines total) — open the file to see everything
          </div>
        </div>
      </div>

      <!-- text output (per-line direction so Persian text keeps proper bidi/parentheses) -->
      <div v-for="(txt, idx) in contentTexts" :key="idx" class="mb-2.5 last:mb-0">
        <div
          class="mono max-h-64 overflow-auto rounded-lg border border-border bg-code-bg px-2.5 py-2 text-[11.5px] leading-6 text-text/85"
          dir="ltr"
        >
          <div
            v-for="(ln, li) in outputLines(clipText(txt))"
            :key="li"
            class="code-line min-h-[1.5rem] whitespace-pre-wrap break-words"
            :dir="ln.dir"
          >{{ ln.text || '\u00A0' }}</div>
        </div>
      </div>

      <div v-if="outputText && contentTexts.length === 0" class="mb-2.5 last:mb-0">
        <div
          class="mono max-h-64 overflow-auto rounded-lg border border-border bg-code-bg px-2.5 py-2 text-[11.5px] leading-6 text-text/85"
          dir="ltr"
        >
          <div
            v-for="(ln, li) in outputLines(clipText(outputText))"
            :key="li"
            class="code-line min-h-[1.5rem] whitespace-pre-wrap break-words"
            :dir="ln.dir"
          >{{ ln.text || '\u00A0' }}</div>
        </div>
      </div>

      <div
        v-if="anyTextLong"
        class="mb-2.5 flex items-center justify-between gap-2 text-[10.5px] text-muted"
      >
        <button
          type="button"
          class="rounded-md border border-border bg-panel2 px-2 py-1 text-[10.5px] hover:text-text"
          @click="textLimit += 8000"
        >
          {{ t('showMore') }}
        </button>
      </div>

      <!-- images in tool content -->
      <div v-if="contentImages.length" class="flex flex-wrap gap-2">
        <img
          v-for="(src, idx) in contentImages"
          :key="idx"
          :src="src"
          class="max-h-64 max-w-full rounded-lg border border-border object-contain"
        />
      </div>

      <details
        v-if="rawInputJson && diffs.length === 0 && contentTexts.length === 0 && !outputText"
        class="text-[11px]"
        :open="status === 'in_progress'"
      >
        <summary class="cursor-pointer select-none text-muted hover:text-text">{{ t('input') }}</summary>
        <pre
          class="mono mt-1.5 max-h-64 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-code-bg p-2.5 text-[11px] leading-6 text-text/80"
          dir="ltr"
        >{{ rawInputJson }}</pre>
      </details>
    </div>
  </div>
</template>
