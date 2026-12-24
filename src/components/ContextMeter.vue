<script setup lang="ts">
import { computed } from 'vue'
import { contextLoading, loadingSession, snapshot } from '../lib/store'
import { contextUsage, formatTokens } from '../lib/context'
import { t } from '../lib/i18n'

const props = withDefaults(defineProps<{ compact?: boolean }>(), { compact: false })

const info = computed(() => contextUsage(snapshot.value?.usage))
const pending = computed(() => !info.value && (contextLoading.value || loadingSession.value))
const clampedPercent = computed(() => Math.max(0, Math.min(100, info.value?.percent ?? 0)))
const CIRCUMFERENCE = 2 * Math.PI * 6
const dashOffset = computed(() => CIRCUMFERENCE * (1 - clampedPercent.value / 100))
const tone = computed(() => {
  const p = info.value?.percent ?? 0
  if (p >= 90) return 'border-danger/35 bg-danger-soft text-danger'
  if (p >= 70) return 'border-amber-400/35 bg-amber-400/10 text-amber-400'
  return 'border-border/70 bg-panel2/40 text-muted'
})
const tooltip = computed(() => {
  const v = info.value
  if (!v) return ''
  return t('contextUsageTooltip', {
    used: formatTokens(v.used),
    size: formatTokens(v.size),
    percent: v.percent,
  })
})
</script>

<template>
  <div
    v-if="pending"
    class="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-border/70 bg-panel2/40 px-2 py-1.5"
    :class="compact ? 'px-1.5' : 'px-2.5'"
    data-context-meter-skeleton
  >
    <svg width="14" height="14" viewBox="0 0 16 16" class="shrink-0 -rotate-90" aria-hidden="true">
      <circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="2" class="text-border opacity-40" />
    </svg>
    <span class="skeleton h-2.5 w-16 rounded-full"></span>
  </div>
  <div
    v-else-if="info"
    class="inline-flex shrink-0 items-center gap-1.5 rounded-lg border px-2 py-1.5 text-[10.5px]"
    :class="[tone, compact ? 'px-1.5' : 'px-2.5']"
    :title="tooltip"
    data-context-meter
    dir="ltr"
  >
    <svg width="14" height="14" viewBox="0 0 16 16" class="shrink-0 -rotate-90" aria-hidden="true">
      <circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="2" class="opacity-20" />
      <circle
        class="context-ring"
        cx="8"
        cy="8"
        r="6"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        :stroke-dasharray="CIRCUMFERENCE"
        :stroke-dashoffset="dashOffset"
      />
    </svg>
    <span class="mono font-medium">{{ t('contextUsage', { percent: info.percent }) }}</span>
    <span v-if="!compact" class="mono text-[9.5px] opacity-70">
      {{ formatTokens(info.used) }}/{{ formatTokens(info.size) }}
    </span>
  </div>
</template>
