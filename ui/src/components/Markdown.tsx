// SPDX-License-Identifier: AGPL-3.0-or-later
import { memo } from 'react'
import ReactMarkdown, { type Components } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { highlight } from '../state/highlight'

const link = (href: string | undefined, children: React.ReactNode) => (
  <a href={href} title={href} target="_blank" rel="noreferrer noopener">
    {children}
  </a>
)

const components: Components = {
  // Um bloco com a linguagem declarada ganha cores.
  code: ({ className, children }) => {
    const language = /language-([\w-]+)/.exec(className ?? '')?.[1]
    if (!language) return <code className={className}>{children}</code>
    return <code className={className} dangerouslySetInnerHTML={{ __html: highlight(String(children), language) }} />
  },
  a: ({ href, children }) => link(href, children),
  // Uma imagem remota na resposta do agente seria carregada sozinha e poderia levar dados na URL
  // (injeção de prompt). Vira um link, que só abre se o usuário clicar.
  img: ({ src, alt }) => link(typeof src === 'string' ? src : undefined, alt || 'image'),
}

/** Texto do agente. HTML embutido não é interpretado. */
export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return (
    <ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
      {text}
    </ReactMarkdown>
  )
})
