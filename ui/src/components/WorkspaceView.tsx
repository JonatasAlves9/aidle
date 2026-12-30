// SPDX-License-Identifier: AGPL-3.0-or-later
import { workspaceLabel } from '../api/workspaceLabel'
import { useEffect } from 'react'
import {
  Archive,
  Check,
  CircleAlert,
  GitBranch,
  GitPullRequest,
  LoaderCircle,
  PanelRight,
  Plus,
  TriangleAlert,
  X,
} from 'lucide-react'
import { displayState, repoName, sessionsOf, statusLabel, statusOrder, type DisplayState } from '../state/derive'
import { useStore } from '../state/ctx'
import { PR_TAB } from '../state/store'
import { NEW_SESSION } from '../state/format'
import { shortcut } from '../state/platform'
import type { Workspace, WorkspaceStatus } from '../types'
import { Transcript } from './Chat'
import { Composer } from './Composer'
import { FileIcon } from './FileIcon'
import { FileView } from './FileView'
import { OpenInEditor } from './OpenInEditor'
import { PrView } from './PrView'
import { needsApproval, useRepoConfig } from '../state/repoConfig'
import { ApproveConfig } from './RepoConfig'
import { ReviewSidebar } from './ReviewSidebar'
import { NavControls, TitleBar } from './TitleBar'
import { UsageBar } from './UsageBar'

function SetupView({ workspace }: { workspace: Workspace }) {
  const { actions } = useStore()
  const { setup } = workspace
  const failed = workspace.state === 'failed'
  const { config, error, trust } = useRepoConfig(workspace.id, workspace.state)
  const approval = failed && needsApproval(config) ? config : null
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
        {approval && (
          <ApproveConfig
            file={approval.file}
            label="Approve and retry"
            onApprove={() => trust(approval.file, () => actions.retrySetup(workspace.id))}
          />
        )}
        {error && <p className="form-error">{error}</p>}
        {failed && !approval && (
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

  const tabs = state.files[workspace.id]
  const file = tabs?.active ?? null
  const sessionId = session?.id
  // A aba escolhida fica visível mesmo quando há muitas.
  useEffect(() => {
    document.querySelector('.session-bar [aria-selected="true"]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [file, sessionId, workspace.id])
  const { connection } = state
  // `connection` nas dependências: um histórico que falhou com o daemon fora é buscado de novo.
  useEffect(() => {
    if (sessionId) actions.loadHistory(sessionId)
  }, [sessionId, connection, actions])

  const tone = ds === 'waiting' ? 'warning' : ds === 'failed' || ds === 'error' ? 'negative' : undefined

  return (
    <div className="ws" data-ready={ready} data-pane={state.pane} data-right={state.panels.right}>
      <div className="ws-main">
        <header className="ws-head">
          <TitleBar>
            {!state.panels.left && <NavControls />}
            <h1 className="ws-title" title={workspace.name}>
              {workspaceLabel(workspace)}
            </h1>
            <span className="ws-meta">
              {repoName(state.repositories, workspace.repositoryId)}
              <span className="branch" title={workspace.path}>
                <GitBranch size={14} className="icon" aria-hidden="true" />
                <span>
                  {workspace.branch} → {workspace.baseBranch}
                </span>
              </span>
            </span>
            {stateText[ds] && (
              <span className="pill" data-tone={tone}>
                {stateText[ds]}
              </span>
            )}
            <div className="ws-head-actions">
              {ready && <OpenInEditor workspaceId={workspace.id} />}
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
                className="bar-btn"
                aria-label="Archive workspace"
                title="Archive workspace"
                disabled={workspace.state === 'creating'}
                onClick={() => actions.openDialog({ type: 'archive', workspaceId: workspace.id })}
              >
                <Archive size={16} className="icon" aria-hidden="true" />
              </button>
              {ready && (
                <button
                  className="bar-btn panel-right-btn"
                  aria-label={state.panels.right ? 'Hide right panel' : 'Show right panel'}
                  aria-pressed={state.panels.right}
                  title={`${state.panels.right ? 'Hide' : 'Show'} right panel (${shortcut('B', true)})`}
                  onClick={() => actions.togglePanel('right')}
                >
                  <PanelRight size={16} className="icon" aria-hidden="true" />
                </button>
              )}
            </div>
          </TitleBar>
          {ready && (
            <div className="tabs pane-switch" role="tablist" aria-label="Panels">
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
                      aria-selected={!file && session?.id === s.id}
                      onClick={() => actions.selectSession(workspace.id, s.id)}
                    >
                      {s.state === 'waiting_for_user' && (
                        <CircleAlert size={14} className="icon" stroke="var(--warning)" aria-label="Waiting for you" role="img" />
                      )}
                      {s.state === 'running' && <LoaderCircle size={14} className="icon spin" aria-label="Working" role="img" />}
                      <span className="tab-title" title={s.title ?? undefined}>
                        {s.title ?? NEW_SESSION}
                      </span>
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
                  <button role="tab" className="tab" aria-selected={!file} onClick={() => actions.showChat(workspace.id)}>
                    {NEW_SESSION}
                  </button>
                )}
                {workspace.pullRequest && (
                  <button
                    role="tab"
                    className="tab"
                    aria-selected={file === PR_TAB}
                    onClick={() => actions.showPr(workspace.id)}
                  >
                    <GitPullRequest size={14} className="icon" aria-hidden="true" />
                    PR #{workspace.pullRequest.number}
                  </button>
                )}
                {tabs?.open.map((path) => (
                  <span key={path} className="tab-wrap">
                    <button
                      role="tab"
                      className="tab"
                      aria-selected={file === path}
                      title={tabs.preview === path ? `${path} (preview: double-click to keep)` : path}
                      data-preview={tabs.preview === path || undefined}
                      onClick={() => actions.openFile(workspace.id, path)}
                      onDoubleClick={() => actions.openFile(workspace.id, path, true)}
                    >
                      <FileIcon path={path} />
                      <span className="tab-title">{path.split('/').pop()}</span>
                    </button>
                    <button
                      className="tab-close"
                      aria-label={`Close ${path}`}
                      title="Close"
                      onClick={() => actions.closeFile(workspace.id, path)}
                    >
                      <X size={12} className="icon" aria-hidden="true" />
                    </button>
                  </span>
                ))}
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
            </div>
            {file === PR_TAB && <PrView workspace={workspace} />}
            {file && file !== PR_TAB && <FileView key={file} workspaceId={workspace.id} path={file} />}
            {/* Escondido, não desmontado: o rascunho e a rolagem continuam lá. */}
            <div className="chat-body" hidden={!!file}>
              <Transcript key={session?.id ?? 'new'} session={session} workspace={workspace} />
              {state.settings.showUsage && <UsageBar workspaceId={workspace.id} session={session} />}
              <Composer key={`c-${workspace.id}`} workspaceId={workspace.id} session={session} />
            </div>
          </section>
        )}
      </div>
      {ready && <ReviewSidebar key={workspace.id} workspace={workspace} session={session} />}
    </div>
  )
}
