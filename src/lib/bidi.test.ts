import { describe, expect, it } from 'vitest'
import { calcDirection, inputDirection, textDir } from './bidi'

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

  it('keeps Persian sentences RTL in the composer even with English words', () => {
    expect(inputDirection('MCP فعال پروژه رو ببینم')).toBe('rtl')
    expect(inputDirection('این یک جمله with several English words in it است')).toBe('rtl')
    expect(inputDirection('hello world')).toBe('ltr')
    expect(inputDirection('', 'rtl')).toBe('rtl')
  })
})
