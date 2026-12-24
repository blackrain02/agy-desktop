<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import {
  X,
  Users,
  RefreshCw,
  Plus,
  Check,
  Trash2,
  LogIn,
  LoaderCircle,
  CircleAlert,
  UserPlus,
} from 'lucide-vue-next'
import {
  accountsActionBusy,
  accountsData,
  accountsError,
  accountsLoading,
  accountsOpen,
  deleteSavedAccount,
  loadAccounts,
  refreshQuota,
  saveCurrentAccount,
  signInNewAccount,
  switchAccount,
} from '../lib/store'
import { t, lang } from '../lib/i18n'

const showSave = ref(false)
const saveName = ref('')

const accounts = computed<any[]>(() => accountsData.value?.accounts || [])
const available = computed(() => accountsData.value?.available !== false)

watch(accountsOpen, (open) => {
  if (!open) return
  showSave.value = false
  saveName.value = ''
  loadAccounts()
})

interface QuotaItem {
  label: string
  remaining: number
  resetAt: string | null
}

function quotaItems(acc: any): QuotaItem[] {
  const q = acc?.quota || {}
  const defs: [string, string][] = [
    ['gemini_5h', t('quotaGemini5h')],
    ['gemini_weekly', t('quotaGeminiWeekly')],
    ['claude_5h', t('quotaClaude5h')],
    ['claude_weekly', t('quotaClaudeWeekly')],
  ]
  const out: QuotaItem[] = []
  for (const [key, label] of defs) {
    const v = q[key]
    if (!Array.isArray(v)) continue
    const remaining = Number(v[0])
    if (Number.isNaN(remaining)) continue
    out.push({
      label,
      remaining: Math.max(0, Math.min(100, remaining)),
      resetAt: typeof v[1] === 'string' ? v[1] : null,
    })
  }
  return out
}

function barColor(remaining: number): string {
  if (remaining >= 50) return 'bg-success'
  if (remaining >= 20) return 'bg-warn'
  return 'bg-danger'
}

function resetLabel(iso: string | null): string {
  if (!iso) return ''
  const d = new Date(iso)
  if (isNaN(d.getTime())) return ''
  try {
    const formatted = new Intl.DateTimeFormat(lang.value === 'fa' ? 'fa-IR' : 'en-US', {
      month: 'short',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    }).format(d)
    return t('resetsAt', { time: formatted })
  } catch {
    return ''
  }
}

const cacheAge = computed(() => {
  const s = accountsData.value?.quotaAgeSeconds
  if (s == null) return ''
  if (s < 90) return t('minutesAgo', { n: 1 })
  if (s < 3600) return t('minutesAgo', { n: Math.round(s / 60) })
  if (s < 86400) return t('hoursAgo', { n: Math.round(s / 3600) })
  return t('daysAgo', { n: Math.round(s / 86400) })
})

function initialOf(acc: any): string {
  const s = String(acc?.name || acc?.email || '?')
  return s.trim().charAt(0).toUpperCase() || '?'
}

async function submitSave() {
  const ok = await saveCurrentAccount(saveName.value.trim() || undefined)
  if (ok) {
    showSave.value = false
    saveName.value = ''
  }
}
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="accountsOpen"
        class="fixed inset-0 z-[66] flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
        @mousedown.self="accountsOpen = false"
      >
        <div
          class="flex max-h-[88vh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-border bg-panel shadow-[var(--shadow)]"
        >
          <!-- header -->
          <div class="flex items-center justify-between gap-3 border-b border-border/70 px-5 py-4">
            <div class="flex items-center gap-2.5">
              <div class="flex h-8 w-8 items-center justify-center rounded-xl bg-accent-soft text-accent">
                <Users class="h-4 w-4" />
              </div>
              <div>
                <div class="text-sm font-bold">{{ t('accountsTitle') }}</div>
                <div class="mt-0.5 text-[11px] text-muted">{{ t('accountsSubtitle') }}</div>
              </div>
            </div>
            <button
              type="button"
              class="rounded-lg p-1.5 text-muted hover:bg-panel2 hover:text-text"
              @click="accountsOpen = false"
            >
              <X class="h-4 w-4" />
            </button>
          </div>

          <!-- body -->
          <div class="min-h-0 flex-1 overflow-y-auto px-5 py-4">
            <!-- toolbar -->
            <div class="mb-3 flex flex-wrap items-center gap-2">
              <button
                type="button"
                class="inline-flex items-center gap-1.5 rounded-lg border border-border bg-panel2 px-2.5 py-1.5 text-[11px] text-muted transition-colors hover:text-text disabled:opacity-50"
                :disabled="!!accountsActionBusy"
                @click="refreshQuota()"
              >
                <RefreshCw
                  class="h-3.5 w-3.5"
                  :class="accountsActionBusy === 'refresh' || accountsLoading ? 'spin' : ''"
                />
                {{
                  accountsActionBusy === 'refresh' ? t('refreshingQuota') : t('refreshQuota')
                }}
              </button>
              <button
                type="button"
                class="inline-flex items-center gap-1.5 rounded-lg border border-accent/35 bg-accent-soft px-2.5 py-1.5 text-[11px] font-medium text-accent transition-colors hover:bg-accent/20 disabled:opacity-50"
                :disabled="!!accountsActionBusy"
                @click="showSave = !showSave"
              >
                <Plus class="h-3.5 w-3.5" />
                {{ t('saveCurrentAccount') }}
              </button>
              <span v-if="cacheAge" class="ms-auto text-[10.5px] text-muted">
                {{ t('quotaCachedAgo', { age: cacheAge }) }}
              </span>
            </div>

            <!-- save panel -->
            <div
              v-if="showSave"
              class="mb-3 flex flex-wrap items-center gap-2 rounded-xl border border-border bg-panel2/40 p-3"
            >
              <input
                v-model="saveName"
                type="text"
                :placeholder="t('accountNamePlaceholder')"
                class="min-w-[180px] flex-1 rounded-lg border border-border bg-panel2 px-3 py-2 text-xs outline-none focus:border-accent/50"
                @keydown.enter.prevent="submitSave()"
              />
              <button
                type="button"
                class="rounded-lg bg-accent px-3 py-2 text-xs font-semibold text-[#0b1020] hover:bg-accent-strong disabled:opacity-50"
                :disabled="accountsActionBusy === 'save'"
                @click="submitSave()"
              >
                <LoaderCircle v-if="accountsActionBusy === 'save'" class="spin h-3.5 w-3.5" />
                <span v-else>{{ t('saveAccount') }}</span>
              </button>
              <button
                type="button"
                class="rounded-lg px-2.5 py-2 text-xs text-muted hover:bg-panel2 hover:text-text"
                @click="showSave = false"
              >
                {{ t('cancel') }}
              </button>
            </div>

            <!-- warning -->
            <div
              v-if="!available && (accountsError || accountsData?.error)"
              class="mb-3 flex items-start gap-2 rounded-xl border border-danger/30 bg-danger-soft px-3 py-2.5 text-[11px] leading-6 text-danger"
            >
              <CircleAlert class="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <div class="min-w-0 break-words">
                <div class="font-semibold">{{ t('agySwitchMissing') }}</div>
                <div class="opacity-90">{{ accountsError || accountsData?.error }}</div>
              </div>
            </div>

            <!-- loading -->
            <div v-if="accountsLoading && accounts.length === 0" class="flex flex-col gap-3">
              <div
                v-for="i in 2"
                :key="i"
                class="rounded-2xl border border-border bg-panel2/40 p-4"
              >
                <div class="flex items-start gap-3">
                  <div class="skeleton h-9 w-9 shrink-0 rounded-xl"></div>
                  <div class="min-w-0 flex-1">
                    <div class="skeleton h-3.5 w-32 max-w-full"></div>
                    <div class="skeleton mt-2 h-2.5 w-40 max-w-full"></div>
                  </div>
                  <div class="skeleton h-7 w-16 shrink-0 rounded-lg"></div>
                </div>
                <div class="mt-3 grid grid-cols-2 gap-x-4 gap-y-2.5">
                  <div v-for="j in 4" :key="j">
                    <div class="mb-1 flex items-center justify-between gap-2">
                      <div class="skeleton h-2.5 w-20"></div>
                      <div class="skeleton h-2.5 w-8"></div>
                    </div>
                    <div class="skeleton h-1.5 w-full rounded-full"></div>
                    <div class="skeleton mt-1.5 h-2 w-16"></div>
                  </div>
                </div>
              </div>
            </div>

            <!-- empty -->
            <div
              v-else-if="accounts.length === 0"
              class="flex flex-col items-center gap-1 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-xs text-muted"
            >
              <Users class="mb-1 h-6 w-6 opacity-50" />
              <div class="font-medium">{{ t('noSavedAccounts') }}</div>
              <div class="text-[11px] opacity-80">{{ t('noSavedAccountsHint') }}</div>
            </div>

            <!-- account cards -->
            <div v-else class="flex flex-col gap-3">
              <div
                v-for="acc in accounts"
                :key="acc.name"
                class="rounded-2xl border p-4 transition-colors"
                :class="
                  acc.active
                    ? 'border-accent/40 bg-accent-soft/50'
                    : 'border-border bg-panel2/40'
                "
              >
                <div class="flex items-start gap-3">
                  <div
                    class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-border bg-panel text-sm font-bold text-accent"
                  >
                    {{ initialOf(acc) }}
                  </div>
                  <div class="min-w-0 flex-1">
                    <div class="flex flex-wrap items-center gap-2">
                      <span class="truncate text-xs font-semibold" dir="ltr">{{ acc.name }}</span>
                      <span
                        v-if="acc.active"
                        class="inline-flex items-center gap-1 rounded-md bg-accent-soft px-1.5 py-0.5 text-[10px] font-medium text-accent"
                      >
                        <Check class="h-2.5 w-2.5" />
                        {{ t('active') }}
                      </span>
                    </div>
                    <div
                      v-if="acc.email && acc.email !== acc.name"
                      class="mt-0.5 truncate text-[11px] text-muted"
                      dir="ltr"
                    >
                      {{ acc.email }}
                    </div>
                  </div>
                  <div class="flex shrink-0 items-center gap-1.5">
                    <button
                      v-if="!acc.active"
                      type="button"
                      class="inline-flex items-center gap-1.5 rounded-lg bg-accent px-2.5 py-1.5 text-[11px] font-semibold text-[#0b1020] transition-colors hover:bg-accent-strong disabled:opacity-50"
                      :disabled="!!accountsActionBusy"
                      @click="switchAccount(acc.name)"
                    >
                      <LoaderCircle
                        v-if="accountsActionBusy === 'switch:' + acc.name"
                        class="spin h-3 w-3"
                      />
                      <span v-else>{{ t('switchAccount') }}</span>
                    </button>
                    <button
                      type="button"
                      class="rounded-lg p-1.5 text-muted transition-colors hover:bg-danger-soft hover:text-danger disabled:opacity-50"
                      :disabled="!!accountsActionBusy"
                      :title="t('deleteAccountConfirm', { name: acc.name })"
                      @click="deleteSavedAccount(acc.name)"
                    >
                      <LoaderCircle
                        v-if="accountsActionBusy === 'delete:' + acc.name"
                        class="spin h-3.5 w-3.5"
                      />
                      <Trash2 v-else class="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>

                <!-- quota -->
                <div v-if="quotaItems(acc).length" class="mt-3 grid grid-cols-2 gap-x-4 gap-y-2.5">
                  <div v-for="item in quotaItems(acc)" :key="item.label">
                    <div class="mb-1 flex items-center justify-between gap-2 text-[10.5px]">
                      <span class="text-muted">{{ item.label }}</span>
                      <span class="mono font-semibold" dir="ltr">{{ item.remaining }}%</span>
                    </div>
                    <div class="h-1.5 overflow-hidden rounded-full bg-panel3" dir="ltr">
                      <div
                        class="h-full rounded-full transition-all"
                        :class="barColor(item.remaining)"
                        :style="{ width: item.remaining + '%' }"
                      ></div>
                    </div>
                    <div v-if="item.resetAt" class="mt-1 text-[10px] text-muted">
                      {{ resetLabel(item.resetAt) }}
                    </div>
                  </div>
                </div>
                <div v-else class="mt-3 text-[10.5px] text-muted">{{ t('noQuotaData') }}</div>
              </div>
            </div>

            <!-- sign in new account -->
            <div class="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border bg-panel2/30 p-3.5">
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5 text-xs font-medium">
                  <UserPlus class="h-3.5 w-3.5 text-accent" />
                  {{ t('signInNewAccount') }}
                </div>
                <p class="mt-1 text-[11px] leading-5 text-muted">{{ t('signInNewAccountHint') }}</p>
              </div>
              <button
                type="button"
                class="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-border bg-panel2 px-3 py-2 text-[11px] font-medium text-text transition-colors hover:border-accent/40 hover:text-accent disabled:opacity-50"
                :disabled="!!accountsActionBusy"
                @click="signInNewAccount()"
              >
                <LoaderCircle v-if="accountsActionBusy === 'login'" class="spin h-3.5 w-3.5" />
                <LogIn v-else class="h-3.5 w-3.5" />
                {{ t('signInNewAccount') }}
              </button>
            </div>
          </div>

          <!-- footer -->
          <div class="flex items-center justify-end border-t border-border/70 px-5 py-3">
            <button
              type="button"
              class="rounded-xl px-3.5 py-2 text-xs text-muted hover:bg-panel2 hover:text-text"
              @click="accountsOpen = false"
            >
              {{ t('close') }}
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
