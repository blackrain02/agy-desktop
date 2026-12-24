// Conservative modern-Persian normalizer. Applied to prose only; code, inline code and URLs are untouched.
export function normalizePersianText(input: string): string {
  if (!input) return input
  const lines = input.split('\n')
  let fence: string | null = null
  const out = lines.map((line) => {
    const trimmed = line.trimStart()
    if (fence) {
      if (trimmed.startsWith(fence)) fence = null
      return line
    }
    if (trimmed.startsWith('```') || trimmed.startsWith('~~~')) {
      fence = trimmed.slice(0, 3)
      return line
    }
    return normalizeInline(line)
  })
  return out.join('\n')
}

function normalizeInline(line: string): string {
  const protectedParts: string[] = []
  const protect = (s: string) => {
    const token = `\uE000${protectedParts.length}\uE001`
    protectedParts.push(s)
    return token
  }
  let text = line
  text = text.replace(/`[^`\n]*`/g, protect)
  text = text.replace(/https?:\/\/[^\s)\]]+/g, protect)
  text = text.replace(/file:\/\/[^\s)\]]+/g, protect)
  text = applyOrthographyRules(text)
  for (let i = protectedParts.length - 1; i >= 0; i--) {
    text = text.split(`\uE000${i}\uE001`).join(protectedParts[i])
  }
  return text
}

function applyOrthographyRules(text: string): string {
  return (
    text
      // heh + combining hamza above -> plain heh
      .replace(/\u0647\u0654/g, '\u0647')
      // Arabic yeh / alef maksura -> Persian yeh
      .replace(/[\u064A\u0649]/g, '\u06CC')
      // Arabic kaf -> Persian kaf
      .replace(/\u0643/g, '\u06A9')
      // Arabic teh marbuta -> heh
      .replace(/\u0629/g, '\u0647')
      // Arabic waw with hamza -> waw
      .replace(/\u0624/g, '\u0648')
      // remove all diacritics except fathatan (U+064B)
      .replace(/[\u064C-\u065F\u0670]/g, '')
      // remove tatweel
      .replace(/\u0640/g, '')
  )
}
