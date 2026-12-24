<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from 'vue'
import { CircleAlert, ShieldAlert, Wrench } from 'lucide-vue-next'
import { permissions, respondPermission } from '../lib/store'
import { t } from '../lib/i18n'

const current = computed(() => permissions.value[0] || null)
const rest = computed(() => Math.max(0, permissions.value.length - 1))

const tool = computed<any>(() => current.value?.toolCall || {})
const toolTitle = computed<string>(() => {
  const tc = tool.value
  if (tc.title) return tc.title
  if (tc.rawInput?.CommandLine) return String(tc.rawInput.CommandLine)
  if (tc.rawInput?.Path) return String(tc.rawInput.Path)
  return tc.name || 'tool'
})
const argsText = computed(() => {
  const raw = tool.value?.rawInput
  if (!raw) return ''
  try {
    return JSON.stringify(raw, null, 2)
  } catch {
    return String(raw)
  }
})

function labelFor(opt: any): string {
  const kind = (opt.kind || '').toLowerCase()
  if (kind === 'allow_once') return t('permAllowOnce')
  if (kind === 'allow_always') return t('permAllowAlways')
  if (kind === 'reject_once') return t('permRejectOnce')
  if (kind === 'reject_always') return t('permRejectAlways')
  return opt.name || opt.optionId
}

function styleFor(opt: any): string {
  const kind = (opt.kind || '').toLowerCase()
  if (kind === 'allow_once') return 'bg-accent text-[#0b1020] hover:bg-accent-strong font-semibold'
  if (kind === 'allow_always') return 'border border-accent/35 bg-accent-soft text-accent hover:bg-accent/20'
  if (kind === 'reject_always') return 'border border-danger/30 bg-danger-soft text-danger hover:bg-danger/20'
  return 'border border-border bg-panel2 text-text hover:bg-panel3'
}

function choose(optionId: string) {
  if (!current.value) return
  respondPermission(current.value.id, optionId)
}
function cancel() {
  if (!current.value) return
  respondPermission(current.value.id, null)
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && current.value) cancel()
}
onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="current"
        class="fixed inset-0 z-[70] flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
      >
        <div
          class="w-full max-w-lg overflow-hidden rounded-2xl border border-border bg-panel shadow-[var(--shadow)]"
        >
          <div class="flex items-start gap-3 border-b border-border/70 px-5 py-4">
            <div
              class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-warn/15 text-warn"
            >
              <ShieldAlert class="h-4.5 w-4.5" />
            </div>
            <div class="min-w-0 flex-1">
              <div class="text-sm font-bold">{{ t('permTitle') }}</div>
              <div class="mt-0.5 text-[11.5px] text-muted">{{ t('permSubtitle') }}</div>
            </div>
          </div>

          <div class="px-5 py-4">
            <div class="mb-3 flex items-center gap-2.5 rounded-xl border border-border bg-panel2/50 px-3 py-2.5">
              <span class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-panel text-muted">
                <Wrench class="h-3.5 w-3.5" />
              </span>
              <div class="min-w-0">
                <div class="truncate text-xs font-semibold" dir="auto">{{ toolTitle }}</div>
                <div class="truncate text-[11px] text-muted mono" dir="ltr">{{ tool.name || '' }}</div>
              </div>
            </div>
            <pre
              v-if="argsText"
              class="mono max-h-48 overflow-auto whitespace-pre-wrap break-words rounded-xl border border-border bg-code-bg p-3 text-[11px] leading-6 text-text/85"
              dir="ltr"
            >{{ argsText }}</pre>

            <div class="mt-4 flex flex-col gap-2">
              <button
                v-for="opt in current.options || []"
                :key="opt.optionId"
                type="button"
                class="w-full rounded-xl px-4 py-2.5 text-xs transition-colors"
                :class="styleFor(opt)"
                @click="choose(opt.optionId)"
              >
                {{ labelFor(opt) }}
              </button>
              <button
                type="button"
                class="w-full rounded-xl px-4 py-2 text-xs text-muted transition-colors hover:bg-panel2 hover:text-text"
                @click="cancel()"
              >
                {{ t('permCancel') }}
              </button>
            </div>
          </div>

          <div
            v-if="rest > 0"
            class="flex items-center gap-1.5 border-t border-border/70 px-5 py-2.5 text-[11px] text-muted"
          >
            <CircleAlert class="h-3.5 w-3.5" />
            {{ t('permQueue', { count: rest }) }}
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
