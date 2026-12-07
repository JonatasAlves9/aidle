import { memo } from 'react'
import ReactMarkdown, { type Components } from 'react-markdown'
import remarkGfm from 'remark-gfm'

const link = (href: string | undefined, children: React.ReactNode) => (
  <a href={href} title={href} target="_blank" rel="noreferrer noopener">
    {children}
  </a>
)

const components: Components = {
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
