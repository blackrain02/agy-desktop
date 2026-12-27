import { apiToken } from './api'
import MarkdownIt from 'markdown-it'
import hljs from 'highlight.js/lib/common'
import DOMPurify from 'dompurify'
import { normalizePersianText } from './persian'
import { calcDirection } from './bidi'

const md = new MarkdownIt({
  html: false,
  linkify: true,
  breaks: false,
  typographer: false,
})

// agy links local files with file:// URIs; allow them here (they are handled by the app, never navigated to).
const defaultValidateLink = md.validateLink.bind(md)
md.validateLink = (url: string) => {
  const trimmed = (url || '').trim().toLowerCase()
  if (trimmed.startsWith('file://')) return true
  return defaultValidateLink(url)
}

function escapeHtml(text: string): string {
  return md.utils.escapeHtml(text)
}

function highlightCode(code: string, lang: string): string {
  if (lang && hljs.getLanguage(lang)) {
    try {
      return hljs.highlight(code, { language: lang, ignoreIllegals: true }).value
    } catch {
      /* fall through */
    }
  }
  if (!lang) {
    try {
      const auto = hljs.highlightAuto(code)
      if (auto.language && auto.relevance > 5) return auto.value
    } catch {
      /* ignore */
    }
  }
  return escapeHtml(code)
}

const PROSE_LANGS = new Set(['', 'text', 'txt', 'plaintext', 'plain', 'md', 'markdown', 'log', 'csv', 'tsv'])
const hasPersianRe = /[\u0600-\u06FF]/

md.renderer.rules.fence = (tokens, idx) => {
  const token = tokens[idx]
  const info = (token.info || '').trim().split(/\s+/)[0] || ''
  const lang = info.toLowerCase()
  const code = token.content || ''
  const label = info || 'text'
  const copyLabel = escapeHtml(md.__copyLabel || 'Copy')
  const isProse =
    PROSE_LANGS.has(lang) &&
    (lang === '' ? calcDirection(code) === 'rtl' : hasPersianRe.test(code))
  if (isProse) {
    const lines = code
      .replace(/\n$/, '')
      .split('\n')
      .map((line) => {
        const dir = calcDirection(line)
        const dirAttr = dir ? ` dir="${dir}"` : ''
        return `<div class="code-line"${dirAttr}>${escapeHtml(line) || '&nbsp;'}</div>`
      })
      .join('')
    return (
      `<div class="code-block" dir="ltr">` +
      `<div class="code-head"><span class="code-lang">${escapeHtml(label)}</span>` +
      `<button class="code-copy" type="button">${copyLabel}</button></div>` +
      `<div class="code-prose">${lines}</div></div>\n`
    )
  }
  const highlighted = md.__disableHighlight ? escapeHtml(code) : highlightCode(code, lang)
  return (
    `<div class="code-block" dir="ltr">` +
    `<div class="code-head"><span class="code-lang">${escapeHtml(label)}</span>` +
    `<button class="code-copy" type="button">${copyLabel}</button></div>` +
    `<pre><code class="hljs">${highlighted}</code></pre></div>\n`
  )
}

// Inline code stays LTR by default, except when its content is actually Persian prose.
md.renderer.rules.code_inline = (tokens, idx) => {
  const token = tokens[idx]
  const content = token.content || ''
  const dir = calcDirection(content)
  const attr = dir === 'rtl' ? ' dir="rtl"' : ''
  return `<code${attr}>${escapeHtml(content)}</code>`
}

// Local WSL images referenced with markdown syntax are proxied through the Rust backend.
const defaultImageRule = md.renderer.rules.image
md.renderer.rules.image = (tokens, idx, options, env, self) => {
  const token = tokens[idx]
  const src = String(token.attrGet('src') ?? '')
  if (src && !/^(https?:|data:|blob:)/i.test(src)) {
    let path = src.replace(/^file:\/\//, '')
    try {
      path = decodeURIComponent(path)
    } catch {
      /* keep raw */
    }
    if (!path.startsWith('/')) {
      const base = (md.__basePath || '').replace(/\/+$/, '')
      if (base) path = `${base}/${path}`
    }
    if (path.startsWith('/')) {
      const tokenQuery = apiToken ? `&token=${encodeURIComponent(apiToken)}` : ''
      token.attrSet('src', `/api/fs/raw?path=${encodeURIComponent(path)}${tokenQuery}`)
    }
  }
  if (defaultImageRule) return defaultImageRule(tokens, idx, options, env, self)
  return self.renderToken(tokens, idx, options)
}

// GitHub-style task list items: "- [ ] todo", "- [x] done"
md.core.ruler.after('inline', 'task_lists', (state: any) => {
  const tokens = state.tokens
  for (let i = 2; i < tokens.length; i++) {
    const token = tokens[i]
    if (token.type !== 'inline') continue
    if (tokens[i - 1]?.type !== 'paragraph_open' || tokens[i - 2]?.type !== 'list_item_open') {
      continue
    }
    const first = token.children?.find((c: any) => c.type === 'text')
    if (!first) continue
    const match = first.content.match(/^\[([ xX])\]\s+/)
    if (!match) continue
    const checked = match[1].toLowerCase() === 'x'
    first.content = first.content.slice(match[0].length)
    const checkbox = new state.Token('html_inline', '', 0)
    checkbox.content = `<input type="checkbox" disabled${checked ? ' checked' : ''} class="task-checkbox" /> `
    token.children = [checkbox, ...(token.children || [])]
    tokens[i - 2].attrJoin('class', 'task-list-item')
    for (let j = i - 3; j >= 0; j--) {
      const t = tokens[j]
      if (t.type === 'bullet_list_open' || t.type === 'ordered_list_open') {
        t.attrJoin('class', 'contains-task-list')
        break
      }
      if (t.type === 'bullet_list_close' || t.type === 'ordered_list_close') break
    }
  }
  return true
})

declare module 'markdown-it' {
  interface MarkdownIt {
    __copyLabel?: string
    __basePath?: string
    __disableHighlight?: boolean
  }
}

export interface RenderOptions {
  normalize?: boolean
  copyLabel?: string
  streaming?: boolean
  basePath?: string
}

function visibleText(el: Element): string {
  let out = ''
  for (const node of Array.from(el.childNodes)) {
    if (node.nodeType === Node.TEXT_NODE) {
      out += node.nodeValue || ''
    } else if (node.nodeType === Node.ELEMENT_NODE) {
      const tag = (node as Element).tagName.toLowerCase()
      if (tag === 'pre' || tag === 'code' || tag === 'script' || tag === 'style') continue
      out += ' ' + visibleText(node as Element) + ' '
    }
  }
  return out
}

// Script-ratio based direction per block: handles English identifiers inside Persian sentences and
// parentheses correctly (unlike dir="auto", which only looks at the first strong character).
function applyBidiDirections(html: string): string {
  if (typeof DOMParser === 'undefined') return html
  try {
    const doc = new DOMParser().parseFromString(html, 'text/html')
    const blocks = doc.body.querySelectorAll(
      'p, h1, h2, h3, h4, h5, h6, li, blockquote, th, td',
    )
    for (const el of Array.from(blocks)) {
      if (el.closest('pre')) continue
      const dir = calcDirection(visibleText(el))
      if (dir) el.setAttribute('dir', dir)
    }
    // Wrap tables in a scroll container so wide tables scroll horizontally without squeezing
    // narrow columns into one-character-wide vertical text.
    for (const table of Array.from(doc.body.querySelectorAll('table'))) {
      if (table.parentElement?.classList.contains('md-table-wrap')) continue
      const wrap = doc.createElement('div')
      wrap.className = 'md-table-wrap'
      table.parentNode?.insertBefore(wrap, table)
      wrap.appendChild(table)
    }
    return doc.body.innerHTML
  } catch {
    return html
  }
}

const renderCache = new Map<string, string>()
const RENDER_CACHE_LIMIT = 80

export function renderMarkdown(source: string, opts: RenderOptions = {}): string {
  const raw = source || ''
  const normalize = !!opts.normalize
  const copyLabel = opts.copyLabel || 'Copy'
  const basePath = opts.basePath || ''
  const streaming = !!opts.streaming
  // Streaming chunks change on every frame; only cache settled renders.
  if (!streaming) {
    const key = `${normalize ? 1 : 0}|${basePath}|${copyLabel}|${raw}`
    const hit = renderCache.get(key)
    if (hit !== undefined) {
      renderCache.delete(key)
      renderCache.set(key, hit)
      return hit
    }
    let text = raw
    if (normalize) text = normalizePersianText(text)
    md.__copyLabel = copyLabel
    md.__basePath = basePath
    md.__disableHighlight = false
    const html = md.render(text)
    const clean = DOMPurify.sanitize(html, { ADD_ATTR: ['target'] })
    const out = applyBidiDirections(clean)
    renderCache.set(key, out)
    if (renderCache.size > RENDER_CACHE_LIMIT) {
      const oldest = renderCache.keys().next().value
      if (oldest !== undefined) renderCache.delete(oldest)
    }
    return out
  }
  let text = raw
  if (normalize) text = normalizePersianText(text)
  md.__copyLabel = copyLabel
  md.__basePath = basePath
  md.__disableHighlight = true
  const html = md.render(text)
  const clean = DOMPurify.sanitize(html, { ADD_ATTR: ['target'] })
  return applyBidiDirections(clean)
}
