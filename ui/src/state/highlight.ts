// SPDX-License-Identifier: AGPL-3.0-or-later
// Cores de sintaxe. O highlight.js escapa o texto: o HTML devolvido só tem os `span` dele.
import hljs from 'highlight.js/lib/common'
import dart from 'highlight.js/lib/languages/dart'
import dockerfile from 'highlight.js/lib/languages/dockerfile'
import elixir from 'highlight.js/lib/languages/elixir'

hljs.registerLanguage('dart', dart)
hljs.registerLanguage('dockerfile', dockerfile)
hljs.registerLanguage('elixir', elixir)

/** Extensões que o highlight.js não conhece pelo nome. */
const ALIASES: Record<string, string> = {
  tsx: 'typescript',
  mts: 'typescript',
  cts: 'typescript',
  vue: 'xml',
  svelte: 'xml',
  astro: 'xml',
  svg: 'xml',
  toml: 'ini',
  env: 'ini',
  jsonc: 'json',
  lock: 'ini',
  exs: 'elixir',
  gitignore: 'bash',
}

/** Acima disto o texto fica sem cor, para não travar a tela. */
const LIMIT = 200_000

export function languageOf(path: string): string | undefined {
  const name = path.slice(path.lastIndexOf('/') + 1).toLowerCase()
  if (name === 'dockerfile') return 'dockerfile'
  if (name === 'makefile') return 'makefile'
  const extension = name.slice(name.lastIndexOf('.') + 1)
  const language = ALIASES[extension] ?? extension
  return hljs.getLanguage(language) ? language : undefined
}

const escape = (text: string) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')

export function highlight(text: string, language: string | undefined): string {
  if (!language || !hljs.getLanguage(language) || text.length > LIMIT) return escape(text)
  return hljs.highlight(text, { language, ignoreIllegals: true }).value
}

/** Uma linha de HTML por linha de texto: os `span` abertos são fechados e reabertos na virada. */
export function highlightLines(text: string, language: string | undefined): string[] {
  const open: string[] = []
  return highlight(text, language)
    .split('\n')
    .map((line) => {
      const start = open.join('')
      for (const [tag] of line.matchAll(/<span[^>]*>|<\/span>/g)) {
        if (tag === '</span>') open.pop()
        else open.push(tag)
      }
      return start + line + '</span>'.repeat(open.length)
    })
}
