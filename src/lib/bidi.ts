export type TextDir = 'rtl' | 'ltr'

// Heuristic direction detector: lines that start with an English identifier but are mostly Persian
// (e.g. "HeaderStyle39.vue (نوار جستجو ...)") should still get an RTL base direction so parentheses
// and punctuation around Persian text are ordered correctly.
export function calcDirection(text: string): TextDir | null {
  let rtl = 0
  let ltr = 0
  for (const ch of text || '') {
    const code = ch.codePointAt(0)
    if (code == null) continue
    if (
      (code >= 0x0590 && code <= 0x08ff) ||
      (code >= 0xfb1d && code <= 0xfdff) ||
      (code >= 0xfe70 && code <= 0xfeff)
    ) {
      rtl++
    } else if (
      (code >= 0x41 && code <= 0x5a) ||
      (code >= 0x61 && code <= 0x7a) ||
      (code >= 0x00c0 && code <= 0x024f)
    ) {
      ltr++
    }
  }
  if (!rtl && !ltr) return null
  return rtl > 0 && (ltr === 0 || rtl >= ltr * 0.5) ? 'rtl' : 'ltr'
}

export function textDir(text: string): TextDir {
  return calcDirection(text) || 'ltr'
}
