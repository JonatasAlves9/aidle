// SPDX-License-Identifier: AGPL-3.0-or-later
// Um arquivo do worktree numa aba, ao lado das sessões.
import { memo, useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { worktree } from '../api/client'
import { highlight, languageOf } from '../state/highlight'
import { useLoad, useWorktreeVersion } from '../state/useWorktree'
import { DownloadButton } from './ArtifactCard'
import { isArtifactPath } from '../state/chat'
import { Markdown } from './Markdown'

/** HTML do agente: sem scripts (sandbox) e sem carregar nada de fora (CSP). */
const sandboxed = (html: string) =>
  `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:">${html}`

// `memo`: colorir de novo a cada evento do agente seria desperdício.
const Source = memo(function Source({ path, text }: { path: string; text: string }) {
  const code = text.replace(/\n$/, '')
  const lines = code.split('\n')
  const html = highlight(code, languageOf(path))
  return (
    <div className="source">
      <pre className="source-numbers" aria-hidden="true">
        {lines.map((_, i) => i + 1).join('\n')}
      </pre>
      <pre className="source-code" dangerouslySetInnerHTML={{ __html: html }} />
    </div>
  )
})

export function FileView({ workspaceId, path }: { workspaceId: string; path: string }) {
  const [version] = useWorktreeVersion(workspaceId)
  const { data, error } = useLoad(`${workspaceId}/${path}`, version, () => worktree.file(workspaceId, path))
  const extension = path.slice(path.lastIndexOf('.') + 1).toLowerCase()
  const renders = extension === 'md' || extension === 'html' || extension === 'htm'
  const [source, setSource] = useState(false)
  const scroll = useRef<HTMLDivElement>(null)

  // Foco no conteúdo ao abrir: ⌘A seleciona só o arquivo, não a página toda.
  useEffect(() => {
    scroll.current?.focus({ preventScroll: true })
  }, [workspaceId, path, data, source])

  const selectContent = (event: KeyboardEvent<HTMLDivElement>) => {
    if (!(event.metaKey || event.ctrlKey) || event.altKey || event.key.toLowerCase() !== 'a') return
    const node = scroll.current
    const selection = window.getSelection()
    if (!node || !selection) return
    event.preventDefault()
    selection.selectAllChildren(node)
  }

  const body = () => {
    if (error) return <p className="file-note">{error}</p>
    if (!data) return <p className="file-note">Loading…</p>
    if (data.encoding === 'binary') return <p className="file-note">Binary or very large file: no preview.</p>
    if (data.encoding === 'base64')
      return <img className="preview-image" src={`data:${data.mime};base64,${data.content}`} alt={path} />
    if (renders && !source)
      return extension === 'md' ? (
        <div className="file-doc md">
          <Markdown text={data.content} />
        </div>
      ) : (
        <iframe className="preview-frame" sandbox="" srcDoc={sandboxed(data.content)} title={path} />
      )
    return <Source path={path} text={data.content} />
  }

  return (
    <div className="file-view">
      <div className="file-bar">
        <span className="mono faint">{path}</span>
        {renders && data?.encoding === 'utf8' && (
          <button className="btn btn--sm btn--text" aria-pressed={source} onClick={() => setSource(!source)}>
            {source ? 'Preview' : 'Source'}
          </button>
        )}
        {isArtifactPath(path) && <DownloadButton workspaceId={workspaceId} path={path} />}
      </div>
      <div className="file-scroll" ref={scroll} tabIndex={0} onKeyDown={selectContent}>
        {body()}
      </div>
      {data?.truncated && data.encoding === 'utf8' && <p className="file-note">Showing only the first 400 KB.</p>}
    </div>
  )
}
