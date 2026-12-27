export interface TerminalContextApi {
  hasSelection: () => boolean
  getSelection: () => string
  clearSelection: () => void
  selectAll: () => void
  paste: (text: string) => boolean
}

let api: TerminalContextApi | null = null

export function registerTerminalContext(next: TerminalContextApi | null) {
  api = next
}

export function getTerminalContext(): TerminalContextApi | null {
  return api
}
