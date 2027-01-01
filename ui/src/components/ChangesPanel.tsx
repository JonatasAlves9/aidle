// SPDX-License-Identifier: AGPL-3.0-or-later
import { Fragment, useMemo, useRef, useState, type FormEvent } from 'react'
import { ChevronDown, ChevronRight, MessageSquarePlus, X } from 'lucide-react'
import { worktree } from '../api/client'
import type { ChangeDto } from '../api/generated/ChangeDto'
import { useStore } from '../state/ctx'
import { plural } from '../state/format'
import { highlightLines, languageOf } from '../state/highlight'
import { parsePatch, type DiffHunk, type DiffLine } from '../state/patch'
import { useLoad } from '../state/useWorktree'
import { useViewed } from '../state/viewed'
import type { Workspace } from '../types'
import { FileIcon } from './FileIcon'

const lineNo = (l: DiffLine): number => l.newNo ?? l.oldNo ?? 0
const tone: Partial<Record<ChangeDto['status'], string>> = { added: 'positive', deleted: 'negative', modified: 'warning' }
const label: Record<ChangeDto['status'], string> = {
  added: 'Added',
  modified: 'Modified',
  deleted: 'Deleted',
  renamed: 'Renamed',
}

/** O HTML colorido de cada linha. O antes e o depois são lidos separados, como no arquivo. */
function colorize(hunks: DiffHunk[], path: string): Map<DiffLine, string> {
  const language = languageOf(path)
  const html = new Map<DiffLine, string>()
  for (const hunk of hunks)
    for (const skip of ['add', 'del'] as const) {
      const side = hunk.lines.filter((l) => l.kind !== skip)
      const colored = highlightLines(side.map((l) => l.text).join('\n'), language)
      side.forEach((l, i) => html.set(l, colored[i]))
    }
  return html
}

function Hunks({ workspaceId, path, version }: { workspaceId: string; path: string; version: string }) {
  const { state, actions } = useStore()
  const [draft, setDraft] = useState<{ line: number; text: string } | null>(null)
  const { data, error } = useLoad(`${workspaceId}/${path}`, version, () => worktree.diff(workspaceId, path))
  const comments = state.comments.filter((c) => c.workspaceId === workspaceId && c.path === path)
  const hunks = useMemo(() => parsePatch(data?.patch ?? ''), [data])
  const html = useMemo(() => colorize(hunks, path), [hunks, path])

  if (error) return <p className="empty-line">{error}</p>
  if (!data) return <p className="empty-line">Loading…</p>
  if (data.binary) return <p className="empty-line">Binary or very large file: no preview.</p>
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
                        <span dangerouslySetInnerHTML={{ __html: html.get(l) ?? '' }} />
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
  viewed,
  onViewed,
  onOpen,
}: {
  workspaceId: string
  change: ChangeDto
  version: string
  open: boolean
  onToggle: () => void
  viewed: boolean
  onViewed: (viewed: boolean) => void
  onOpen: (path: string, keep?: boolean) => void
}) {
  const section = useRef<HTMLElement>(null)
  // Recolher pelo cabeçalho grudado deixaria a rolagem no meio de outro arquivo: volta ao começo deste.
  const rewind = () => {
    const el = section.current
    if (el?.parentElement && el.getBoundingClientRect().top < el.parentElement.getBoundingClientRect().top)
      el.scrollIntoView()
  }
  const toggle = () => {
    if (open) rewind()
    onToggle()
  }
  // Um arquivo apagado não tem o que abrir.
  const gone = change.status === 'deleted'
  return (
    <section ref={section} className="file" data-viewed={viewed || undefined}>
      <div className="file-head">
        <button className="file-toggle" aria-expanded={open} aria-label={`Diff of ${change.path}`} onClick={toggle}>
          {open ? (
            <ChevronDown size={14} className="icon" aria-hidden="true" />
          ) : (
            <ChevronRight size={14} className="icon" aria-hidden="true" />
          )}
        </button>
        <button
          className="file-name"
          title={`${change.oldPath ? `${change.oldPath} → ` : ''}${change.path}${gone ? '' : ' (open in a tab)'}`}
          onClick={() => (gone ? toggle() : onOpen(change.path))}
          onDoubleClick={() => !gone && onOpen(change.path, true)}
        >
          <FileIcon path={change.path} />
          <span className="file-path">
            <bdi>{change.path}</bdi>
          </span>
        </button>
        {/* O resto da linha também abre e fecha o diff; para o teclado, basta a seta. */}
        <button className="file-meta" tabIndex={-1} aria-hidden="true" onClick={toggle}>
          <span className="pill" data-tone={tone[change.status]}>
            {label[change.status]}
          </span>
          <span className="fstat">
            <span className="add">+{change.additions}</span> <span className="del">−{change.deletions}</span>
          </span>
        </button>
        <label className="file-viewed">
          <input type="checkbox" checked={viewed} onChange={(e) => {
              if (e.target.checked) rewind()
              onViewed(e.target.checked)
            }}
          />
          Viewed
        </label>
      </div>
      {open && <Hunks workspaceId={workspaceId} path={change.path} version={version} />}
    </section>
  )
}

export function ChangesPanel({
  workspace,
  changes,
  version,
  query,
  onSendComments,
  onOpen,
}: {
  workspace: Workspace
  changes: ChangeDto[]
  version: string
  query: string
  onSendComments: () => void
  onOpen: (path: string, keep?: boolean) => void
}) {
  const { state } = useStore()
  const [toggled, setToggled] = useState<Record<string, boolean>>({})
  const { isViewed, setViewed } = useViewed(workspace.id)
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
  const seen = files.filter(isViewed).length
  // Tudo começa recolhido: o diff de um arquivo só é buscado quando ele é aberto.
  const isOpen = (path: string) => toggled[path] ?? false

  return (
    <>
      <div className="changes-bar">
        <span className="stat">
          {plural(files.length, 'file')} · +{add} −{del} vs {workspace.baseBranch}
          {seen > 0 && ` · ${seen}/${files.length} viewed`}
        </span>
        {pending > 0 ? (
          <button className="btn btn--sm btn--primary" onClick={onSendComments}>
            Send {plural(pending, 'comment')} to Claude
          </button>
        ) : (
          <span className="faint hover-hint">Hover a line to comment</span>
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
          viewed={isViewed(f)}
          onOpen={onOpen}
          onViewed={(viewed) => {
            setViewed(f, viewed)
            if (viewed) setToggled({ ...toggled, [f.path]: false })
          }}
        />
      ))}
    </>
  )
}
