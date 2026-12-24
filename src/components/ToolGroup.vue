<script setup lang="ts">
import { computed, ref } from 'vue'
import { ChevronDown, LoaderCircle, CircleCheck, CircleX, Clock, Wrench } from 'lucide-vue-next'
import { t } from '../lib/i18n'
import ToolCallCard from './ToolCallCard.vue'

const props = defineProps<{ parts: any[] }>()

// Collapsed by default; the user opens it when interested.
const expanded = ref(false)

const runningCount = computed(
  () => props.parts.filter((p) => p?.status === 'in_progress').length,
)
const completedCount = computed(
  () => props.parts.filter((p) => p?.status === 'completed').length,
)
const failedCount = computed(
  () =>
    props.parts.filter((p) => p?.status === 'failed' || p?.status === 'error').length,
)
const pendingCount = computed(
  () =>
    props.parts.filter(
      (p) =>
        p?.status !== 'in_progress' &&
        p?.status !== 'completed' &&
        p?.status !== 'failed' &&
        p?.status !== 'error',
    ).length,
)

const toolNames = computed(() => {
  const names: string[] = []
  for (const p of props.parts) {
    const n = String(p?.name || 'tool')
    if (!names.includes(n)) names.push(n)
  }
  return names.join(', ')
})
</script>

<template>
  <div class="relative overflow-hidden rounded-xl border border-border bg-panel2/45 transition-colors duration-200">
    <div v-if="runningCount > 0" class="tool-progress absolute inset-x-0 top-0 z-10 h-0.5"></div>
    <button
      type="button"
      class="flex w-full cursor-pointer items-center gap-2.5 px-3 py-2.5 text-start transition-colors hover:bg-panel2/70"
      :aria-expanded="expanded"
      @click="expanded = !expanded"
    >
      <span
        class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-border bg-panel text-muted"
      >
        <Wrench class="h-3.5 w-3.5" />
      </span>
      <span class="min-w-0 flex-1">
        <span class="flex flex-wrap items-center gap-1.5">
          <span class="text-xs font-semibold text-text">
            {{ t('toolGroupTitle', { count: parts.length }) }}
          </span>
          <span
            v-if="runningCount > 0"
            class="inline-flex items-center gap-1 rounded-md bg-accent-soft px-1.5 py-0.5 text-[10px] font-medium text-accent transition-colors duration-200"
          >
            <LoaderCircle class="spin h-2.5 w-2.5" />
            {{ t('toolGroupRunning', { count: runningCount }) }}
          </span>
          <span
            v-if="completedCount > 0"
            class="inline-flex items-center gap-1 rounded-md bg-success/10 px-1.5 py-0.5 text-[10px] font-medium text-success transition-colors duration-200"
          >
            <CircleCheck class="h-2.5 w-2.5" />
            {{ t('toolGroupCompleted', { count: completedCount }) }}
          </span>
          <span
            v-if="failedCount > 0"
            class="inline-flex items-center gap-1 rounded-md bg-danger-soft px-1.5 py-0.5 text-[10px] font-medium text-danger transition-colors duration-200"
          >
            <CircleX class="h-2.5 w-2.5" />
            {{ t('toolGroupFailed', { count: failedCount }) }}
          </span>
          <span
            v-if="pendingCount > 0"
            class="inline-flex items-center gap-1 rounded-md bg-panel3 px-1.5 py-0.5 text-[10px] font-medium text-muted"
          >
            <Clock class="h-2.5 w-2.5" />
            {{ t('toolGroupPending', { count: pendingCount }) }}
          </span>
        </span>
        <span class="mt-0.5 block truncate text-[11px] text-muted mono" dir="ltr">
          {{ toolNames }}
        </span>
      </span>
      <ChevronDown
        class="h-4 w-4 shrink-0 text-muted transition-transform"
        :class="expanded ? 'rotate-180' : ''"
      />
    </button>

    <div
      v-if="expanded"
      class="reveal flex flex-col gap-1.5 border-t border-border/70 bg-panel/30 p-2"
    >
      <ToolCallCard v-for="p in parts" :key="p.id || p.toolCallId" class="part-in" :part="p" embedded />
    </div>
  </div>
</template>
