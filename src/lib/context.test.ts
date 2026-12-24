import { describe, expect, it } from 'vitest'
import { contextUsage, formatTokens } from './context'

describe('context usage', () => {
  it('computes rounded percentage from used and size', () => {
    expect(contextUsage({ used: 25000, size: 200000 })).toEqual({
      used: 25000,
      size: 200000,
      percent: 13,
    })
  })

  it('handles missing, zero-size and invalid data', () => {
    expect(contextUsage(null)).toBeNull()
    expect(contextUsage({ used: 10 })).toBeNull()
    expect(contextUsage({ used: 10, size: 0 })).toBeNull()
    expect(contextUsage({ used: 'x', size: 100 })).toBeNull()
    expect(contextUsage({ used: -1, size: 100 })).toBeNull()
  })

  it('formats token counts compactly', () => {
    expect(formatTokens(950)).toBe('950')
    expect(formatTokens(1000)).toBe('1k')
    expect(formatTokens(12500)).toBe('12.5k')
    expect(formatTokens(1_000_000)).toBe('1M')
    expect(formatTokens(1_150_000)).toBe('1.1M')
  })
})
