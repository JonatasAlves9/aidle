import { Fragment, useState, type FormEvent } from 'react'
import { ChevronDown, ChevronRight, MessageSquarePlus, X } from 'lucide-react'
import { diffs, fileStats } from '../mock/data'
import { repoName } from '../state/derive'
import { useStore } from '../state/ctx'
import type { DiffFile, DiffLine, Workspace } from '../types'
import { plural } from '../state/format'

const lineKey = (l: DiffLine): number => l.newNo ?? l.oldNo ?? 0

function FileDiff({ workspaceId, file }: { workspaceId: string; file: DiffFile }) {
  const { state, actions } = useStore()
  const [open, setOpen] = useState(true)
  const [draft, setDraft] = useState<{ line: number; text: string } | null>(null)
  const { add, del } = fileStats(file)
  const comments = state.comments.filter((c) => c.workspaceId === workspaceId && c.path === file.path)

  const save = (e: FormEvent) => {
    e.preventDefault()
    if (!draft || !draft.text.trim()) return
    actions.addComment({ workspaceId, path: file.path, line: draft.line, body: draft.text.trim() })
    setDraft(null)
  }

  return (
    <section className="file">
      <button className="file-head" aria-expanded={open} onClick={() => setOpen(!open)}>
        {open ? (
          <ChevronDown size={14} className="icon" aria-hidden="true" />
        ) : (
          <ChevronRight size={14} className="icon" aria-hidden="true" />
        )}
        <span className="file-path" title={file.path}>
          <bdi>{file.path}</bdi>
        </span>
        <span className="pill">{file.status === 'A' ? 'Added' : 'Modified'}</span>
        <span className="fstat">
          +{add} −{del}
        </span>
      </button>
      {open && (
        <table className="diff">
          <tbody>
            {file.hunks.map((h, hi) => (
              <Fragment key={hi}>
                <tr className="hunk">
                  <td colSpan={4}>{h.header}</td>
                </tr>
                {h.lines.map((l, li) => {
                  const key = lineKey(l)
                  const here = comments.filter((c) => c.line === key)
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
                      {here.map((c) => (
                        <tr key={c.id}>
                          <td colSpan={4}>
                            <div className="comment-box">
                              <div className="row">
                                <span>{c.body}</span>
                                <span className="row" style={{ marginTop: 0 }}>
                                  <span className="pill" data-tone={c.sent ? 'positive' : 'warning'}>
                                    {c.sent ? 'Sent to Claude' : 'Pending'}
                                  </span>
                                  {!c.sent && (
                                    <button
                                      className="icon-btn"
                                      style={{ width: 24, height: 24, minHeight: 0 }}
                                      aria-label="Remove comment"
                                      onClick={() => actions.removeComment(c.id)}
                                    >
                                      <X size={14} className="icon" aria-hidden="true" />
                                    </button>
                                  )}
                                </span>
                              </div>
                            </div>
                          </td>
                        </tr>
                      ))}
                      {draft?.line === key && (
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
                                  {file.path.split('/').pop()}:{key}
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
      )}
    </section>
  )
}

export function ChangesPanel({ workspace, query = '' }: { workspace: Workspace; query?: string }) {
  const { state, actions } = useStore()
  const all = diffs[workspace.id] ?? []
  const q = query.trim().toLowerCase()
  const files = q ? all.filter((f) => f.path.toLowerCase().includes(q)) : all
  const add = files.reduce((s, f) => s + fileStats(f).add, 0)
  const del = files.reduce((s, f) => s + fileStats(f).del, 0)
  const pending = state.comments.filter((c) => c.workspaceId === workspace.id && !c.sent).length

  if (all.length && !files.length) return <div className="empty-block">No changed files match “{query}”.</div>
  if (!files.length) {
    return (
      <div className="empty-block">
        No changes yet. Files Claude edits in <span className="mono">{workspace.branch}</span> appear here, compared
        with <span className="mono">{workspace.base}</span>.
      </div>
    )
  }

  return (
    <>
      <div className="changes-bar">
        <span className="stat">
          {plural(files.length, 'file')} · +{add} −{del} vs {workspace.base}
        </span>
        {pending > 0 ? (
          <button className="btn btn--sm btn--primary" onClick={() => actions.sendComments(workspace.id)}>
            Send {plural(pending, 'comment')} to Claude
          </button>
        ) : (
          <span className="faint">Hover a line to comment</span>
        )}
      </div>
      {files.map((f) => (
        <FileDiff key={f.path} workspaceId={workspace.id} file={f} />
      ))}
    </>
  )
}

type TermLine = { text: string; dim?: boolean }

function statusLines(w: Workspace): TermLine[] {
  const files = diffs[w.id] ?? []
  if (!files.length) return [{ text: `## ${w.branch}...origin/${w.base}` }, { text: 'nothing to commit, working tree clean', dim: true }]
  return [
    { text: `## ${w.branch}...origin/${w.base}` },
    ...files.map((f) => ({ text: `${f.status === 'A' ? '??' : ' M'} ${f.path}` })),
  ]
}

export function TerminalPanel({ workspace }: { workspace: Workspace }) {
  const [lines, setLines] = useState<TermLine[]>(() => [
    { text: '$ git status -sb', dim: true },
    ...statusLines(workspace),
  ])
  const [value, setValue] = useState('')
  const prompt = `~/aidle/workspaces/${repoName(workspace.repoId)}/${workspace.name}`

  const run = (e: FormEvent) => {
    e.preventDefault()
    const cmd = value.trim()
    if (!cmd) return
    setValue('')
    if (cmd === 'clear') return setLines([])
    const out: TermLine[] =
      cmd.startsWith('git status')
        ? statusLines(workspace)
        : cmd === 'pwd'
          ? [{ text: prompt }]
          : [{ text: `Prototype: "${cmd}" is not executed. The daemon will run it in this worktree.`, dim: true }]
    setLines((l) => [...l, { text: `$ ${cmd}`, dim: true }, ...out])
  }

  return (
    <div className="terminal" role="region" aria-label="Terminal">
      {lines.map((l, i) => (
        <div key={i} className={`line${l.dim ? ' dim' : ''}`}>
          {l.text}
        </div>
      ))}
      <form onSubmit={run}>
        <span className="dim" aria-hidden="true">
          {prompt.split('/').pop()} $
        </span>
        <label style={{ flex: 1, display: 'flex' }}>
          <span className="sr-only">Command</span>
          <input value={value} onChange={(e) => setValue(e.target.value)} autoComplete="off" spellCheck={false} />
        </label>
      </form>
    </div>
  )
}
