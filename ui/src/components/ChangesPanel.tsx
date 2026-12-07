import { Fragment, useState, type FormEvent } from 'react'
import { ChevronDown, ChevronRight, MessageSquarePlus, X } from 'lucide-react'
import { worktree } from '../api/client'
import type { ChangeDto } from '../api/generated/ChangeDto'
import { useStore } from '../state/ctx'
import { plural } from '../state/format'
import { parsePatch, type DiffLine } from '../state/patch'
import { useLoad } from '../state/useWorktree'
import type { Workspace } from '../types'

const lineNo = (l: DiffLine): number => l.newNo ?? l.oldNo ?? 0
const label: Record<ChangeDto['status'], string> = {
  added: 'Added',
  modified: 'Modified',
  deleted: 'Deleted',
  renamed: 'Renamed',
}

function Hunks({ workspaceId, path, version }: { workspaceId: string; path: string; version: string }) {
  const { state, actions } = useStore()
  const [draft, setDraft] = useState<{ line: number; text: string } | null>(null)
  const { data, error } = useLoad(`${workspaceId}/${path}`, version, () => worktree.diff(workspaceId, path))
  const comments = state.comments.filter((c) => c.workspaceId === workspaceId && c.path === path)

  if (error) return <p className="empty-line">{error}</p>
  if (!data) return <p className="empty-line">Loading…</p>
  if (data.binary) return <p className="empty-line">Binary or very large file: no preview.</p>
  const hunks = parsePatch(data.patch)
  if (!hunks.length) return <p className="empty-line">No content changes.</p>

  const save = (e: FormEvent) => {
    e.preventDefault()
    if (!draft?.text.trim()) return
    actions.addComment({ workspaceId, path, line: draft.line, body: draft.text.trim() })
    setDraft(null)
  }

  return (
    <>
      <table className="diff">
        <tbody>
          {hunks.map((h, hi) => (
            <Fragment key={hi}>
              <tr className="hunk">
                <td colSpan={4}>{h.header}</td>
              </tr>
              {h.lines.map((l, li) => {
                const key = lineNo(l)
                // Uma linha apagada e uma nova podem ter o mesmo número: o comentário vai na nova.
                const anchor = l.kind !== 'del'
                return (
                  <Fragment key={li}>
                    <tr className={l.kind}>
                      <td className="gutter">
                        <button
                          className="add-comment"
                          aria-label={`Comment on line ${key}`}
                          onClick={() => setDraft({ line: key, text: '' })}
                        >
                          <MessageSquarePlus size={14} className="icon" aria-hidden="true" />
                        </button>
                      </td>
                      <td className="no">{l.oldNo ?? ''}</td>
                      <td className="no">{l.newNo ?? ''}</td>
                      <td className="code">
                        <span className="sign">{l.kind === 'add' ? '+' : l.kind === 'del' ? '−' : ''}</span>
                        {l.text}
                      </td>
                    </tr>
                    {anchor &&
                      comments
                        .filter((c) => c.line === key)
                        .map((c) => (
                          <tr key={c.id}>
                            <td colSpan={4}>
                              <div className="comment-box">
                                <div className="row">
                                  <span>{c.body}</span>
                                  <button className="icon-btn" aria-label="Remove comment" onClick={() => actions.removeComment(c.id)}>
                                    <X size={14} className="icon" aria-hidden="true" />
                                  </button>
                                </div>
                              </div>
                            </td>
                          </tr>
                        ))}
                    {anchor && draft?.line === key && (
                      <tr>
                        <td colSpan={4}>
                          <form className="comment-box" onSubmit={save}>
                            <label>
                              <span className="sr-only">Comment on line {key}</span>
                              <textarea
                                autoFocus
                                value={draft.text}
                                placeholder="Tell Claude what to change here…"
                                onChange={(e) => setDraft({ line: key, text: e.target.value })}
                              />
                            </label>
                            <div className="row">
                              <span className="faint mono">
                                {path.split('/').pop()}:{key}
                              </span>
                              <span className="row" style={{ marginTop: 0 }}>
                                <button type="button" className="btn btn--sm btn--text" onClick={() => setDraft(null)}>
                                  Cancel
                                </button>
                                <button type="submit" className="btn btn--sm btn--primary" disabled={!draft.text.trim()}>
                                  Add comment
                                </button>
                              </span>
                            </div>
                          </form>
                        </td>
                      </tr>
                    )}
                  </Fragment>
                )
              })}
            </Fragment>
          ))}
        </tbody>
      </table>
      {data.truncated && <p className="empty-line">Diff cut short: the file is very large.</p>}
    </>
  )
}

function File({
  workspaceId,
  change,
  version,
  open,
  onToggle,
}: {
  workspaceId: string
  change: ChangeDto
  version: string
  open: boolean
  onToggle: () => void
}) {
  return (
    <section className="file">
      <button className="file-head" aria-expanded={open} onClick={onToggle}>
        {open ? (
          <ChevronDown size={14} className="icon" aria-hidden="true" />
        ) : (
          <ChevronRight size={14} className="icon" aria-hidden="true" />
        )}
        <span className="file-path" title={change.oldPath ? `${change.oldPath} → ${change.path}` : change.path}>
          <bdi>{change.path}</bdi>
        </span>
        <span className="pill">{label[change.status]}</span>
        <span className="fstat">
          +{change.additions} −{change.deletions}
        </span>
      </button>
      {open && <Hunks workspaceId={workspaceId} path={change.path} version={version} />}
    </section>
  )
}

export function ChangesPanel({
  workspace,
  changes,
  version,
  query,
  focus,
  onSendComments,
}: {
  workspace: Workspace
  changes: ChangeDto[]
  version: string
  query: string
  /** Arquivo a abrir, vindo da árvore. */
  focus: string | null
  onSendComments: () => void
}) {
  const { state } = useStore()
  const [toggled, setToggled] = useState<Record<string, boolean>>({})
  const q = query.trim().toLowerCase()
  const files = q ? changes.filter((f) => f.path.toLowerCase().includes(q)) : changes
  const pending = state.comments.filter((c) => c.workspaceId === workspace.id).length

  if (!changes.length)
    return (
      <div className="empty-block">
        No changes yet. Files Claude edits in <span className="mono">{workspace.branch}</span> appear here, compared with{' '}
        <span className="mono">{workspace.baseBranch}</span>.
      </div>
    )
  if (!files.length) return <div className="empty-block">No changed files match “{query}”.</div>

  const add = files.reduce((n, f) => n + f.additions, 0)
  const del = files.reduce((n, f) => n + f.deletions, 0)
  // Poucos arquivos abrem sozinhos; muitos ficam recolhidos para não buscar tudo de uma vez.
  const isOpen = (path: string) => toggled[path] ?? (path === focus || files.length <= 5)

  return (
    <>
      <div className="changes-bar">
        <span className="stat">
          {plural(files.length, 'file')} · +{add} −{del} vs {workspace.baseBranch}
        </span>
        {pending > 0 ? (
          <button className="btn btn--sm btn--primary" onClick={onSendComments}>
            Send {plural(pending, 'comment')} to Claude
          </button>
        ) : (
          <span className="faint">Hover a line to comment</span>
        )}
      </div>
      {files.map((f) => (
        <File
          key={f.path}
          workspaceId={workspace.id}
          change={f}
          version={version}
          open={isOpen(f.path)}
          onToggle={() => setToggled({ ...toggled, [f.path]: !isOpen(f.path) })}
        />
      ))}
    </>
  )
}
