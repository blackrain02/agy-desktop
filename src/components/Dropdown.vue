<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { ChevronDown, Check } from 'lucide-vue-next'

export interface DropdownOption {
  value: string
  label: string
  description?: string
}

const props = withDefaults(
  defineProps<{
    modelValue: string | null
    options: DropdownOption[]
    label?: string
    icon?: any
    disabled?: boolean
    align?: 'start' | 'end'
    placeholder?: string
  }>(),
  { align: 'end', disabled: false },
)

const emit = defineEmits<{ (e: 'update:modelValue', v: string): void }>()

const open = ref(false)
const root = ref<HTMLElement | null>(null)
const selected = computed(() => props.options.find((o) => o.value === props.modelValue) || null)

function toggle() {
  if (props.disabled) return
  open.value = !open.value
}
function choose(v: string) {
  emit('update:modelValue', v)
  open.value = false
}
function onDocClick(e: MouseEvent) {
  if (root.value && !root.value.contains(e.target as Node)) open.value = false
}
onMounted(() => document.addEventListener('mousedown', onDocClick))
onBeforeUnmount(() => document.removeEventListener('mousedown', onDocClick))
</script>

<template>
  <div ref="root" class="relative">
    <button
      type="button"
      @click="toggle"
      :disabled="disabled"
      class="inline-flex max-w-[220px] items-center gap-1.5 rounded-lg border border-border bg-panel2/60 px-2.5 py-1.5 text-xs text-text transition-colors hover:bg-panel3 disabled:opacity-50"
    >
      <component v-if="icon" :is="icon" class="h-3.5 w-3.5 shrink-0 text-muted" />
      <span v-if="label" class="shrink-0 text-muted">{{ label }}</span>
      <span class="truncate font-medium">{{
        selected ? selected.label : modelValue || placeholder || '—'
      }}</span>
      <ChevronDown class="h-3.5 w-3.5 shrink-0 text-muted" />
    </button>
    <Transition name="fade">
      <div
        v-if="open"
        class="absolute z-50 mt-1.5 max-h-80 min-w-[240px] max-w-[330px] overflow-y-auto rounded-xl border border-border bg-panel p-1.5 shadow-[var(--shadow)]"
        :class="align === 'start' ? 'start-0' : 'end-0'"
      >
        <div v-if="options.length === 0" class="px-3 py-2 text-xs text-muted">
          {{ placeholder || '—' }}
        </div>
        <button
          v-for="opt in options"
          :key="opt.value"
          type="button"
          @click="choose(opt.value)"
          class="flex w-full items-start gap-2 rounded-lg px-2.5 py-2 text-start text-xs transition-colors hover:bg-panel2"
          :class="opt.value === modelValue ? 'bg-accent-soft text-text' : 'text-text/90'"
        >
          <Check
            class="mt-0.5 h-3.5 w-3.5 shrink-0"
            :class="opt.value === modelValue ? 'text-accent' : 'opacity-0'"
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
    </Transition>
  </div>
</template>
