import { describe, expect, it } from 'vitest'
import { contextUsage, displayPath, formatDuration, formatTokens, tokensPerSecond, usageTotal } from './context'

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

  it('formats durations and computes total usage', () => {
    expect(formatDuration(450)).toBe('450ms')
    expect(formatDuration(12345)).toBe('12s')
    expect(formatDuration(65000)).toBe('1m 5s')
    expect(usageTotal({ inputTokens: 2291, outputTokens: 12, cachedReadTokens: 9562, totalTokens: 11865 })).toBe(2303)
    expect(usageTotal({ totalTokens: 1000, cachedReadTokens: 900 })).toBe(100)
    expect(usageTotal({ inputTokens: 10, outputTokens: 5, totalTokens: 18 })).toBe(15)
    expect(usageTotal(null)).toBe(0)
  })

  it('shortens WSL home paths with ~', () => {
    expect(displayPath('/home/javad/www/demo', '/home/javad')).toBe('~/www/demo')
    expect(displayPath('/home/javad', '/home/javad')).toBe('~')
    expect(displayPath('/home/javad/', '/home/javad/')).toBe('~')
    expect(displayPath('/home/javad2/app', '/home/javad')).toBe('/home/javad2/app')
    expect(displayPath('/tmp/app', '/home/javad')).toBe('/tmp/app')
    expect(displayPath('/home/javad/www/demo', '')).toBe('/home/javad/www/demo')
    expect(displayPath('', '/home/javad')).toBe('')
  })

  it('computes tokens per second', () => {
    expect(tokensPerSecond(2303, 1000)).toBeCloseTo(2303)
    expect(tokensPerSecond(0, 1000)).toBe(0)
    expect(tokensPerSecond(100, 0)).toBe(0)
  })
})
