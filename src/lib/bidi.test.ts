import { describe, expect, it } from 'vitest'
import { calcDirection, textDir } from './bidi'

describe('bidi direction heuristic', () => {
  it('returns rtl for Persian lines that start with a Latin filename', () => {
    expect(calcDirection('HeaderStyle39.vue (نوار جستجو، تغییر زبان و منوی موبایل)')).toBe('rtl')
  })

  it('returns rtl for a mixed sentence with several English identifiers', () => {
    expect(calcDirection('کامیت اولیه (cf65823 - Initial commit from demo project) ثبت شد')).toBe('rtl')
  })

  it('returns ltr for pure English lines', () => {
    expect(calcDirection('Run the command to build the project')).toBe('ltr')
  })

  it('returns null when there are no strong characters', () => {
    expect(calcDirection('123 (45) .')).toBeNull()
    expect(textDir('123')).toBe('ltr')
  })
})
