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
} from 'lucide-vue-next'
import type { Message } from '../lib/types'
import { formatTime, t } from '../lib/i18n'
import { config } from '../lib/store'
import { textDir } from '../lib/bidi'
import logoUrl from '../assets/antigravity-logo.svg'
import MarkdownView from './MarkdownView.vue'
import ToolCallCard from './ToolCallCard.vue'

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

function isLastPart(idx: number): boolean {
  return idx === props.message.parts.length - 1
}

function toggleThought(id: string) {
  openThoughts.value[id] = !openThoughts.value[id]
}

const normalize = computed(() => config.value?.normalizePersian ?? true)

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
  <div v-if="isUser" class="mb-7 flex flex-col items-end gap-1.5">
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
  <div v-else class="mb-8">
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
      <template v-for="(part, idx) in message.parts" :key="part.id || idx">
        <!-- text -->
        <MarkdownView
          v-if="part.type === 'text'"
          :source="part.text || ''"
          :normalize="normalize"
          :streaming="!!(running && isLast && isLastPart(idx))"
        />

        <!-- thought -->
        <div
          v-else-if="part.type === 'thought'"
          class="rounded-xl border border-border/70 bg-panel2/35"
        >
          <button
            type="button"
            class="flex w-full items-center gap-2 px-3 py-2 text-start text-[11.5px] text-muted transition-colors hover:text-text"
            @click="toggleThought(part.id)"
          >
            <Brain class="h-3.5 w-3.5 shrink-0" />
            <span class="font-medium">{{ t('thinkingLabel') }}</span>
            <span v-if="running && isLast && isLastPart(idx)" class="dot-pulse inline-flex items-center">
              <span></span><span></span><span></span>
            </span>
            <span class="text-[10.5px] opacity-70">
              {{
                running && isLast && isLastPart(idx)
                  ? t('thinkingRunning')
                  : `${(part.text || '').length}`
              }}
            </span>
            <ChevronDown
              class="ms-auto h-3.5 w-3.5 transition-transform"
              :class="openThoughts[part.id] ? 'rotate-180' : ''"
            />
          </button>
          <div
            v-if="openThoughts[part.id]"
            class="border-t border-border/60 px-3 py-2.5 text-[12px] leading-7 text-muted whitespace-pre-wrap"
            :dir="dirFor(part.text || '')"
          >{{ part.text }}</div>
        </div>

        <!-- tool -->
        <ToolCallCard v-else-if="part.type === 'tool'" :part="part" />

        <!-- plan -->
        <div
          v-else-if="part.type === 'plan'"
          class="rounded-xl border border-border bg-panel2/45 p-3"
        >
          <div class="mb-2 flex items-center gap-2 text-xs font-semibold">
            <ListTodo class="h-4 w-4 text-accent" />
            {{ t('planMode') }}
          </div>
          <div class="flex flex-col gap-1.5">
            <div
              v-for="(entry, i) in part.entries || []"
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
          v-else-if="part.type === 'error'"
          class="flex items-start gap-2 rounded-xl border border-danger/30 bg-danger-soft px-3 py-2.5 text-xs leading-6 text-danger"
          :dir="dirFor(part.message || '')"
        >
          <CircleAlert class="mt-0.5 h-4 w-4 shrink-0" />
          <span class="min-w-0 break-words">{{ part.message }}</span>
        </div>
      </template>
    </div>
  </div>
</template>
