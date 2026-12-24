<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Sparkles, Brain, SlidersHorizontal, Check, ChevronDown } from 'lucide-vue-next'
import {
  availableModels,
  draftMode,
  draftModel,
  draftThought,
  modelsLoading,
  setMode,
  setModel,
  setThought,
  snapshot,
} from '../lib/store'
import { modeDescription, modeLabel, t, thoughtLabel } from '../lib/i18n'

const openPanel = ref<'model' | 'mode' | null>(null)
const modelRoot = ref<HTMLElement | null>(null)
const modeRoot = ref<HTMLElement | null>(null)
const modelBtn = ref<HTMLElement | null>(null)
const modeBtn = ref<HTMLElement | null>(null)
const modelPanel = ref<HTMLElement | null>(null)
const modePanel = ref<HTMLElement | null>(null)
const panelStyle = ref<Record<string, string>>({})

function updatePanelPosition() {
  const btn = openPanel.value === 'model' ? modelBtn.value : modeBtn.value
  const card = btn?.closest('[data-composer-card]') as HTMLElement | null
  if (!btn || !card) return
  const cr = card.getBoundingClientRect()
  const isRtl = getComputedStyle(document.documentElement).direction === 'rtl'
  const style: Record<string, string> = {
    bottom: `${window.innerHeight - cr.top + 8}px`,
    maxWidth: 'calc(100vw - 16px)',
  }
  if (isRtl) {
    style.right = `${Math.max(8, window.innerWidth - cr.right)}px`
  } else {
    style.left = `${Math.max(8, cr.left)}px`
  }
  panelStyle.value = style
}

watch(openPanel, (val) => {
  if (val) nextTick(updatePanelPosition)
})

const currentModel = computed(() => snapshot.value?.model || draftModel.value || '')

const thoughtOptions = computed(() => {
  const opt = snapshot.value?.configOptions?.find(
    (o) => o.id === 'thought_level' || o.category === 'thought_level',
  )
  const choices = opt?.options?.map((o) => ({ value: o.value, label: thoughtLabel(o.value) }))
  if (choices && choices.length) return choices
  return ['low', 'medium', 'high', 'xhigh'].map((v) => ({ value: v, label: thoughtLabel(v) }))
})

const currentThought = computed(() => snapshot.value?.thoughtLevel || draftThought.value)

const LEVELS = ['low', 'medium', 'high', 'xhigh']

// Base model list (thinking level is a separate selector, so don't repeat every model per level).
const modelOptions = computed(() => {
  const cfgOpt = snapshot.value?.configOptions?.find(
    (o) => o.id === 'model' || o.category === 'model',
  )
  if (cfgOpt?.options?.length) {
    return cfgOpt.options.map((o) => ({ value: o.value, label: o.name }))
  }
  const full = snapshot.value?.models?.length ? snapshot.value.models : availableModels.value
  const seen = new Map<string, string>()
  for (const m of full) {
    let base = m.modelId
    for (const lvl of LEVELS) {
      if (base.endsWith(`-${lvl}`)) {
        base = base.slice(0, -(lvl.length + 1))
        break
      }
    }
    const label = m.name.replace(/\s*\([^)]*\)\s*$/, '').trim() || base
    if (!seen.has(base)) seen.set(base, label)
  }
  const list = Array.from(seen, ([value, label]) => ({ value, label }))
  const curBase = currentBaseModel.value
  if (curBase && !list.some((m) => m.value === curBase)) {
    list.unshift({ value: curBase, label: curBase })
  }
  return list
})

const currentBaseModel = computed(() => {
  const cfgOpt = snapshot.value?.configOptions?.find(
    (o) => o.id === 'model' || o.category === 'model',
  )
  if (cfgOpt?.currentValue) return cfgOpt.currentValue
  const full = currentModel.value
  const lvl = currentThought.value
  if (full && lvl && full.endsWith(`-${lvl}`)) return full.slice(0, -(lvl.length + 1))
  return full
})

const currentModelLabel = computed(() => {
  const found = modelOptions.value.find((m) => m.value === currentBaseModel.value)
  if (found) return found.label
  const full = currentModel.value
  const stripped = full.replace(/\s*\([^)]*\)\s*$/, '')
  return stripped || t('model')
})

const modeOptions = computed(() => {
  const modes = snapshot.value?.modes
  if (modes && modes.length) {
    return modes.map((m) => ({
      value: m.id,
      label: modeLabel(m.id) || m.name,
      description: modeDescription(m.id) || m.description || '',
    }))
  }
  const opt = snapshot.value?.configOptions?.find((o) => o.id === 'mode' || o.category === 'mode')
  if (opt?.options?.length) {
    return opt.options.map((o) => ({
      value: o.value,
      label: modeLabel(o.value) || o.name,
      description: modeDescription(o.value) || o.description || '',
    }))
  }
  return ['default', 'accept-edits', 'auto', 'plan'].map((v) => ({
    value: v,
    label: modeLabel(v),
    description: modeDescription(v),
  }))
})

const currentMode = computed(() => snapshot.value?.mode || draftMode.value)
const currentModeLabel = computed(() => {
  const found = modeOptions.value.find((m) => m.value === currentMode.value)
  return found ? found.label : currentMode.value || t('mode')
})

function toggle(panel: 'model' | 'mode') {
  openPanel.value = openPanel.value === panel ? null : panel
}

function chooseModel(base: string) {
  const fullModels = snapshot.value?.models?.length ? snapshot.value.models : availableModels.value
  const level = currentThought.value
  const candidate = `${base}-${level}`
  const hasCandidate = fullModels.some((m) => m.modelId === candidate)
  const hasBase = fullModels.some((m) => m.modelId === base)
  const target = hasCandidate ? candidate : hasBase ? base : candidate
  void setModel(target)
}

function chooseThought(value: string) {
  void setThought(value)
}

function chooseMode(value: string) {
  void setMode(value)
  openPanel.value = null
}

function onDocClick(e: MouseEvent) {
  if (!openPanel.value) return
  const target = e.target as Node
  if (
    modelRoot.value?.contains(target) ||
    modeRoot.value?.contains(target) ||
    modelPanel.value?.contains(target) ||
    modePanel.value?.contains(target)
  ) {
    return
  }
  openPanel.value = null
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') openPanel.value = null
}

function onResize() {
  if (openPanel.value) updatePanelPosition()
}

onMounted(() => {
  document.addEventListener('mousedown', onDocClick)
  window.addEventListener('keydown', onKey)
  window.addEventListener('resize', onResize)
})
onBeforeUnmount(() => {
  document.removeEventListener('mousedown', onDocClick)
  window.removeEventListener('keydown', onKey)
  window.removeEventListener('resize', onResize)
})
</script>

<template>
  <div class="flex min-w-0 items-center gap-1.5">
    <!-- model + thinking level -->
    <div ref="modelRoot" class="relative min-w-0">
      <button
        ref="modelBtn"
        type="button"
        class="inline-flex h-8 max-w-[220px] items-center gap-1.5 rounded-lg border border-border bg-panel2/60 px-2.5 text-[11px] text-text transition-colors hover:bg-panel3"
        :class="openPanel === 'model' ? 'border-accent/45 bg-panel3' : ''"
        @click="toggle('model')"
      >
        <Sparkles class="h-3.5 w-3.5 shrink-0 text-accent" />
        <span class="truncate font-medium">{{ currentModelLabel }}</span>
        <ChevronDown
          class="h-3 w-3 shrink-0 text-muted transition-transform"
          :class="openPanel === 'model' ? 'rotate-180' : ''"
        />
      </button>

      <Teleport to="body">
        <Transition name="fade">
          <div
            v-if="openPanel === 'model'"
            ref="modelPanel"
            class="fixed z-[55] w-[330px] overflow-hidden rounded-xl border border-border bg-panel shadow-[var(--shadow)]"
            :style="panelStyle"
          >
          <div class="max-h-[42vh] overflow-y-auto p-2">
            <div class="px-1 pb-1 text-[10px] font-semibold uppercase tracking-wider text-muted">
              {{ t('model') }}
            </div>
            <div v-if="modelsLoading && modelOptions.length === 0" class="flex flex-col gap-2 p-1.5">
              <div v-for="i in 4" :key="i" class="skeleton h-8 w-full"></div>
            </div>
            <button
              v-for="opt in modelOptions"
              :key="opt.value"
              type="button"
              class="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-start text-xs transition-colors hover:bg-panel2"
              :class="opt.value === currentBaseModel ? 'bg-accent-soft text-text' : 'text-text/90'"
              @click="chooseModel(opt.value)"
            >
              <Check
                class="h-3.5 w-3.5 shrink-0"
                :class="opt.value === currentBaseModel ? 'text-accent' : 'opacity-0'"
              />
              <span class="truncate font-medium">{{ opt.label }}</span>
            </button>
          </div>
          <div class="border-t border-border/70 p-2">
            <div class="flex items-center gap-1.5 px-1 pb-1.5 text-[10px] font-semibold uppercase tracking-wider text-muted">
              <Brain class="h-3 w-3" />
              {{ t('thought') }}
            </div>
            <div class="flex flex-wrap gap-1.5">
              <button
                v-for="opt in thoughtOptions"
                :key="opt.value"
                type="button"
                class="rounded-lg border px-2.5 py-1.5 text-[11px] transition-colors"
                :class="
                  opt.value === currentThought
                    ? 'border-accent/50 bg-accent-soft font-semibold text-accent'
                    : 'border-border bg-panel2/50 text-text/85 hover:bg-panel2'
                "
                @click="chooseThought(opt.value)"
              >
                {{ opt.label }}
              </button>
            </div>
          </div>
          </div>
        </Transition>
      </Teleport>
    </div>

    <!-- mode -->
    <div ref="modeRoot" class="relative min-w-0">
      <button
        ref="modeBtn"
        type="button"
        class="inline-flex h-8 max-w-[160px] items-center gap-1.5 rounded-lg border border-border bg-panel2/60 px-2.5 text-[11px] text-text transition-colors hover:bg-panel3"
        :class="openPanel === 'mode' ? 'border-accent/45 bg-panel3' : ''"
        @click="toggle('mode')"
      >
        <SlidersHorizontal class="h-3.5 w-3.5 shrink-0 text-muted" />
        <span class="truncate font-medium">{{ currentModeLabel }}</span>
        <ChevronDown
          class="h-3 w-3 shrink-0 text-muted transition-transform"
          :class="openPanel === 'mode' ? 'rotate-180' : ''"
        />
      </button>

      <Teleport to="body">
        <Transition name="fade">
          <div
            v-if="openPanel === 'mode'"
            ref="modePanel"
            class="fixed z-[55] w-[290px] overflow-hidden rounded-xl border border-border bg-panel shadow-[var(--shadow)]"
            :style="panelStyle"
          >
            <div class="p-2">
            <div class="px-1 pb-1 text-[10px] font-semibold uppercase tracking-wider text-muted">
              {{ t('mode') }}
            </div>
            <button
              v-for="opt in modeOptions"
              :key="opt.value"
              type="button"
              class="flex w-full items-start gap-2 rounded-lg px-2.5 py-2 text-start text-xs transition-colors hover:bg-panel2"
              :class="opt.value === currentMode ? 'bg-accent-soft text-text' : 'text-text/90'"
              @click="chooseMode(opt.value)"
            >
              <Check
                class="mt-0.5 h-3.5 w-3.5 shrink-0"
                :class="opt.value === currentMode ? 'text-accent' : 'opacity-0'"
              />
              <span class="min-w-0">
                <span class="block font-medium">{{ opt.label }}</span>
                <span
                  v-if="opt.description"
                  class="mt-0.5 block whitespace-normal text-[11px] leading-5 text-muted"
                  >{{ opt.description }}</span
                >
              </span>
            </button>
            </div>
          </div>
        </Transition>
      </Teleport>
    </div>
  </div>
</template>
