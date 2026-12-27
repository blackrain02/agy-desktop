<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  Paperclip,
  Send,
  Square,
  FileText,
  X,
  AtSign,
  CornerDownLeft,
  LoaderCircle,
  Sparkles,
  Mic,
} from 'lucide-vue-next'
import type { Attachment } from '../lib/types'
import { api } from '../lib/api'
import { uid } from '../lib/reducer'
import {
  activeProject,
  cachedCommands,
  composerInsert,
  config,
  creating,
  focusTick,
  loadingSession,
  queuedCounts,
  running,
  sendPrompt,
  snapshot,
  stopPrompt,
  toast,
  voiceLive,
} from '../lib/store'
import { lang, t } from '../lib/i18n'
import { inputDirection } from '../lib/bidi'
import ModelPicker from './ModelPicker.vue'

const text = ref('')
const textarea = ref<HTMLTextAreaElement | null>(null)
const promptHistory = ref<string[]>([])
const historyIdx = ref(-1)
const historyDraft = ref('')
const fileInput = ref<HTMLInputElement | null>(null)
const attachments = ref<Attachment[]>([])
const dragging = ref(false)
const composing = ref(false)
const sending = ref(false)

const slashOpen = ref(false)
const slashQuery = ref('')
const slashIndex = ref(0)
const slashSkills = ref<{ name: string; description?: string; source?: string; path?: string }[]>([])
let slashSkillsSeq = 0
const composerDir = computed(() => inputDirection(text.value, lang.value === 'fa' ? 'rtl' : 'ltr'))

function historyStorageKey() {
  return `agy-prompt-history:${activeProject.value || ''}`
}

function loadPromptHistory() {
  try {
    const raw = localStorage.getItem(historyStorageKey())
    const arr = raw ? JSON.parse(raw) : []
    promptHistory.value = Array.isArray(arr) ? arr.filter((x) => typeof x === 'string').slice(-80) : []
  } catch {
    promptHistory.value = []
  }
  historyIdx.value = -1
  historyDraft.value = ''
}

function pushPromptHistory(value: string) {
  const clean = value.trim()
  if (!clean) return
  if (promptHistory.value[promptHistory.value.length - 1] !== clean) {
    promptHistory.value = [...promptHistory.value, clean].slice(-80)
  }
  try {
    localStorage.setItem(historyStorageKey(), JSON.stringify(promptHistory.value))
  } catch {
    /* ignore */
  }
  historyIdx.value = -1
  historyDraft.value = ''
}

function recallHistory(dir: -1 | 1) {
  const len = promptHistory.value.length
  if (!len) return false
  if (dir === -1) {
    if (historyIdx.value === -1) {
      historyDraft.value = text.value
      historyIdx.value = len - 1
    } else if (historyIdx.value > 0) {
      historyIdx.value--
    } else {
      return true
    }
  } else {
    if (historyIdx.value === -1) return false
    if (historyIdx.value < len - 1) {
      historyIdx.value++
    } else {
      historyIdx.value = -1
      text.value = historyDraft.value
      nextTick(() => {
        adjustHeight()
        const el = textarea.value
        if (el) {
          el.focus()
          el.setSelectionRange(text.value.length, text.value.length)
        }
      })
      return true
    }
  }
  text.value = promptHistory.value[historyIdx.value] || ''
  nextTick(() => {
    adjustHeight()
    const el = textarea.value
    if (el) {
      el.focus()
      el.setSelectionRange(text.value.length, text.value.length)
    }
  })
  return true
}

const atOpen = ref(false)
const atQuery = ref('')
const atStart = ref(0)
const atCursor = ref(0)
const atIndex = ref(0)
const atFiles = ref<string[]>([])
const atSkills = ref<{ name: string; description?: string; source?: string; path?: string }[]>([])
let atTimer: ReturnType<typeof setTimeout> | null = null
let atSeq = 0

const commands = computed(() => {
  const snap = snapshot.value?.commands
  if (snap && snap.length) return snap
  return cachedCommands.value
})

interface SlashEntry {
  kind: 'command' | 'skill'
  name: string
  description?: string
  source?: string
}

const allSlashEntries = computed<SlashEntry[]>(() => {
  const seen = new Set<string>()
  const out: SlashEntry[] = []
  for (const c of commands.value) {
    if (!c?.name || seen.has(c.name)) continue
    seen.add(c.name)
    out.push({ kind: 'command', name: c.name, description: c.description || '' })
  }
  for (const s of slashSkills.value) {
    if (!s?.name || seen.has(s.name)) continue
    seen.add(s.name)
    out.push({
      kind: 'skill',
      name: s.name,
      description: s.description || '',
      source: s.source || '',
    })
  }
  return out
})

const filteredCommands = computed(() => {
  const q = slashQuery.value.toLowerCase()
  return allSlashEntries.value
    .filter(
      (c) =>
        !q ||
        c.name.toLowerCase().includes(q) ||
        (c.description || '').toLowerCase().includes(q),
    )
    .slice(0, 20)
})

async function loadSlashSkills() {
  const cwd = activeProject.value
  if (!cwd) {
    slashSkills.value = []
    return
  }
  const seq = ++slashSkillsSeq
  try {
    const res = await api.get(`/api/skills?cwd=${encodeURIComponent(cwd)}`)
    if (seq === slashSkillsSeq) {
      slashSkills.value = Array.isArray(res.skills) ? res.skills : []
    }
  } catch {
    if (seq === slashSkillsSeq) slashSkills.value = []
  }
}

interface AtEntry {
  kind: 'skill' | 'file'
  key: string
  label: string
  description?: string
  name: string
}

const atEntries = computed<AtEntry[]>(() => {
  const q = atQuery.value.trim().toLowerCase()
  const skills = atSkills.value
    .filter(
      (s) =>
        !q ||
        s.name.toLowerCase().includes(q) ||
        (s.description || '').toLowerCase().includes(q),
    )
    .slice(0, 6)
    .map((s) => ({
      kind: 'skill' as const,
      key: `skill:${s.name}`,
      label: s.name,
      description: s.description || '',
      name: s.name,
    }))
  const files = atFiles.value.slice(0, 8).map((f) => ({
    kind: 'file' as const,
    key: `file:${f}`,
    label: f,
    name: f,
  }))
  return [...skills, ...files]
})

function adjustHeight() {
  const el = textarea.value
  if (!el) return
  el.style.height = 'auto'
  el.style.height = Math.min(el.scrollHeight, 200) + 'px'
}

watch(text, () => nextTick(adjustHeight))

watch(focusTick, async () => {
  await nextTick()
  textarea.value?.focus()
})

watch(composerInsert, async (val) => {
  if (!val) return
  composerInsert.value = null
  const cur = text.value.trimEnd()
  text.value = cur ? `${cur}\n${val}` : val
  await nextTick()
  adjustHeight()
  textarea.value?.focus()
  const pos = text.value.length
  textarea.value?.setSelectionRange(pos, pos)
})

watch(slashOpen, (v) => {
  if (v) atOpen.value = false
})

function detectSlash() {
  const m = text.value.match(/^\/(\S*)$/)
  if (m) {
    slashOpen.value = true
    slashQuery.value = m[1] || ''
    slashIndex.value = Math.min(slashIndex.value, Math.max(0, filteredCommands.value.length - 1))
    atOpen.value = false
    if (slashSkills.value.length === 0) void loadSlashSkills()
  } else {
    slashOpen.value = false
  }
}

function detectAt() {
  if (slashOpen.value) {
    atOpen.value = false
    return
  }
  const el = textarea.value
  if (!el) return
  const pos = el.selectionStart ?? text.value.length
  const before = text.value.slice(0, pos)
  const m = before.match(/(?:^|\s)@([^\s@]*)$/)
  if (!m) {
    atOpen.value = false
    return
  }
  const query = m[1] || ''
  atStart.value = pos - query.length - 1
  atCursor.value = pos
  atQuery.value = query
  atOpen.value = true
  atIndex.value = 0
  if (atTimer) clearTimeout(atTimer)
  const seq = ++atSeq
  atTimer = setTimeout(async () => {
    const cwd = activeProject.value
    if (!cwd) return
    try {
      const [filesRes, skillsRes] = await Promise.all([
        api.get(`/api/files?cwd=${encodeURIComponent(cwd)}&q=${encodeURIComponent(query)}`),
        api.get(`/api/skills?cwd=${encodeURIComponent(cwd)}`),
      ])
      if (seq === atSeq) {
        atFiles.value = Array.isArray(filesRes.files) ? filesRes.files : []
        atSkills.value = Array.isArray(skillsRes.skills) ? skillsRes.skills : []
      }
    } catch {
      if (seq === atSeq) {
        atFiles.value = []
      }
    }
  }, 130)
}

function onInput() {
  detectSlash()
  if (!slashOpen.value) detectAt()
  else atOpen.value = false
  nextTick(adjustHeight)
}

function chooseCommand(name: string) {
  text.value = `/${name} `
  slashOpen.value = false
  atOpen.value = false
  nextTick(() => {
    adjustHeight()
    textarea.value?.focus()
  })
}

function chooseFile(path: string) {
  const before = text.value.slice(0, atStart.value)
  const after = text.value.slice(atCursor.value)
  const insert = `${path} `
  text.value = before + insert + after
  atOpen.value = false
  nextTick(() => {
    adjustHeight()
    const pos = before.length + insert.length
    textarea.value?.focus()
    textarea.value?.setSelectionRange(pos, pos)
  })
}

function chooseSkill(name: string) {
  const before = text.value.slice(0, atStart.value)
  const after = text.value.slice(atCursor.value)
  const command = `/${name} `
  // Slash commands/skills in agy are expanded when they start the message.
  let next: string
  if (!before.trim()) {
    next = command + after.replace(/^\s+/, '')
  } else if (before.trimStart().startsWith('/')) {
    next = before + command + after
  } else {
    next = command + `${before.trim()} ${after.trimStart()}`.trimEnd()
  }
  if (next && !next.endsWith(' ')) next += ' '
  text.value = next
  atOpen.value = false
  nextTick(() => {
    adjustHeight()
    textarea.value?.focus()
    const pos = next.length
    textarea.value?.setSelectionRange(pos, pos)
  })
}

function chooseEntry(entry: AtEntry | undefined) {
  if (!entry) return
  if (entry.kind === 'skill') chooseSkill(entry.name)
  else chooseFile(entry.name)
}

function onKeydown(e: KeyboardEvent) {
  if (e.isComposing || composing.value) return
  if (slashOpen.value) {
    const n = filteredCommands.value.length
    if (e.key === 'ArrowDown') {
      e.preventDefault()
      if (n) slashIndex.value = (slashIndex.value + 1) % n
      return
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault()
      if (n) slashIndex.value = (slashIndex.value - 1 + n) % n
      return
    }
    if ((e.key === 'Enter' || e.key === 'Tab') && n) {
      e.preventDefault()
      chooseCommand(filteredCommands.value[slashIndex.value].name)
      return
    }
    if (e.key === 'Escape') {
      e.preventDefault()
      slashOpen.value = false
      return
    }
  }
  if (atOpen.value) {
    const n = atEntries.value.length
    if (e.key === 'ArrowDown') {
      e.preventDefault()
      if (n) atIndex.value = (atIndex.value + 1) % n
      return
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault()
      if (n) atIndex.value = (atIndex.value - 1 + n) % n
      return
    }
    if ((e.key === 'Enter' || e.key === 'Tab') && n) {
      e.preventDefault()
      chooseEntry(atEntries.value[atIndex.value])
      return
    }
    if (e.key === 'Escape') {
      e.preventDefault()
      atOpen.value = false
      return
    }
  }
  if (e.key === 'Escape' && running.value) {
    e.preventDefault()
    void stopPrompt()
    return
  }
  if (e.key === 'ArrowUp' && !slashOpen.value && !atOpen.value) {
    const el = textarea.value
    if (el && el.selectionStart === 0 && el.selectionEnd === 0) {
      if (recallHistory(-1)) {
        e.preventDefault()
        return
      }
    }
  }
  if (e.key === 'ArrowDown' && !slashOpen.value && !atOpen.value) {
    const el = textarea.value
    if (el && el.selectionStart === text.value.length && el.selectionEnd === text.value.length && historyIdx.value !== -1) {
      if (recallHistory(1)) {
        e.preventDefault()
        return
      }
    }
  }
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault()
    void submit()
  }
}

function readDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader()
    r.onload = () => resolve(String(r.result || ''))
    r.onerror = () => reject(r.error)
    r.readAsDataURL(file)
  })
}

async function addFiles(files: FileList | File[] | null | undefined) {
  if (!files) return
  for (const file of Array.from(files)) {
    if (file.type.startsWith('image/')) {
      if (file.size > 8 * 1024 * 1024) {
        toast(t('attachmentTooLarge', { name: file.name }), 'error')
        continue
      }
      try {
        const dataUrl = await readDataUrl(file)
        const comma = dataUrl.indexOf(',')
        const data = comma >= 0 ? dataUrl.slice(comma + 1) : ''
        attachments.value.push({
          id: uid(),
          name: file.name,
          kind: 'image',
          preview: dataUrl,
          block: { type: 'image', data, mimeType: file.type || 'image/png' },
        })
      } catch (e: any) {
        toast(e?.message || String(e), 'error')
      }
    } else {
      if (file.size > 512 * 1024) {
        toast(t('attachmentTooLarge', { name: file.name }), 'error')
        continue
      }
      try {
        const content = await file.text()
        attachments.value.push({
          id: uid(),
          name: file.name,
          kind: 'text',
          block: {
            type: 'resource',
            resource: {
              uri: `file:///${file.name}`,
              mimeType: file.type || 'text/plain',
              text: content,
            },
          },
        })
      } catch (e: any) {
        toast(e?.message || String(e), 'error')
      }
    }
  }
}

function onFileChange(e: Event) {
  const input = e.target as HTMLInputElement
  void addFiles(input.files)
  input.value = ''
}

function onPaste(e: ClipboardEvent) {
  const files = e.clipboardData?.files
  if (files && files.length) {
    e.preventDefault()
    void addFiles(files)
  }
}

function onDrop(e: DragEvent) {
  dragging.value = false
  void addFiles(e.dataTransfer?.files)
}

function removeAttachment(id: string) {
  attachments.value = attachments.value.filter((a) => a.id !== id)
}

async function submit() {
  if (creating.value || sending.value || loadingSession.value) return
  const content = text.value.trim()
  const blocks: any[] = []
  if (content) blocks.push({ type: 'text', text: content })
  for (const a of attachments.value) blocks.push(a.block)
  if (!blocks.length) return
  const prevText = text.value
  const prevAttachments = [...attachments.value]
  sending.value = true
  if (content) pushPromptHistory(content)
  text.value = ''
  attachments.value = []
  slashOpen.value = false
  atOpen.value = false
  await nextTick()
  adjustHeight()
  try {
    await sendPrompt(blocks)
  } catch {
    if (!text.value) text.value = prevText
    if (attachments.value.length === 0) attachments.value = prevAttachments
    await nextTick()
    adjustHeight()
  } finally {
    sending.value = false
  }
}

function onCompositionStart() {
  composing.value = true
}
function onCompositionEnd() {
  composing.value = false
  onInput()
}

onMounted(() => {
  adjustHeight()
  textarea.value?.focus()
})

onBeforeUnmount(() => {
  if (atTimer) clearTimeout(atTimer)
  stopRecordTimer()
})

const canSend = computed(
  () =>
    !creating.value &&
    !sending.value &&
    !loadingSession.value &&
    (!!text.value.trim() || attachments.value.length > 0),
)

// ---------- Voice input (offline tinyasr transcription) ----------
const recording = ref(false)
const transcribing = ref(false)
const recordSeconds = ref(0)
const savedSelection = ref<{ start: number; end: number } | null>(null)
let recordTimer: ReturnType<typeof setInterval> | null = null

const recordingTimeLabel = computed(() => {
  const m = Math.floor(recordSeconds.value / 60)
  const s = recordSeconds.value % 60
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`
})

const activeQueued = computed(() => {
  const id = snapshot.value?.sessionId
  return id ? queuedCounts.value[id] || 0 : 0
})

const liveLevel = computed(() => Math.max(0, Math.min(1, voiceLive.value.level || 0)))
const levelBars = computed(() =>
  [0.45, 0.8, 1, 0.65, 0.4].map((f) =>
    Math.max(2, Math.round(13 * f * (0.25 + 0.75 * liveLevel.value))),
  ),
)

function stopRecordTimer() {
  if (recordTimer) {
    clearInterval(recordTimer)
    recordTimer = null
  }
}

async function startRecording() {
  if (transcribing.value || recording.value) return
  const el = textarea.value
  const start = el?.selectionStart ?? text.value.length
  const end = el?.selectionEnd ?? text.value.length
  savedSelection.value = { start, end }
  try {
    await api.post('/api/voice/start', {})
    recording.value = true
    recordSeconds.value = 0
    voiceLive.value = { level: 0, text: '', language: null, recording: true }
    stopRecordTimer()
    const maxSeconds = Math.max(10, Number(config.value?.voiceMaxSeconds || 120))
    recordTimer = setInterval(() => {
      recordSeconds.value++
      if (recordSeconds.value >= maxSeconds) void stopMic()
    }, 1000)
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  }
}

async function toggleMic() {
  if (transcribing.value) return
  if (!recording.value) await startRecording()
  else await stopMic()
}

function insertTranscript(txt: string) {
  const sel = savedSelection.value
  const start = Math.min(sel?.start ?? text.value.length, text.value.length)
  const end = Math.min(sel?.end ?? text.value.length, text.value.length)
  const before = text.value.slice(0, Math.min(start, end))
  const after = text.value.slice(Math.max(start, end))
  const needBefore = before.length > 0 && !/\s$/.test(before)
  const needAfter = after.length > 0 && !/^\s/.test(after)
  const inserted = `${needBefore ? ' ' : ''}${txt}${needAfter ? ' ' : ''}`
  text.value = before + inserted + after
  const pos = before.length + inserted.length
  savedSelection.value = { start: pos, end: pos }
  nextTick(() => {
    adjustHeight()
    textarea.value?.focus()
    textarea.value?.setSelectionRange(pos, pos)
  })
}

async function stopMic() {
  if (!recording.value) return
  stopRecordTimer()
  recording.value = false
  transcribing.value = true
  try {
    const res = await api.post('/api/voice/stop', {})
    const txt = String(res?.text || '').trim()
    if (txt) insertTranscript(txt)
    else toast(t('voiceNoSpeech'), 'info')
    if (config.value?.voiceLanguage === 'auto' && res?.lang) {
      toast(t('voiceDetectedLanguage', { lang: res.lang === 'en' ? 'English' : 'فارسی' }), 'info')
    }
  } catch (e: any) {
    toast(e?.message || String(e), 'error')
  } finally {
    transcribing.value = false
    voiceLive.value = { level: 0, text: '', language: null, recording: false }
  }
}

async function cancelMic() {
  if (!recording.value) return
  stopRecordTimer()
  recording.value = false
  voiceLive.value = { level: 0, text: '', language: null, recording: false }
  try {
    await api.post('/api/voice/cancel', {})
  } catch {
    /* ignore */
  }
}

function onMicMouseDown() {
  if (config.value?.voicePushToTalk && !recording.value) void startRecording()
}
function onMicMouseUp() {
  if (config.value?.voicePushToTalk && recording.value) void stopMic()
}
function onMicClick() {
  if (!config.value?.voicePushToTalk) void toggleMic()
}
function onWindowMouseUp() {
  if (config.value?.voicePushToTalk && recording.value) void stopMic()
}

onMounted(() => {
  window.addEventListener('mouseup', onWindowMouseUp)
  loadPromptHistory()
  void loadSlashSkills()
})
onBeforeUnmount(() => window.removeEventListener('mouseup', onWindowMouseUp))

watch(activeProject, () => {
  loadPromptHistory()
  void loadSlashSkills()
})

</script>

<template>
  <div class="relative z-30 border-t border-border/70 bg-bg/70 px-4 pb-4 pt-3 backdrop-blur">
    <div class="relative mx-auto w-full max-w-[840px]">
      <!-- slash commands -->
      <Transition name="fade">
        <div
          v-if="slashOpen"
          class="absolute bottom-full start-0 end-0 z-30 mb-2 overflow-hidden rounded-xl border border-border bg-panel shadow-[var(--shadow)]"
        >
          <div class="flex items-center gap-1.5 border-b border-border/70 px-3 py-2 text-[10.5px] font-medium text-muted">
            <span class="mono text-accent">/</span>
            {{ t('commandsAndSkills') }}
          </div>
          <div class="max-h-64 overflow-y-auto p-1.5">
            <div v-if="filteredCommands.length === 0" class="px-3 py-3 text-center text-xs text-muted">
              {{ t('noCommands') }}
            </div>
            <button
              v-for="(cmd, idx) in filteredCommands"
              :key="cmd.kind + ':' + cmd.name"
              type="button"
              class="flex w-full items-start gap-2.5 rounded-lg px-2.5 py-2 text-start transition-colors hover:bg-panel2"
              :class="idx === slashIndex ? 'bg-accent-soft' : ''"
              @mouseenter="slashIndex = idx"
              @mousedown.prevent="chooseCommand(cmd.name)"
            >
              <Sparkles v-if="cmd.kind === 'skill'" class="mt-1 h-3 w-3 shrink-0 text-accent" />
              <span class="mono shrink-0 text-xs font-semibold text-accent" dir="ltr">/{{ cmd.name }}</span>
              <span class="min-w-0 flex-1 text-[11px] leading-5 text-muted line-clamp-2">{{ cmd.description }}</span>
              <span
                v-if="cmd.kind === 'skill'"
                class="shrink-0 rounded bg-panel2 px-1.5 py-0.5 text-[9.5px] text-muted"
              >{{ t('skill') }}</span>
            </button>
          </div>
        </div>
      </Transition>

      <!-- @ skill + file suggestions -->
      <Transition name="fade">
        <div
          v-if="atOpen"
          class="absolute bottom-full start-0 end-0 z-30 mb-2 overflow-hidden rounded-xl border border-border bg-panel shadow-[var(--shadow)]"
        >
          <div class="flex items-center gap-1.5 border-b border-border/70 px-3 py-2 text-[10.5px] font-medium text-muted">
            <AtSign class="h-3 w-3 text-accent" />
            {{ atEntries.some((e) => e.kind === 'skill') ? t('skillsAndFiles') : t('files') }}
          </div>
          <div class="max-h-64 overflow-y-auto p-1.5">
            <div v-if="atEntries.length === 0" class="px-3 py-3 text-center text-xs text-muted">
              {{ t('noFiles') }}
            </div>
            <button
              v-for="(entry, idx) in atEntries"
              :key="entry.key"
              type="button"
              class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-start transition-colors hover:bg-panel2"
              :class="idx === atIndex ? 'bg-accent-soft' : ''"
              @mouseenter="atIndex = idx"
              @mousedown.prevent="chooseEntry(entry)"
            >
              <Sparkles v-if="entry.kind === 'skill'" class="h-3.5 w-3.5 shrink-0 text-accent" />
              <FileText v-else class="h-3.5 w-3.5 shrink-0 text-muted" />
              <template v-if="entry.kind === 'skill'">
                <span class="mono shrink-0 text-[11px] font-semibold text-accent" dir="ltr">{{ entry.label }}</span>
                <span class="min-w-0 flex-1 truncate text-[10.5px] text-muted">{{ entry.description }}</span>
                <span class="shrink-0 rounded bg-panel2 px-1.5 py-0.5 text-[9.5px] text-muted">{{ t('skill') }}</span>
              </template>
              <span v-else class="mono min-w-0 flex-1 truncate text-[11px] text-text/90" dir="ltr">{{ entry.label }}</span>
            </button>
          </div>
        </div>
      </Transition>

      <!-- composer card -->
      <div
        data-composer-card
        class="relative rounded-2xl border border-border bg-panel shadow-[var(--shadow)] transition-colors focus-within:border-accent/45"
        @dragover.prevent="dragging = true"
        @dragleave="dragging = false"
        @drop.prevent="onDrop"
      >
        <!-- attachments -->
        <div v-if="attachments.length" class="flex flex-wrap items-center gap-2 px-3 pt-3">
          <div
            v-for="a in attachments"
            :key="a.id"
            class="group relative flex items-center gap-2 rounded-xl border border-border bg-panel2 py-1 pe-2 ps-1.5 text-[11px]"
          >
            <img
              v-if="a.kind === 'image' && a.preview"
              :src="a.preview"
              class="h-9 w-9 rounded-lg object-cover"
            />
            <span v-else class="flex h-9 w-9 items-center justify-center rounded-lg bg-panel3 text-muted">
              <FileText class="h-4 w-4" />
            </span>
            <span class="max-w-[150px] truncate">{{ a.name }}</span>
            <button
              type="button"
              class="rounded-md p-0.5 text-muted transition-colors hover:bg-panel3 hover:text-danger"
              :title="t('removeAttachment')"
              @click="removeAttachment(a.id)"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div
          v-if="recording && voiceLive.text"
          class="mx-3 mt-2 rounded-lg border border-border/60 bg-code-bg/70 px-3 py-2 text-[11.5px] leading-6 text-muted"
          dir="auto"
        >
          {{ voiceLive.text }}
        </div>
        <textarea
          ref="textarea"
          v-model="text"
          :dir="composerDir"
          rows="1"
          :placeholder="t('placeholder')"
          class="block max-h-[200px] w-full resize-none bg-transparent px-4 pb-1 pt-3.5 text-[0.93rem] leading-7 text-text outline-none placeholder:text-muted/70"
          @input="onInput"
          @click="detectAt()"
          @keydown="onKeydown"
          @paste="onPaste"
          @compositionstart="onCompositionStart"
          @compositionend="onCompositionEnd"
        />

        <div class="flex items-center justify-between gap-2 px-3 pb-2.5 pt-1">
          <div class="flex min-w-0 items-center gap-1.5">
            <button
              type="button"
              class="rounded-lg p-2 text-muted transition-colors hover:bg-panel2 hover:text-text"
              :title="t('attach')"
              @click="fileInput?.click()"
            >
              <Paperclip class="h-4 w-4" />
            </button>
            <input
              ref="fileInput"
              type="file"
              multiple
              class="hidden"
              @change="onFileChange"
            />
            <ModelPicker />
            <span class="hidden min-w-0 items-center gap-1 truncate text-[10.5px] text-muted/75 2xl:flex">
              <CornerDownLeft class="h-3 w-3 shrink-0" />
              {{ t('inputHint') }}
            </span>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <template v-if="recording">
              <div
                class="flex items-center gap-1.5 rounded-xl border border-danger/35 bg-danger-soft px-2.5 py-1.5 text-[11px] text-danger"
              >
                <span class="h-2 w-2 animate-pulse rounded-full bg-danger"></span>
                <span class="flex h-3.5 items-end gap-0.5" aria-hidden="true">
                  <span
                    v-for="(h, i) in levelBars"
                    :key="i"
                    class="w-0.5 rounded-full bg-danger transition-all duration-100"
                    :style="{ height: h + 'px' }"
                  ></span>
                </span>
                <span class="mono" dir="ltr">{{ recordingTimeLabel }}</span>
                <button
                  type="button"
                  class="ms-0.5 rounded p-0.5 transition-colors hover:bg-danger/20"
                  :title="t('voiceCancel')"
                  @click="cancelMic()"
                >
                  <X class="h-3 w-3" />
                </button>
              </div>
            </template>
            <span
              v-if="activeQueued > 0"
              class="inline-flex items-center gap-1 rounded-xl border border-accent/35 bg-accent-soft px-2 py-1.5 text-[10.5px] font-medium text-accent"
            >
              {{ t('queuedMessages', { count: activeQueued }) }}
            </span>
            <button
              type="button"
              class="flex h-9 w-9 items-center justify-center rounded-xl border transition-colors disabled:cursor-not-allowed disabled:opacity-50"
              :class="
                recording
                  ? 'border-danger/40 bg-danger text-white hover:bg-danger/90'
                  : 'border-border bg-panel2/60 text-muted hover:bg-panel2 hover:text-text'
              "
              :disabled="transcribing"
              :title="transcribing ? t('voiceTranscribing') : recording ? t('voiceStop') : t('voiceStart')"
              @mousedown.prevent="onMicMouseDown()"
              @mouseup.prevent="onMicMouseUp()"
              @click="onMicClick()"
            >
              <LoaderCircle v-if="transcribing" class="spin h-4 w-4" />
              <Square v-else-if="recording" class="h-3.5 w-3.5 fill-current" />
              <Mic v-else class="h-4 w-4" />
            </button>
            <button
              v-if="running"
              type="button"
              class="flex h-9 w-9 items-center justify-center rounded-xl border border-danger/30 bg-danger-soft text-danger transition-colors hover:bg-danger/20"
              :title="t('stop')"
              :aria-label="t('stop')"
              @click="stopPrompt()"
            >
              <Square class="h-3.5 w-3.5 fill-current" />
            </button>
            <button
              v-else
              type="button"
              :disabled="!canSend"
              class="flex h-9 w-9 items-center justify-center rounded-xl bg-accent text-[#0b1020] shadow-sm transition-all hover:bg-accent-strong disabled:cursor-not-allowed disabled:opacity-35"
              :title="t('send')"
              @click="submit()"
            >
              <LoaderCircle v-if="sending || creating" class="spin h-4 w-4" />
              <Send v-else class="h-4 w-4 rtl:rotate-180" />
            </button>
          </div>
        </div>

        <!-- drop overlay -->
        <div
          v-if="dragging"
          class="pointer-events-none absolute inset-0 flex items-center justify-center rounded-2xl border-2 border-dashed border-accent bg-panel/90 text-sm font-medium text-accent"
        >
          {{ t('dropHint') }}
        </div>
      </div>
    </div>
  </div>
</template>
