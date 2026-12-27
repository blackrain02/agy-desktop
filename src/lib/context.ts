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

export function usageTotal(usage: any): number {
  if (!usage) return 0
  const total = Number(usage.totalTokens)
  if (Number.isFinite(total) && total > 0) return total
  const input = Number(usage.inputTokens) || 0
  const output = Number(usage.outputTokens) || 0
  const thought = Number(usage.thoughtTokens) || 0
  const sum = input + output + thought
  return Number.isFinite(sum) && sum > 0 ? sum : 0
}
