import { useEffect } from 'react'
import { Archive, Check, CircleAlert, GitBranch, LoaderCircle, Plus, TriangleAlert, X } from 'lucide-react'
import { displayState, repoName, sessionsOf, statusLabel, statusOrder, type DisplayState } from '../state/derive'
import { useStore } from '../state/ctx'
import { modelLabel, money, NEW_SESSION } from '../state/format'
import type { Workspace, WorkspaceStatus } from '../types'
import { Composer, Transcript } from './Chat'
import { ReviewSidebar } from './ReviewSidebar'

function SetupView({ workspace }: { workspace: Workspace }) {
  const { actions } = useStore()
  const { setup } = workspace
  const failed = workspace.state === 'failed'
  return (
    <div className="canvas">
      <section className="card setup-card" aria-labelledby="setup-h">
        <h2 id="setup-h" style={{ fontSize: 16, fontWeight: 600 }}>
          {failed ? 'Setup failed' : 'Creating workspace'}
        </h2>
        <p className="muted" style={{ marginTop: 4 }}>
          {failed
            ? `${setup.failedStep ?? 'A step'} did not finish. Claude has not started.`
            : `Preparing ${workspace.branch} from ${workspace.baseBranch}.`}
        </p>
        <ol className="setup-steps">
          {setup.steps.map((step, i) => {
            const done = i < setup.done
            const current = i === setup.done
            return (
              <li key={step} data-s={done ? 'done' : current ? 'current' : 'todo'}>
                {done ? (
                  <Check size={16} className="icon" stroke="var(--positive)" aria-label="Done" role="img" />
                ) : current && failed ? (
                  <TriangleAlert size={16} className="icon" stroke="var(--negative)" aria-label="Failed" role="img" />
                ) : current ? (
                  <LoaderCircle size={16} className="icon spin" aria-label="In progress" role="img" />
                ) : (
                  <span style={{ width: 16 }} />
                )}
                {step}
              </li>
            )
          })}
        </ol>
        {failed && setup.failureReason && <div className="setup-error">{setup.failureReason}</div>}
        {failed && (
          <div style={{ display: 'flex', gap: 8, marginTop: 16 }}>
            <button className="btn btn--primary" onClick={() => actions.retrySetup(workspace.id)}>
              Retry setup
            </button>
          </div>
        )}
      </section>
    </div>
  )
}

const stateText: Partial<Record<DisplayState, string>> = {
  running: 'Working',
  waiting: 'Waiting for you',
  error: 'Agent error',
  failed: 'Setup failed',
  creating: 'Creating',
}

export function WorkspaceView({ workspace }: { workspace: Workspace }) {
  const { state, actions } = useStore()
  const ds = displayState(workspace, state.sessions)
  const list = sessionsOf(workspace.id, state.sessions)
  const session = list.find((s) => s.id === state.activeSession[workspace.id]) ?? list.at(-1)
  const ready = workspace.state === 'ready'
  const empty = !!session && !!state.history[session.id] && !state.events[session.id]?.length

  const sessionId = session?.id
  const { connection } = state
  // `connection` nas dependências: um histórico que falhou com o daemon fora é buscado de novo.
  useEffect(() => {
    if (sessionId) actions.loadHistory(sessionId)
  }, [sessionId, connection, actions])

  const tone = ds === 'waiting' ? 'warning' : ds === 'failed' || ds === 'error' ? 'negative' : undefined

  return (
    <div className="ws" data-ready={ready} data-pane={state.pane}>
      <div className="ws-main">
        <header className="ws-head">
          <div className="ws-head-top">
            <div style={{ minWidth: 0 }}>
              <h1 className="title">{workspace.name}</h1>
              <div className="ws-meta">
                <span>{repoName(state.repositories, workspace.repositoryId)}</span>
                <span className="branch" title={workspace.path}>
                  <GitBranch size={14} className="icon" style={{ verticalAlign: -2, marginRight: 6 }} aria-hidden="true" />
                  {workspace.branch} → {workspace.baseBranch}
                </span>
                {stateText[ds] && (
                  <span className="pill" data-tone={tone}>
                    {stateText[ds]}
                  </span>
                )}
              </div>
            </div>
            <div className="ws-head-actions">
              <label>
                <span className="sr-only">Workspace status</span>
                <select
                  className="status-select"
                  value={workspace.status}
                  onChange={(e) => actions.setStatus(workspace.id, e.target.value as WorkspaceStatus)}
                >
                  {statusOrder.map((s) => (
                    <option key={s} value={s}>
                      {statusLabel[s]}
                    </option>
                  ))}
                </select>
              </label>
              <button
                className="icon-btn"
                aria-label="Archive workspace"
                title="Archive workspace"
                disabled={workspace.state === 'creating'}
                onClick={() => actions.openDialog({ type: 'archive', workspaceId: workspace.id })}
              >
                <Archive size={16} className="icon" aria-hidden="true" />
              </button>
            </div>
          </div>
          {ready && (
            <div className="tabs pane-switch" role="tablist" aria-label="Panels" style={{ marginTop: 8 }}>
              {(['chat', 'review'] as const).map((p) => (
                <button key={p} role="tab" className="tab" aria-selected={state.pane === p} onClick={() => actions.setPane(p)}>
                  {p === 'chat' ? 'Chat' : 'Changes & files'}
                </button>
              ))}
            </div>
          )}
        </header>

        {!ready ? (
          <SetupView workspace={workspace} />
        ) : (
          <section className="chat-pane" aria-label="Chat">
            <div className="session-bar">
              <div className="tabs" role="tablist" aria-label="Sessions">
                {list.map((s) => (
                  <span key={s.id} className="tab-wrap">
                    <button
                      role="tab"
                      className="tab"
                      aria-selected={session?.id === s.id}
                      onClick={() => actions.selectSession(workspace.id, s.id)}
                    >
                      {s.state === 'waiting_for_user' && (
                        <CircleAlert size={14} className="icon" stroke="var(--warning)" aria-label="Waiting for you" role="img" />
                      )}
                      {s.state === 'running' && <LoaderCircle size={14} className="icon spin" aria-label="Working" role="img" />}
                      {s.title ?? NEW_SESSION}
                    </button>
                    <button
                      className="tab-close"
                      aria-label={`Delete session ${s.title ?? NEW_SESSION}`}
                      title="Delete session"
                      onClick={() => actions.askDeleteSession(s.id)}
                    >
                      <X size={12} className="icon" aria-hidden="true" />
                    </button>
                  </span>
                ))}
                {!list.length && (
                  <span className="tab" aria-selected="true">
                    {NEW_SESSION}
                  </span>
                )}
              </div>
              <button
                className="icon-btn session-add"
                aria-label="New session"
                title="New session"
                disabled={!session || empty}
                onClick={() => actions.newSession(workspace.id)}
              >
                <Plus size={16} className="icon" aria-hidden="true" />
              </button>
              {session && (
                <div className="meta" aria-label="Session usage">
                  <span>{modelLabel(session.model)}</span>
                  <span>{money(session.costUsd)}</span>
                </div>
              )}
            </div>
            <Transcript key={session?.id ?? 'new'} session={session} workspace={workspace} />
            <Composer key={`c-${workspace.id}`} workspaceId={workspace.id} session={session} />
          </section>
        )}
      </div>
      {ready && <ReviewSidebar key={workspace.id} workspace={workspace} session={session} />}
    </div>
  )
}
