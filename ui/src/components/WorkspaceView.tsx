import { Check, CircleAlert, GitBranch, GitPullRequest, LoaderCircle, TriangleAlert } from 'lucide-react'
import { diffs } from '../mock/data'
import { displayState, money, repoName, statusLabel, statusOrder } from '../state/derive'
import { useStore } from '../state/ctx'
import type { Pane } from '../state/store'
import type { Workspace, WorkspaceStatus } from '../types'
import { Composer, Transcript } from './Chat'
import { ChangesPanel, TerminalPanel } from './RightPanel'

function SetupView({ workspace }: { workspace: Workspace }) {
  const { actions } = useStore()
  const setup = workspace.setup
  const failed = workspace.life === 'failed'
  return (
    <div className="canvas">
      <section className="card setup-card" aria-labelledby="setup-h">
        <h2 id="setup-h" style={{ fontSize: 16, fontWeight: 600 }}>
          {failed ? 'Setup failed' : 'Creating workspace'}
        </h2>
        <p className="muted" style={{ marginTop: 4 }}>
          {failed
            ? 'The worktree exists, but the setup script did not finish. Claude has not started.'
            : `Preparing ${workspace.branch} from ${workspace.base}.`}
        </p>
        <ol className="setup-steps">
          {setup?.steps.map((step, i) => {
            const done = i < (setup?.done ?? 0)
            const current = i === (setup?.done ?? 0)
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
        {failed && setup?.error && <div className="setup-error">{setup.error}</div>}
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

export function WorkspaceView({ workspace }: { workspace: Workspace }) {
  const { state, actions } = useStore()
  const { sessions, activeSession, pane } = state
  const ds = displayState(workspace, sessions)

  const sessionList = workspace.sessionIds.map((id) => sessions[id]).filter(Boolean)
  const session = sessions[activeSession[workspace.id] ?? ''] ?? sessionList[0]
  const changes = (diffs[workspace.id] ?? []).length
  const rightTab: Exclude<Pane, 'chat'> = pane === 'terminal' ? 'terminal' : 'changes'
  const ready = workspace.life === 'ready'

  const stateTone = ds === 'waiting' ? 'warning' : ds === 'failed' ? 'negative' : undefined
  const stateText =
    ds === 'running' ? 'Working' : ds === 'waiting' ? 'Waiting for you' : ds === 'failed' ? 'Setup failed' : ds === 'creating' ? 'Creating' : ''

  return (
    <div className="ws" data-pane={pane}>
      <header className="ws-head">
        <div className="ws-head-top">
          <div style={{ minWidth: 0 }}>
            <h1 className="title">{workspace.name}</h1>
            <div className="ws-meta">
              <span>{repoName(workspace.repoId)}</span>
              <span className="branch">
                <GitBranch size={14} className="icon" style={{ verticalAlign: -2, marginRight: 6 }} aria-hidden="true" />
                {workspace.branch} → {workspace.base}
              </span>
              {stateText && (
                <span className="pill" data-tone={stateTone}>
                  {stateText}
                </span>
              )}
              {workspace.pr && (
                <span className="pill" data-tone={workspace.pr.state === 'merged' ? 'positive' : 'neutral'}>
                  PR #{workspace.pr.number} {workspace.pr.state}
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
            {ready && !workspace.pr && changes > 0 && (
              <button className="btn btn--primary" onClick={() => actions.createPr(workspace.id)}>
                <GitPullRequest size={16} className="icon" aria-hidden="true" />
                Create PR
              </button>
            )}
          </div>
        </div>

        {ready && (
          <div className="tabs pane-switch" role="tablist" aria-label="Panels" style={{ marginTop: 8 }}>
            {(['chat', 'changes', 'terminal'] as const).map((p) => (
              <button key={p} role="tab" className="tab" aria-selected={pane === p} onClick={() => actions.setPane(p)}>
                {p === 'chat' ? 'Chat' : p === 'changes' ? 'Changes' : 'Terminal'}
              </button>
            ))}
          </div>
        )}
      </header>

      {!ready ? (
        <SetupView workspace={workspace} />
      ) : (
        <div className="ws-body">
          <section className="chat-pane" aria-label="Chat">
            <div className="session-bar">
              <div className="tabs" role="tablist" aria-label="Sessions">
                {sessionList.map((s) => (
                  <button
                    key={s.id}
                    role="tab"
                    className="tab"
                    aria-selected={session?.id === s.id}
                    onClick={() => actions.selectSession(workspace.id, s.id)}
                  >
                    {s.state === 'waiting' && (
                      <CircleAlert size={14} className="icon" stroke="var(--warning)" aria-label="Waiting for you" role="img" />
                    )}
                    {s.title}
                  </button>
                ))}
                {!sessionList.length && (
                  <span className="tab" aria-selected="true">
                    New session
                  </span>
                )}
              </div>
              {session && (
                <div className="meta" aria-label="Session usage">
                  <span>{session.model}</span>
                  <span>{money(session.costUsd)}</span>
                </div>
              )}
            </div>
            <Transcript session={session} workspaceId={workspace.id} />
            <Composer workspaceId={workspace.id} session={session} />
          </section>

          <section className="right-pane" aria-label="Review">
            <div className="right-head">
              <div className="tabs" role="tablist" aria-label="Review panels">
                <button role="tab" className="tab" aria-selected={rightTab === 'changes'} onClick={() => actions.setPane('changes')}>
                  Changes
                  <span className="count">{changes}</span>
                </button>
                <button role="tab" className="tab" aria-selected={rightTab === 'terminal'} onClick={() => actions.setPane('terminal')}>
                  Terminal
                </button>
              </div>
            </div>
            <div className="right-body">
              {rightTab === 'changes' ? (
                <ChangesPanel workspace={workspace} />
              ) : (
                <TerminalPanel key={workspace.id} workspace={workspace} />
              )}
            </div>
          </section>
        </div>
      )}
    </div>
  )
}
