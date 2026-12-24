import { describe, expect, it } from 'vitest'
import { applyUpdate } from './reducer'
import type { Snapshot } from './types'

function makeSnap(): Snapshot {
  return {
    sessionId: 's1',
    cwd: '/tmp',
    title: '',
    model: null,
    mode: null,
    thoughtLevel: null,
    models: [],
    modes: [],
    configOptions: [],
    messages: [],
    commands: [],
    usage: null,
    running: false,
    stopReason: null,
    error: null,
    tier: null,
    agent: null,
    createdAt: 0,
    updatedAt: 0,
  }
}

describe('session reducer', () => {
  it('accumulates text and thought chunks into assistant parts', () => {
    const snap = makeSnap()
    snap.messages.push({ id: 'u', role: 'user', text: 'hi', blocks: [], parts: [], createdAt: 0 })
    applyUpdate(snap, {
      sessionUpdate: 'agent_thought_chunk',
      content: { type: 'text', text: 'think ' },
    })
    applyUpdate(snap, {
      sessionUpdate: 'agent_thought_chunk',
      content: { type: 'text', text: 'more' },
    })
    applyUpdate(snap, {
      sessionUpdate: 'agent_message_chunk',
      content: { type: 'text', text: 'hello' },
    })
    const assistant = snap.messages[1]
    expect(assistant.parts.map((p) => p.type)).toEqual(['thought', 'text'])
    expect(assistant.parts[0].text).toBe('think more')
    expect(assistant.parts[1].text).toBe('hello')
  })

  it('merges tool_call and tool_call_update by toolCallId', () => {
    const snap = makeSnap()
    applyUpdate(snap, {
      sessionUpdate: 'tool_call',
      toolCallId: 'c1',
      name: 'run_command',
      status: 'in_progress',
      rawInput: { CommandLine: 'sleep 1' },
    })
    applyUpdate(snap, {
      sessionUpdate: 'tool_call_update',
      toolCallId: 'c1',
      status: 'completed',
      content: [{ type: 'content', content: { type: 'text', text: 'done' } }],
    })
    const parts = snap.messages[0].parts
    expect(parts).toHaveLength(1)
    expect(parts[0].status).toBe('completed')
    expect(parts[0].rawInput.CommandLine).toBe('sleep 1')
    expect(parts[0].content[0].content.text).toBe('done')
  })

  it('updates title, commands, usage and config options', () => {
    const snap = makeSnap()
    applyUpdate(snap, { sessionUpdate: 'session_info_update', title: 'New title' })
    applyUpdate(snap, {
      sessionUpdate: 'available_commands_update',
      availableCommands: [{ name: 'plan', description: 'plan' }],
    })
    applyUpdate(snap, {
      sessionUpdate: 'usage_update',
      used: 10,
      size: 100,
      _meta: { antigravity: { turnUsage: { inputTokens: 5 } } },
    })
    applyUpdate(snap, {
      sessionUpdate: 'config_option_update',
      configOptions: [
        { id: 'model', category: 'model', currentValue: 'gemini-helium' },
        { id: 'thought_level', category: 'thought_level', currentValue: 'low' },
        { id: 'mode', category: 'mode', currentValue: 'auto' },
      ],
    })
    expect(snap.title).toBe('New title')
    expect(snap.commands).toHaveLength(1)
    expect(snap.usage.used).toBe(10)
    expect(snap.usage.turnUsage.inputTokens).toBe(5)
    expect(snap.usage.used).toBe(10)
    expect(snap.usage.size).toBe(100)
    expect(snap.thoughtLevel).toBe('low')
    expect(snap.mode).toBe('auto')
  })
})
