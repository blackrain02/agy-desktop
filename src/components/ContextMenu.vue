<script setup lang="ts">
import { markRaw, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { ClipboardPaste, Copy, Scissors, TextCursorInput } from 'lucide-vue-next'
import { copyText, toast } from '../lib/store'
import { getTerminalContext, type TerminalContextApi } from '../lib/terminalContext'
import { t } from '../lib/i18n'

type ActionId = 'cut' | 'copy' | 'paste' | 'selectAll'

interface MenuItem {
  id: ActionId
  label: string
  icon: any
}

type TextControl = HTMLInputElement | HTMLTextAreaElement

const open = ref(false)
const x = ref(0)
const y = ref(0)
const items = ref<MenuItem[]>([])
const menuEl = ref<HTMLElement | null>(null)

let targetControl: TextControl | null = null
let targetEditable: HTMLElement | null = null
let targetTerminal: TerminalContextApi | null = null
let selStart = 0
let selEnd = 0
let selectedText = ''

function close() {
  open.value = false
  items.value = []
  targetControl = null
  targetEditable = null
  targetTerminal = null
  selectedText = ''
}

function textControlOf(el: Element | null): TextControl | null {
  const input = el?.closest('input, textarea') as TextControl | null
  if (!input) return null
  if (input instanceof HTMLInputElement) {
    const nonText = new Set([
      'button',
      'checkbox',
      'radio',
      'file',
      'range',
      'color',
      'submit',
      'reset',
      'image',
      'hidden',
      'number',
      'date',
      'datetime-local',
      'month',
      'time',
      'week',
    ])
    if (nonText.has(input.type)) return null
  }
  if (typeof input.selectionStart !== 'number') return null
  return input
}

function contentEditableOf(el: Element | null): HTMLElement | null {
  const host = el?.closest('[contenteditable]') as HTMLElement | null
  return host && host.isContentEditable ? host : null
}

function buildMenu(control: TextControl | null, editable: HTMLElement | null, docSelection: string) {
  const menu: MenuItem[] = []
  if (control) {
    const start = control.selectionStart ?? 0
    const end = control.selectionEnd ?? start
    selStart = start
    selEnd = end
    selectedText = control.value.slice(start, end)
    const readOnly = control.readOnly || control.disabled
    const canCopy = selectedText.length > 0 && !(control instanceof HTMLInputElement && control.type === 'password')
    if (canCopy) {
      menu.push({ id: 'copy', label: t('copy'), icon: markRaw(Copy) })
    }
    if (canCopy && !readOnly) {
      menu.unshift({ id: 'cut', label: t('cut'), icon: markRaw(Scissors) })
    }
    if (!readOnly) {
      menu.push({ id: 'paste', label: t('paste'), icon: markRaw(ClipboardPaste) })
    }
    menu.push({ id: 'selectAll', label: t('selectAll'), icon: markRaw(TextCursorInput) })
  } else if (editable) {
    selectedText = docSelection
    selStart = 0
    selEnd = 0
    if (selectedText.length > 0) {
      menu.push({ id: 'cut', label: t('cut'), icon: markRaw(Scissors) })
      menu.push({ id: 'copy', label: t('copy'), icon: markRaw(Copy) })
    }
    menu.push({ id: 'paste', label: t('paste'), icon: markRaw(ClipboardPaste) })
    menu.push({ id: 'selectAll', label: t('selectAll'), icon: markRaw(TextCursorInput) })
  } else if (docSelection.length > 0) {
    selectedText = docSelection
    selStart = 0
    selEnd = 0
    menu.push({ id: 'copy', label: t('copy'), icon: markRaw(Copy) })
  }
  return menu
}

function onContextMenu(e: MouseEvent) {
  e.preventDefault()
  const el = e.target instanceof Element ? e.target : null
  if (el?.closest('[data-app-context-menu]')) return
  if (el?.closest('.xterm')) {
    const terminal = getTerminalContext()
    if (terminal) {
      const selection = terminal.getSelection()
      selectedText = selection
      selStart = 0
      selEnd = 0
      const menu: MenuItem[] = []
      if (selection.length > 0) {
        menu.push({ id: 'copy', label: t('copy'), icon: markRaw(Copy) })
      }
      menu.push({ id: 'paste', label: t('paste'), icon: markRaw(ClipboardPaste) })
      menu.push({ id: 'selectAll', label: t('selectAll'), icon: markRaw(TextCursorInput) })
      targetTerminal = terminal
      items.value = menu
      x.value = e.clientX
      y.value = e.clientY
      open.value = true
      nextTick(() => {
        const rect = menuEl.value?.getBoundingClientRect()
        if (!rect) return
        const maxX = window.innerWidth - rect.width - 8
        const maxY = window.innerHeight - rect.height - 8
        if (x.value > maxX) x.value = Math.max(8, maxX)
        if (y.value > maxY) y.value = Math.max(8, maxY)
      })
      return
    }
  }
  const control = textControlOf(el)
  const editable = control ? null : contentEditableOf(el)
  const docSelection = !control && !editable ? (window.getSelection()?.toString() || '') : window.getSelection()?.toString() || ''
  const menu = buildMenu(control, editable, docSelection)
  if (menu.length === 0) {
    close()
    return
  }
  targetControl = control
  targetEditable = editable
  items.value = menu
  x.value = e.clientX
  y.value = e.clientY
  open.value = true
  nextTick(() => {
    const rect = menuEl.value?.getBoundingClientRect()
    if (!rect) return
    const maxX = window.innerWidth - rect.width - 8
    const maxY = window.innerHeight - rect.height - 8
    if (x.value > maxX) x.value = Math.max(8, maxX)
    if (y.value > maxY) y.value = Math.max(8, maxY)
  })
}

function onPointerDown(e: MouseEvent) {
  if (!open.value) return
  const el = e.target instanceof Element ? e.target : null
  if (!el?.closest('[data-app-context-menu]')) close()
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape' && open.value) {
    e.preventDefault()
    close()
  }
}

function replaceInputSelection(el: TextControl, text: string) {
  el.focus()
  el.setRangeText(text, selStart, selEnd, 'end')
  el.dispatchEvent(new Event('input', { bubbles: true }))
}

async function doCopy() {
  if (!selectedText) return
  const ok = await copyText(selectedText)
  if (!ok) toast(t('copyFailed'), 'error')
  close()
}

async function doCut() {
  const el = targetControl || targetEditable
  if (!el || !selectedText) return
  const ok = await copyText(selectedText)
  if (!ok) {
    toast(t('copyFailed'), 'error')
    return
  }
  if (targetControl) {
    replaceInputSelection(targetControl, '')
  } else if (targetEditable) {
    targetEditable.focus()
    document.execCommand('delete')
  }
  close()
}

async function doPaste() {
  const control = targetControl
  const editable = targetEditable
  const terminal = targetTerminal
  close()
  let text = ''
  try {
    text = await navigator.clipboard.readText()
  } catch {
    toast(t('pasteFailed'), 'error')
    return
  }
  if (!text) return
  if (terminal) {
    terminal.paste(text)
  } else if (control) {
    replaceInputSelection(control, text)
  } else if (editable) {
    editable.focus()
    document.execCommand('insertText', false, text)
  }
}

function doSelectAll() {
  if (targetTerminal) {
    targetTerminal.selectAll()
  } else if (targetControl) {
    targetControl.focus()
    targetControl.select()
  } else if (targetEditable) {
    targetEditable.focus()
    const range = document.createRange()
    range.selectNodeContents(targetEditable)
    const sel = window.getSelection()
    sel?.removeAllRanges()
    sel?.addRange(range)
  }
  close()
}

function run(item: MenuItem) {
  if (item.id === 'copy') void doCopy()
  else if (item.id === 'cut') void doCut()
  else if (item.id === 'paste') void doPaste()
  else if (item.id === 'selectAll') doSelectAll()
}

onMounted(() => {
  document.addEventListener('contextmenu', onContextMenu, true)
  window.addEventListener('mousedown', onPointerDown, true)
  window.addEventListener('keydown', onKeyDown, true)
  window.addEventListener('scroll', close, true)
  window.addEventListener('resize', close)
  window.addEventListener('blur', close)
})
onBeforeUnmount(() => {
  document.removeEventListener('contextmenu', onContextMenu, true)
  window.removeEventListener('mousedown', onPointerDown, true)
  window.removeEventListener('keydown', onKeyDown, true)
  window.removeEventListener('scroll', close, true)
  window.removeEventListener('resize', close)
  window.removeEventListener('blur', close)
})
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="open"
        ref="menuEl"
        class="fixed z-[130] min-w-[168px] rounded-xl border border-border bg-panel/95 p-1 shadow-[var(--shadow)] backdrop-blur"
        :style="{ left: `${x}px`, top: `${y}px` }"
        data-app-context-menu
        @contextmenu.prevent
      >
        <button
          v-for="item in items"
          :key="item.id"
          type="button"
          class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-start text-[11px] text-text/90 transition-colors hover:bg-panel2"
          @mousedown.prevent
          @click="run(item)"
        >
          <component :is="item.icon" class="h-3.5 w-3.5 shrink-0 text-muted" />
          <span>{{ item.label }}</span>
        </button>
      </div>
    </Transition>
  </Teleport>
</template>
