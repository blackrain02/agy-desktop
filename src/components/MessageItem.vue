<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  Brain,
  ChevronDown,
  CircleAlert,
  CircleCheck,
  CircleX,
  LoaderCircle,
  FileText,
  ListTodo,
  Clock,
  Cpu,
  Gauge,
} from 'lucide-vue-next'
import type { Message } from '../lib/types'
import { formatTime, t } from '../lib/i18n'
import { config } from '../lib/store'
import { textDir } from '../lib/bidi'
import { formatDuration, formatTokens, tokensPerSecond, usageTotal } from '../lib/context'
import logoUrl from '../assets/antigravity-logo.svg'
import MarkdownView from './MarkdownView.vue'
import ToolCallCard from './ToolCallCard.vue'
import ToolGroup from './ToolGroup.vue'

const props = defineProps<{ message: Message; running?: boolean; isLast?: boolean }>()

const openThoughts = ref<Record<string, boolean>>({})

const isUser = computed(() => props.message.role === 'user')

const attachments = computed(() => {
  const blocks = props.message.blocks || []
  return blocks
    .map((b: any, idx: number) => {
      if (b?.type === 'image') {
        return {
          id: `img-${idx}`,
          kind: 'image',
          src: `data:${b.mimeType || 'image/png'};base64,${b.data || ''}`,
          name: 'image',
        }
      }
      if (b?.type === 'resource') {
        const r = b.resource || {}
        const name = String(r.uri || 'file').replace(/^file:\/\//, '')
        return { id: `res-${idx}`, kind: 'file', name }
      }
      if (b?.type === 'resource_link') {
        return { id: `link-${idx}`, kind: 'file', name: String(b.name || b.uri || 'file') }
      }
      return null
    })
    .filter(Boolean) as any[]
})

function isActivePart(part: any): boolean {
  const parts = props.message.parts
  return !!(props.running && props.isLast && parts.length > 0 && parts[parts.length - 1] === part)
}

// Consecutive tool calls are collapsed into a single ToolGroup so a turn with many
// tools doesn't flood the conversation with separate cards.
const segments = computed(() => {
  const out: { kind: 'part' | 'group'; key: string; part?: any; parts?: any[] }[] = []
  let group: any[] = []
  const flush = () => {
    if (group.length === 1) {
      const p = group[0]
      out.push({ kind: 'part', key: p.id || p.toolCallId || String(out.length), part: p })
    } else if (group.length > 1) {
      out.push({
        kind: 'group',
        key: 'group-' + (group[0].id || group[0].toolCallId || String(out.length)),
        parts: group,
      })
    }
    group = []
  }
  for (const part of props.message.parts || []) {
    if (part?.type === 'tool') {
      group.push(part)
    } else {
      flush()
      out.push({ kind: 'part', key: part?.id || String(out.length), part })
    }
  }
  flush()
  return out
})

function toggleThought(id: string) {
  openThoughts.value[id] = !openThoughts.value[id]
}

const normalize = computed(() => config.value?.normalizePersian ?? true)

const turnStats = computed(() => {
  if (isUser.value) return null
  const msg = props.message as any
  const usage = msg.turnUsage || null
  const total = usageTotal(usage)
  const duration = typeof msg.durationMs === 'number' ? formatDuration(msg.durationMs) : ''
  if (!duration && total <= 0) return null
  const breakdown = usage
    ? t('turnUsage', {
        input: formatTokens(Number(usage.inputTokens || 0)),
        output: formatTokens(Number(usage.outputTokens || 0)),
        cached: formatTokens(Number(usage.cachedReadTokens || 0)),
      })
    : ''
  const durationMs = typeof msg.durationMs === 'number' ? msg.durationMs : 0
  const rate = tokensPerSecond(total, durationMs)
  return {
    duration,
    tokens: total > 0 ? formatTokens(total) : '',
    rate: rate > 0 ? formatTokens(Math.round(rate)) : '',
    breakdown,
  }
})

const userDir = computed(() => textDir(props.message.text || ''))

function dirFor(text: string): 'rtl' | 'ltr' {
  return textDir(text)
}

function planEntryIcon(status: string) {
  switch (status) {
    case 'completed':
      return CircleCheck
    case 'in_progress':
      return LoaderCircle
    case 'cancelled':
    case 'failed':
      return CircleX
    default:
      return Clock
  }
}
</script>

<template>
  <!-- user message -->
  <div v-if="isUser" class="message-in mb-7 flex flex-col items-end gap-1.5">
    <div
      class="max-w-[88%] rounded-2xl rounded-ee-md border border-border bg-panel2 px-4 py-3 text-[0.93rem] leading-8 shadow-sm"
      :dir="userDir"
    >
      <div v-if="message.text" class="md">
        <p style="white-space: pre-wrap">{{ message.text }}</p>
      </div>
      <div v-if="attachments.length" class="mt-2 flex flex-wrap gap-2" :class="message.text ? '' : 'mt-0'">
        <template v-for="a in attachments" :key="a.id">
          <img
            v-if="a.kind === 'image'"
            :src="a.src"
            class="max-h-36 max-w-[220px] rounded-xl border border-border object-contain"
          />
          <span
            v-else
            class="inline-flex items-center gap-1.5 rounded-lg border border-border bg-panel px-2 py-1 text-[11px] text-muted"
            dir="ltr"
          >
            <FileText class="h-3.5 w-3.5" />
            <span class="max-w-[220px] truncate">{{ a.name }}</span>
          </span>
        </template>
      </div>
    </div>
    <div class="pe-1 text-[10.5px] text-muted">{{ formatTime(message.createdAt) }}</div>
  </div>

  <!-- assistant message -->
  <div v-else class="message-in mb-8">
    <div class="mb-2.5 flex items-center gap-2">
      <div
        class="flex h-7 w-7 items-center justify-center rounded-lg bg-panel2/70 ring-1 ring-border"
      >
        <img :src="logoUrl" alt="agy" class="h-5 w-5 object-contain" />
      </div>
      <span class="text-xs font-semibold">{{ t('assistant') }}</span>
      <span class="text-[10.5px] text-muted">{{ formatTime(message.createdAt) }}</span>
    </div>
    <div class="flex flex-col gap-3 ps-1">
      <template v-for="seg in segments" :key="seg.key">
        <!-- grouped tool calls -->
        <ToolGroup v-if="seg.kind === 'group'" class="part-in" :parts="seg.parts || []" />

        <!-- text -->
        <MarkdownView
          v-else-if="seg.part.type === 'text'"
          class="part-in"
          :source="seg.part.text || ''"
          :normalize="normalize"
          :streaming="isActivePart(seg.part)"
        />

        <!-- thought -->
        <div
          v-else-if="seg.part.type === 'thought'"
          class="part-in rounded-xl border border-border/70 bg-panel2/35"
        >
          <button
            type="button"
            class="flex w-full items-center gap-2 px-3 py-2 text-start text-[11.5px] text-muted transition-colors hover:text-text"
            @click="toggleThought(seg.part.id)"
          >
            <Brain class="h-3.5 w-3.5 shrink-0" />
            <span class="font-medium">{{ t('thinkingLabel') }}</span>
            <span v-if="isActivePart(seg.part)" class="dot-pulse inline-flex items-center">
              <span></span><span></span><span></span>
            </span>
            <span class="text-[10.5px] opacity-70">
              {{
                isActivePart(seg.part)
                  ? t('thinkingRunning')
                  : `${(seg.part.text || '').length}`
              }}
            </span>
            <ChevronDown
              class="ms-auto h-3.5 w-3.5 transition-transform"
              :class="openThoughts[seg.part.id] ? 'rotate-180' : ''"
            />
          </button>
          <div
            v-if="openThoughts[seg.part.id]"
            class="reveal border-t border-border/60 px-3 py-2.5 text-[12px] leading-7 text-muted whitespace-pre-wrap"
            :dir="dirFor(seg.part.text || '')"
          >{{ seg.part.text }}</div>
        </div>

        <!-- single tool -->
        <ToolCallCard v-else-if="seg.part.type === 'tool'" class="part-in" :part="seg.part" />

        <!-- plan -->
        <div
          v-else-if="seg.part.type === 'plan'"
          class="part-in rounded-xl border border-border bg-panel2/45 p-3"
        >
          <div class="mb-2 flex items-center gap-2 text-xs font-semibold">
            <ListTodo class="h-4 w-4 text-accent" />
            {{ t('planMode') }}
          </div>
          <div class="flex flex-col gap-1.5">
            <div
              v-for="(entry, i) in seg.part.entries || []"
              :key="i"
              class="flex items-start gap-2 text-xs leading-6"
            >
              <component
                :is="planEntryIcon(entry.status)"
                class="mt-1 h-3.5 w-3.5 shrink-0"
                :class="{
                  'text-success': entry.status === 'completed',
                  'text-accent spin': entry.status === 'in_progress',
                  'text-danger': entry.status === 'failed' || entry.status === 'cancelled',
                  'text-muted': entry.status !== 'completed' && entry.status !== 'in_progress' && entry.status !== 'failed' && entry.status !== 'cancelled',
                }"
              />
              <span class="text-text/90" :dir="dirFor(entry.content || '')">{{ entry.content }}</span>
            </div>
          </div>
        </div>

        <!-- error -->
        <div
          v-else-if="seg.part.type === 'error'"
          class="part-in flex items-start gap-2 rounded-xl border border-danger/30 bg-danger-soft px-3 py-2.5 text-xs leading-6 text-danger"
          :dir="dirFor(seg.part.message || '')"
        >
          <CircleAlert class="mt-0.5 h-4 w-4 shrink-0" />
          <span class="min-w-0 break-words">{{ seg.part.message }}</span>
        </div>
      </template>
    </div>
    <div
      v-if="turnStats"
      class="mt-3 flex flex-wrap items-center gap-3 ps-1 text-[10.5px] text-muted"
    >
      <span v-if="turnStats.duration" class="inline-flex items-center gap-1">
        <Clock class="h-3 w-3" />
        {{ turnStats.duration }}
      </span>
      <span
        v-if="turnStats.tokens"
        class="inline-flex items-center gap-1"
        :title="turnStats.breakdown"
      >
        <Cpu class="h-3 w-3" />
        {{ turnStats.tokens }} {{ t('tokens') }}
      </span>
      <span v-if="turnStats.rate" class="inline-flex items-center gap-1" :title="t('tokensPerSecondHint')">
        <Gauge class="h-3 w-3" />
        {{ t('tokensPerSecond', { rate: turnStats.rate }) }}
      </span>
    </div>
  </div>
</template>
