export interface Config {
  language: 'fa' | 'en'
  projects: string[]
  activeProject: string | null
  wslDistro: string
  agyBin: string
  agySwitchBin: string
  defaultModel: string | null
  defaultMode: string | null
  defaultThoughtLevel: string | null
  agent: string | null
  persianRulesEnabled: boolean
  persianRules: string
  normalizePersian: boolean
  theme: 'dark' | 'light'
  fontSize: number
  dangerouslySkipPermissions: boolean
  pinnedSessions: string[]
  sessionTitles: Record<string, string>
  soundEnabled: boolean
  voiceLanguage: 'fa' | 'en' | 'auto'
  voiceMaxSeconds: number
  voiceInputDevice: string | null
  voicePushToTalk: boolean
  queuedMessages: 'queue' | 'send-immediately'
  closeToTray: boolean
  sandboxEnabled: boolean
  extraDirs: string[]
  includeDefaultCustomizations: boolean
  ideMcpEnabled: boolean
  projectOverrides?: Record<string, ProjectOverrides>
}

export interface ProjectOverrides {
  sandboxEnabled?: boolean
  extraDirs?: string[]
  includeDefaultCustomizations?: boolean
  ideMcpEnabled?: boolean
}

export interface ModelInfo {
  modelId: string
  name: string
  description?: string
}

export interface ModeInfo {
  id: string
  name: string
  description?: string
}

export interface ConfigOptionChoice {
  value: string
  name: string
  description?: string
}

export interface ConfigOption {
  id: string
  name: string
  category?: string
  type?: string
  currentValue?: string
  options?: ConfigOptionChoice[]
}

export interface Message {
  id: string
  role: 'user' | 'assistant'
  text: string
  blocks: any[]
  parts: any[]
  createdAt: number
  durationMs?: number
  turnUsage?: any
}

export interface Snapshot {
  sessionId: string
  cwd: string
  title: string
  model: string | null
  mode: string | null
  thoughtLevel: string | null
  models: ModelInfo[]
  modes: ModeInfo[]
  configOptions: ConfigOption[]
  messages: Message[]
  commands: { name: string; description: string; input?: any }[]
  usage: any | null
  running: boolean
  stopReason: string | null
  error: string | null
  tier: any | null
  agent: string | null
  createdAt: number
  updatedAt: number
}

export interface SessionItem {
  sessionId: string
  cwd: string
  title: string
  updatedAt?: string | number
}

export interface Permission {
  id: string
  sessionId: string
  toolCall: any
  options: { optionId: string; name?: string; kind?: string }[]
}

export interface StatusInfo {
  loggedIn: boolean
  version: string
  agyPath: string | null
  agyFound: boolean
  error: string | null
  distro: string
  home: string
  platform: string
}

export interface Attachment {
  id: string
  name: string
  kind: 'image' | 'text'
  block: any
  preview?: string
}

declare global {
  interface Window {
    ipc?: { postMessage: (message: string) => void }
  }
}
