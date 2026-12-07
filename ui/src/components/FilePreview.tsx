import { useEffect } from 'react'
import { X } from 'lucide-react'
import { worktree } from '../api/client'
import { useLoad } from '../state/useWorktree'
import { Markdown } from './Markdown'

/** HTML do agente: sem scripts (sandbox) e sem carregar nada de fora (CSP). */
const sandboxed = (html: string) =>
  `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:">${html}`

export function FilePreview({ workspaceId, path, onClose }: { workspaceId: string; path: string; onClose: () => void }) {
  const { data, error } = useLoad(`${workspaceId}/${path}`, '', () => worktree.file(workspaceId, path))
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', esc)
    return () => window.removeEventListener('keydown', esc)
  }, [onClose])

  const extension = path.slice(path.lastIndexOf('.') + 1).toLowerCase()
  const body = () => {
    if (error) return <p className="form-error">{error}</p>
    if (!data) return <p className="muted">Loading…</p>
    if (data.encoding === 'binary') return <p className="muted">Binary or very large file: no preview.</p>
    if (data.encoding === 'base64')
      return <img className="preview-image" src={`data:${data.mime};base64,${data.content}`} alt={path} />
    if (extension === 'html' || extension === 'htm')
      return <iframe className="preview-frame" sandbox="" srcDoc={sandboxed(data.content)} title={path} />
    if (extension === 'md')
      return (
        <div className="preview-text md">
          <Markdown text={data.content} />
        </div>
      )
    return <pre className="preview-text">{data.content}</pre>
  }

  return (
    <div className="scrim" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog dialog--wide" role="dialog" aria-modal="true" aria-label={path}>
        <div className="dialog-head">
          <h2 className="mono">{path}</h2>
          <button className="icon-btn" aria-label="Close preview" onClick={onClose}>
            <X size={16} className="icon" aria-hidden="true" />
          </button>
        </div>
        {body()}
        {data?.truncated && data.encoding === 'utf8' && <p className="muted">Showing only the first 400 KB.</p>}
      </div>
    </div>
  )
}
