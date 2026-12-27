export interface ContextUsage {
  used: number
  size: number
  percent: number
}

export function formatTokens(n: number): string {
  if (!Number.isFinite(n) || n < 0) return '0'
  if (n >= 1_000_000) {
    const v = n / 1_000_000
    return `${Number.isInteger(v) ? v : v.toFixed(1)}M`
  }
  if (n >= 1000) {
    const v = n / 1000
    return `${Number.isInteger(v) ? v : v.toFixed(1)}k`
  }
  return String(Math.round(n))
}

export function contextUsage(usage: any): ContextUsage | null {
  if (!usage || usage.used == null || usage.size == null) return null
  const used = Number(usage.used)
  const size = Number(usage.size)
  if (!Number.isFinite(used) || used < 0 || !Number.isFinite(size) || size <= 0) return null
  return { used, size, percent: Math.round((used / size) * 100) }
}

export function formatDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return ''
  if (ms < 1000) return `${Math.round(ms)}ms`
  const totalSec = ms / 1000
  if (totalSec < 10) return `${totalSec.toFixed(1)}s`
  if (totalSec < 60) return `${Math.round(totalSec)}s`
  const m = Math.floor(totalSec / 60)
  const s = Math.round(totalSec % 60)
  return `${m}m ${s}s`
}

// Total non-cached tokens: agy reports uncached inputTokens separately from
// cachedReadTokens/cachedWriteTokens, while totalTokens includes cached reads (which can be
// 90%+ of a long turn). Exclude cached tokens so the displayed total reflects actual work.
export function usageTotal(usage: any): number {
  if (!usage) return 0
  if (usage.inputTokens != null || usage.outputTokens != null) {
    const input = Number(usage.inputTokens) || 0
    const output = Number(usage.outputTokens) || 0
    const sum = input + output
    return Number.isFinite(sum) && sum > 0 ? sum : 0
  }
  const total = Number(usage.totalTokens) || 0
  const cached = (Number(usage.cachedReadTokens) || 0) + (Number(usage.cachedWriteTokens) || 0)
  const sum = Math.max(0, total - cached)
  return Number.isFinite(sum) ? sum : 0
}

export function tokensPerSecond(totalTokens: number, durationMs: number): number {
  if (!Number.isFinite(totalTokens) || !Number.isFinite(durationMs) || totalTokens <= 0 || durationMs <= 0) {
    return 0
  }
  return totalTokens / (durationMs / 1000)
}

// Shorten paths inside the WSL home directory to use a leading "~" for display.
export function displayPath(path: string | null | undefined, home?: string | null): string {
  const raw = (path || '').trim()
  if (!raw) return ''
  const clean = raw.replace(/\/+$/, '') || '/'
  const h = (home || '').trim().replace(/\/+$/, '')
  if (h && h !== '/') {
    if (clean === h) return '~'
    if (clean.startsWith(h + '/')) return '~' + clean.slice(h.length)
  }
  return clean
}
