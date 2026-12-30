// SPDX-License-Identifier: AGPL-3.0-or-later
// Painel direito do workspace, no estilo do Conductor: em cima Artifacts / All files / Changes e
// Review, embaixo o dock com Setup / Run / Terminal.
import { useEffect, useState } from 'react'
import { Eye, RefreshCw, Search } from 'lucide-react'
import { worktree } from '../api/client'
import { useStore } from '../state/ctx'
import { sessionsOf } from '../state/derive'
import { useLoad, useWorktreeVersion } from '../state/useWorktree'
import type { Session, Workspace } from '../types'
import { ChangesPanel } from './ChangesPanel'
import { Dock } from './Dock'
import { ArtifactsPanel } from './ArtifactsPanel'
import { FilesPanel } from './FilesPanel'
import { Resizer } from './Resizer'
import { REVIEW as REVIEW_WIDTH } from '../state/panelWidth'
import { PrBar } from './PrBar'
import { TitleBar } from './TitleBar'

type Tab = 'artifacts' | 'files' | 'changes'

const REVIEW =
  'Review the changes in this workspace against the base branch. Look for bugs, missing tests and risky edge cases, and list them by severity.'

export function ReviewSidebar({ workspace, session }: { workspace: Workspace; session: Session | undefined }) {
  const { state, actions } = useStore()
  const [tab, setTab] = useState<Tab>('changes')
  const [searching, setSearching] = useState(false)
  const [query, setQuery] = useState('')
  const [version, refresh, asked] = useWorktreeVersion(workspace.id)
  const changes = useLoad(workspace.id, version, () => worktree.changes(workspace.id))
  const artifacts = useLoad(workspace.id, version, () => worktree.artifacts(workspace.id))
  const files = changes.data ?? []

  // O GitHub é consultado menos que o disco: ao fim de um turno, ao voltar para a janela e, com
  // um PR aberto, de tempos em tempos (checks e merge acontecem lá fora).
  const turns = sessionsOf(workspace.id, state.sessions)
    .map((s) => s.state)
    .join()
  const pr = state.pulls[workspace.id]?.pr
  useEffect(() => actions.refreshPull(workspace.id), [actions, workspace.id, workspace.branch, turns, asked, state.connection])
  const waiting = pr?.state === 'open'
  useEffect(() => {
    if (!waiting) return
    const timer = window.setInterval(() => {
      if (!document.hidden) actions.refreshPull(workspace.id)
    }, 30_000)
    return () => window.clearInterval(timer)
  }, [actions, workspace.id, waiting])

  const busy = sessionsOf(workspace.id, state.sessions).some(
    (s) => s.id === session?.id && (s.state === 'running' || s.state === 'waiting_for_user'),
  )
  const tell = async (text: string) => {
    actions.showChat(workspace.id)
    return actions.send(workspace.id, session?.id, text)
  }
  const sendComments = () => {
    const pending = state.comments.filter((c) => c.workspaceId === workspace.id)
    const text = `Review comments on the diff:\n${pending.map((c) => `- ${c.path}:${c.line} — ${c.body}`).join('\n')}`
    void tell(text).then((sent) => sent && pending.forEach((c) => actions.removeComment(c.id)))
  }
  const openFile = (path: string, keep?: boolean) => actions.openFile(workspace.id, path, keep)

  const tabs: { id: Tab; label: string; count?: number }[] = [
    { id: 'artifacts', label: 'Artifacts', count: artifacts.data?.length || undefined },
    { id: 'files', label: 'All files' },
    { id: 'changes', label: 'Changes', count: files.length },
  ]

  return (
    <aside className="right-pane" aria-label="Workspace files and changes">
      <TitleBar className="rp-title">
        <PrBar workspace={workspace} />
      </TitleBar>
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
              workspaceId={workspace.id}
              artifacts={artifacts.data ?? []}
              changes={files}
              onOpen={openFile}
              onOpenChanges={() => setTab('changes')}
              pr={pr ?? null}
              onOpenPr={() => actions.showPr(workspace.id)}
            />
          )}
          {tab === 'files' && (
            <FilesPanel workspaceId={workspace.id} version={version} changes={files} query={query} onOpen={openFile} />
          )}
          {tab === 'changes' && !changes.data && !changes.error && <div className="empty-block">Loading changes…</div>}
          {tab === 'changes' && changes.data && (
            <ChangesPanel
              workspace={workspace}
              changes={changes.data}
              version={version}
              query={query}
              onSendComments={sendComments}
              onOpen={openFile}
            />
          )}
        </div>
      </section>
      <Dock workspace={workspace} />
      <Resizer panel={REVIEW_WIDTH} label="Resize side panel" />
    </aside>
  )
}
