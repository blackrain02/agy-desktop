import { describe, expect, it } from 'vitest'
import { normalizePersianText } from './persian'

describe('normalizePersianText', () => {
  it('converts Arabic letters and removes extra diacritics but keeps fathatan', () => {
    expect(normalizePersianText('علي كتاب سهميهٔ واقعاً مؤثر')).toBe(
      'علی کتاب سهمیه واقعاً موثر',
    )
  })

  it('leaves fenced code and inline code untouched', () => {
    const input = 'علي\n```\nعلي كتاب\n```\nو `علي` در متن'
    const output = normalizePersianText(input)
    expect(output).toContain('```\nعلي كتاب\n```')
    expect(output).toContain('`علي`')
    expect(output.startsWith('علی')).toBe(true)
  })

  it('keeps URLs untouched', () => {
    const input = 'لينك https://example.com/علي كتاب'
    expect(normalizePersianText(input)).toBe('لینک https://example.com/علي کتاب')
  })
})
