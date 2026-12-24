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
