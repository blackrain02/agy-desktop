import type { Snapshot, Message } from './types'

export function uid(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID()
  return 'id-' + Math.random().toString(36).slice(2) + Date.now().toString(36)
}

function ensureAssistant(snap: Snapshot): Message {
  const last = snap.messages[snap.messages.length - 1]
  if (last && last.role === 'assistant') return last
  const msg: Message = {
    id: uid(),
    role: 'assistant',
    text: '',
    blocks: [],
    parts: [],
    createdAt: Date.now(),
  }
  snap.messages.push(msg)
  return msg
}

function pushTextPart(snap: Snapshot, kind: 'text' | 'thought', delta: string) {
  const msg = ensureAssistant(snap)
  const lastPart = msg.parts[msg.parts.length - 1]
  if (lastPart && lastPart.type === kind) {
    lastPart.text = (lastPart.text || '') + delta
    return
  }
  msg.parts.push({ id: uid(), type: kind, text: delta })
}

function contentText(update: any): string | null {
  const c = update?.content
  if (c && c.type === 'text' && typeof c.text === 'string') return c.text
  return null
}

export function applyUpdate(snap: Snapshot, update: any) {
  if (!update || !update.sessionUpdate) return
  const kind = update.sessionUpdate
  switch (kind) {
    case 'user_message_chunk': {
      const text = contentText(update)
      if (text == null) return
      const last = snap.messages[snap.messages.length - 1]
      if (last && last.role === 'user') {
        last.text = (last.text || '') + text
      } else {
        snap.messages.push({
          id: uid(),
          role: 'user',
          text,
          blocks: [{ type: 'text', text }],
          parts: [],
          createdAt: Date.now(),
        })
      }
      break
    }
    case 'agent_message_chunk': {
      const text = contentText(update)
      if (text != null) pushTextPart(snap, 'text', text)
      break
    }
    case 'agent_thought_chunk': {
      const text = contentText(update)
      if (text != null) pushTextPart(snap, 'thought', text)
      break
    }
    case 'tool_call':
    case 'tool_call_update': {
      const msg = ensureAssistant(snap)
      const toolCallId = update.toolCallId || ''
      const data: any = { ...update }
      delete data.sessionUpdate
      let existing: any = null
      for (let i = snap.messages.length - 1; i >= 0 && !existing; i--) {
        const m = snap.messages[i]
        if (m.role !== 'assistant') continue
        for (let j = m.parts.length - 1; j >= 0; j--) {
          const p = m.parts[j]
          if (p.type === 'tool' && p.toolCallId === toolCallId) {
            existing = p
            break
          }
        }
      }
      if (existing) {
        Object.assign(existing, data)
      } else {
        msg.parts.push({ id: uid(), type: 'tool', ...data })
      }
      break
    }
    case 'plan': {
      const msg = ensureAssistant(snap)
      const entries = update.entries ?? []
      const existing = msg.parts.find((p: any) => p.type === 'plan')
      if (existing) existing.entries = entries
      else msg.parts.push({ id: uid(), type: 'plan', entries })
      break
    }
    case 'available_commands_update': {
      snap.commands = update.availableCommands || []
      break
    }
    case 'session_info_update': {
      if (typeof update.title === 'string') snap.title = update.title
      break
    }
    case 'usage_update': {
      const turn = update?._meta?.antigravity?.turnUsage
      snap.usage = { used: update.used ?? null, size: update.size ?? null }
      if (turn) snap.usage.turnUsage = turn
      break
    }
    case 'config_option_update': {
      if (Array.isArray(update.configOptions)) {
        snap.configOptions = update.configOptions
        deriveConfig(snap)
      }
      break
    }
    case 'current_mode_update': {
      if (typeof update.currentModeId === 'string') {
        snap.mode = update.currentModeId
        for (const o of snap.configOptions) {
          if (o.id === 'mode' || o.category === 'mode') o.currentValue = update.currentModeId
        }
      }
      break
    }
    default:
      break
  }
  snap.updatedAt = Date.now()
}

export function deriveConfig(snap: Snapshot) {
  let baseModel: string | null = null
  let thought: string | null = null
  let mode: string | null = null
  for (const o of snap.configOptions || []) {
    const cat = o.category || ''
    if (o.id === 'thought_level' || cat === 'thought_level') {
      thought = o.currentValue ?? null
    } else if (o.id === 'mode' || cat === 'mode') {
      mode = o.currentValue ?? null
    } else if (o.id === 'model' || cat === 'model') {
      baseModel = o.currentValue ?? null
    }
  }
  if (thought) snap.thoughtLevel = thought
  if (mode) snap.mode = mode
  if (baseModel && thought) {
    const full = `${baseModel}-${thought}`
    const exists = (snap.models || []).some((m) => m.modelId === full)
    snap.model = exists ? full : baseModel
  } else if (baseModel && !thought) {
    snap.model = baseModel
  }
}

export function addErrorPart(snap: Snapshot, message: string) {
  const msg = ensureAssistant(snap)
  msg.parts.push({ id: uid(), type: 'error', message })
  snap.error = message
}

export function applyConfigEvent(snap: Snapshot, ev: any) {
  if (ev.model !== undefined) snap.model = ev.model
  if (ev.mode !== undefined) snap.mode = ev.mode
  if (ev.thoughtLevel !== undefined) snap.thoughtLevel = ev.thoughtLevel
  if (Array.isArray(ev.configOptions)) snap.configOptions = ev.configOptions
  if (Array.isArray(ev.models) && ev.models.length) snap.models = ev.models
  if (Array.isArray(ev.modes) && ev.modes.length) snap.modes = ev.modes
}
