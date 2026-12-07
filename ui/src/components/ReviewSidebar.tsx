// Painel direito do workspace, no estilo do Conductor: Artifacts / All files / Changes e Review.
import { useState } from 'react'
import { Eye, RefreshCw, Search } from 'lucide-react'
import { worktree } from '../api/client'
import { useStore } from '../state/ctx'
import { sessionsOf } from '../state/derive'
import { useLoad, useWorktreeVersion } from '../state/useWorktree'
import type { Session, Workspace } from '../types'
import { ChangesPanel } from './ChangesPanel'
import { FilePreview } from './FilePreview'
import { ArtifactsPanel, FilesPanel } from './FilesPanel'

type Tab = 'artifacts' | 'files' | 'changes'

const REVIEW =
  'Review the changes in this workspace against the base branch. Look for bugs, missing tests and risky edge cases, and list them by severity.'

export function ReviewSidebar({ workspace, session }: { workspace: Workspace; session: Session | undefined }) {
  const { state, actions } = useStore()
  const [tab, setTab] = useState<Tab>('changes')
  const [searching, setSearching] = useState(false)
  const [query, setQuery] = useState('')
  const [preview, setPreview] = useState<string | null>(null)
  const [focus, setFocus] = useState<string | null>(null)
  const [version, refresh] = useWorktreeVersion(workspace.id)
  const changes = useLoad(workspace.id, version, () => worktree.changes(workspace.id))
  const artifacts = useLoad(workspace.id, version, () => worktree.artifacts(workspace.id))
  const files = changes.data ?? []

  const busy = sessionsOf(workspace.id, state.sessions).some(
    (s) => s.id === session?.id && (s.state === 'running' || s.state === 'waiting_for_user'),
  )
  const tell = async (text: string) => {
    actions.setPane('chat')
    return actions.send(workspace.id, session?.id, text)
  }
  const sendComments = () => {
    const pending = state.comments.filter((c) => c.workspaceId === workspace.id)
    const text = `Review comments on the diff:\n${pending.map((c) => `- ${c.path}:${c.line} — ${c.body}`).join('\n')}`
    void tell(text).then((sent) => sent && pending.forEach((c) => actions.removeComment(c.id)))
  }
  const openFile = (path: string) => {
    if (files.some((c) => c.path === path)) {
      setFocus(path)
      setTab('changes')
    } else setPreview(path)
  }

  const tabs: { id: Tab; label: string; count?: number }[] = [
    { id: 'artifacts', label: 'Artifacts', count: artifacts.data?.length || undefined },
    { id: 'files', label: 'All files' },
    { id: 'changes', label: 'Changes', count: files.length },
  ]

  return (
    <aside className="right-pane" aria-label="Workspace files and changes">
      <section className="upper">
        <div className="upper-tabs">
          <div className="tabs" role="tablist" aria-label="Workspace views">
            {tabs.map((t) => (
              <button key={t.id} role="tab" className="tab" aria-selected={tab === t.id} onClick={() => setTab(t.id)}>
                {t.label}
                {t.count !== undefined && <span className="count">{t.count}</span>}
              </button>
            ))}
          </div>
          <div className="upper-actions">
            <button className="btn btn--sm btn--text review" disabled={!files.length || busy} onClick={() => void tell(REVIEW)}>
              <Eye size={14} className="icon" aria-hidden="true" />
              Review
            </button>
            <button className="icon-btn" aria-label="Refresh" title="Refresh" onClick={refresh}>
              <RefreshCw size={16} className="icon" aria-hidden="true" />
            </button>
            <button
              className="icon-btn"
              aria-label="Filter files"
              aria-pressed={searching}
              onClick={() => {
                setSearching(!searching)
                if (searching) setQuery('')
              }}
            >
              <Search size={16} className="icon" aria-hidden="true" />
            </button>
          </div>
        </div>

        {searching && (
          <div className="filter-row">
            <label>
              <span className="sr-only">Filter files</span>
              <input autoFocus value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Filter files by path…" spellCheck={false} />
            </label>
          </div>
        )}

        <div className="upper-body">
          {changes.error && <div className="empty-block">{changes.error}</div>}
          {tab === 'artifacts' && (
            <ArtifactsPanel
              artifacts={artifacts.data ?? []}
              changes={files}
              onOpen={setPreview}
              onOpenChanges={() => setTab('changes')}
            />
          )}
          {tab === 'files' && (
            <FilesPanel workspaceId={workspace.id} version={version} changes={files} query={query} onOpen={openFile} />
          )}
          {tab === 'changes' && changes.data && (
            <ChangesPanel
              key={focus}
              workspace={workspace}
              changes={changes.data}
              version={version}
              query={query}
              focus={focus}
              onSendComments={sendComments}
            />
          )}
        </div>
      </section>
      {preview && <FilePreview workspaceId={workspace.id} path={preview} onClose={() => setPreview(null)} />}
    </aside>
  )
}
