<script setup lang="ts">
import { computed, ref } from 'vue'
import { renderMarkdown } from '../lib/markdown'
import { t } from '../lib/i18n'
import { api } from '../lib/api'
import { activeProject, config, copyText, toast } from '../lib/store'

const props = defineProps<{ source: string; normalize?: boolean; streaming?: boolean }>()

const html = computed(() =>
  renderMarkdown(props.source || '', {
    normalize: props.normalize ?? config.value?.normalizePersian ?? true,
    copyLabel: t('copy'),
    streaming: props.streaming,
    basePath: activeProject.value,
  }),
)

const root = ref<HTMLElement | null>(null)

async function onClick(e: MouseEvent) {
  const target = e.target as HTMLElement | null
  if (!target) return
  const copyBtn = target.closest('.code-copy') as HTMLButtonElement | null
  if (copyBtn) {
    const block = copyBtn.closest('.code-block')
    const prose = block?.querySelector('.code-prose')
    const code = prose
      ? Array.from(prose.querySelectorAll('.code-line'))
          .map((el) => el.textContent || '')
          .join('\n')
      : block?.querySelector('pre code')?.textContent || ''
    const ok = await copyText(code)
    if (ok) {
      copyBtn.textContent = t('copied')
      setTimeout(() => {
        copyBtn.textContent = t('copy')
      }, 1400)
    }
    return
  }
  const anchor = target.closest('a') as HTMLAnchorElement | null
  if (anchor) {
    e.preventDefault()
    const href = anchor.getAttribute('href') || ''
    if (href.startsWith('file://')) {
      const path = decodeURIComponent(href.replace(/^file:\/\//, ''))
      if (path.startsWith('/')) {
        try {
          await api.post('/api/open', { path })
        } catch (err: any) {
          toast(err?.message || String(err), 'error')
        }
      }
    } else if (/^https?:\/\//.test(href)) {
      try {
        await api.post('/api/open-url', { url: href })
      } catch (err: any) {
        toast(err?.message || String(err), 'error')
      }
    }
    return
  }
}
</script>

<template>
  <div ref="root" class="md" dir="auto" v-html="html" @click="onClick"></div>
</template>
