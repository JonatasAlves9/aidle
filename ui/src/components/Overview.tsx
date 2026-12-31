// SPDX-License-Identifier: AGPL-3.0-or-later
import { workspaceLabel } from '../api/workspaceLabel'
import { useEffect, useState } from 'react'
import { Plus } from 'lucide-react'
import { permissionItem, relative, summarize } from '../state/chat'
import { displayState, needsYou, repoName, sessionsOf, totalCost } from '../state/derive'
import { useStore } from '../state/ctx'
import { duration, money, NEW_SESSION, plural } from '../state/format'
import type { Workspace } from '../types'

/** Relógio de baixa frequência para os "esperando há X min". */
function useNow() {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000)
    return () => window.clearInterval(timer)
  }, [])
  return now
}

export function Overview() {
  const { state, actions } = useStore()
  const { workspaces, sessions, repositories } = state
  const now = useNow()
  const open = (w: Workspace) => actions.go({ name: 'workspace', id: w.id })

  if (!repositories.length)
    return (
      <div className="canvas">
        <div className="title-row">
          <div>
            <h1 className="title">Overview</h1>
            <p className="subline">Add a repository to start running agents in their own worktrees.</p>
          </div>
          <button className="btn btn--primary" onClick={() => actions.openDialog({ type: 'repository' })}>
            <Plus size={16} className="icon" aria-hidden="true" />
            Add repository
          </button>
        </div>
      </div>
    )

  const needs = needsYou(workspaces, sessions, state.conductor)
  // A conversa do conductor não conta: o workspace dele não está na lista.
  const all = Object.values(sessions).filter((s) => workspaces.some((w) => w.id === s.workspaceId))
  const busy = all.filter((s) => s.state === 'running' || s.state === 'waiting_for_user')
  // A conversa do conductor não aparece em "Agents at work" (não tem workspace na lista), mas se
  // ela espera por você isso conta em "Waiting on you", como o item em "Needs you".
  const conductorWaiting = state.conductor && sessions[state.conductor.sessionId]?.state === 'waiting_for_user' ? 1 : 0
  const inReview = workspaces.filter((w) => w.status === 'review')

  const costByWorkspace = workspaces
    .map((w) => ({ w, usd: totalCost(sessionsOf(w.id, sessions)) }))
    .filter((x) => x.usd > 0)
    .sort((a, b) => b.usd - a.usd)
  const maxCost = costByWorkspace[0]?.usd ?? 1

  return (
    <div className="canvas">
      <div className="title-row">
        <div>
          <h1 className="title">Overview</h1>
          <p className="subline">
            {needs.length === 0
              ? 'Nothing needs you right now.'
              : `${plural(needs.length, 'thing')} ${needs.length === 1 ? 'needs' : 'need'} you.`}
          </p>
        </div>
        <button className="btn btn--primary" onClick={() => actions.openDialog({ type: 'workspace' })}>
          <Plus size={16} className="icon" aria-hidden="true" />
          New workspace
        </button>
      </div>

      <section className="card kpis" aria-label="Summary">
        <div className="kpi">
          <div className="label">Running</div>
          <div className="value">{busy.filter((s) => s.state === 'running').length}</div>
        </div>
        <div className="kpi">
          <div className="label">Waiting on you</div>
          <div className="value">{busy.filter((s) => s.state === 'waiting_for_user').length + conductorWaiting}</div>
        </div>
        <div className="kpi">
          <div className="label">In review</div>
          <div className="value">{inReview.length}</div>
        </div>
        <div className="kpi">
          <div className="label">Cost, open workspaces</div>
          <div className="value">
            {money(totalCost(all))}
            <span className="unit">USD</span>
          </div>
        </div>
      </section>

      <div className="overview-grid">
        <section className="card" aria-labelledby="needs-h">
          <div className="card-head">
            <h2 id="needs-h">Needs you</h2>
            <span className="stat">{needs.length}</span>
          </div>
          {needs.length === 0 && <p className="empty-line">All clear. New requests show up here.</p>}
          {needs.map((n) => {
            const asking = n.kind === 'permission' ? n.conductor : undefined
            const title = (tone: string, label: string) => (
              <div className="need-title">
                <span className="name">{asking ?? workspaceLabel(n.workspace)}</span>
                {!asking && <span className="repo">{repoName(repositories, n.workspace.repositoryId)}</span>}
                <span className="pill" data-tone={tone}>
                  {label}
                </span>
              </div>
            )
            if (n.kind === 'setup')
              return (
                <div className="need-row" key={n.workspace.id}>
                  <div style={{ minWidth: 0 }}>
                    {title('negative', 'Setup failed')}
                    <p className="need-desc">{n.workspace.setup.failureReason}</p>
                  </div>
                  <div className="need-actions">
                    <button className="btn btn--sm btn--primary" onClick={() => actions.retrySetup(n.workspace.id)}>
                      Retry setup
                    </button>
                    <button className="btn btn--sm btn--text" onClick={() => open(n.workspace)}>
                      Open
                    </button>
                  </div>
                </div>
              )
            const request = permissionItem(n.request)
            // Planos e perguntas se decidem lendo a conversa; comandos dão para decidir daqui.
            const inline = request.tool !== 'ExitPlanMode' && request.tool !== 'AskUserQuestion'
            const waited = Math.max(0, Math.floor((now - n.request.createdAt) / 60_000))
            return (
              <div className="need-row" key={n.request.id}>
                <div style={{ minWidth: 0 }}>
                  {title('warning', `Waiting ${duration(waited)}`)}
                  <p className="need-desc">
                    {inline ? (
                      <>
                        {request.tool} <code>{relative(summarize(request.input), n.workspace.path)}</code>
                      </>
                    ) : request.tool === 'ExitPlanMode' ? (
                      'Has a plan for you to review'
                    ) : (
                      'Has a question for you'
                    )}
                  </p>
                </div>
                <div className="need-actions">
                  {inline && (
                    <>
                      <button
                        className="btn btn--sm"
                        onClick={() => void actions.respond(n.session.id, request.requestId, { decision: 'deny' })}
                      >
                        Deny
                      </button>
                      <button
                        className="btn btn--sm btn--primary"
                        onClick={() => void actions.respond(n.session.id, request.requestId, { decision: 'allow' })}
                      >
                        Allow
                      </button>
                    </>
                  )}
                  <button
                    className="btn btn--sm btn--text"
                    onClick={() => {
                      if (asking) return actions.go({ name: 'conductor' })
                      actions.selectSession(n.workspace.id, n.session.id)
                      open(n.workspace)
                    }}
                  >
                    Open
                  </button>
                </div>
              </div>
            )
          })}
        </section>

        <section className="card" aria-labelledby="runs-h">
          <div className="card-head">
            <h2 id="runs-h">Agents at work</h2>
            <span className="stat">{busy.length}</span>
          </div>
          {busy.length === 0 && <p className="empty-line">No agent is working.</p>}
          {busy.map((s) => {
            const w = workspaces.find((x) => x.id === s.workspaceId)
            if (!w) return null
            return (
              <button
                key={s.id}
                className="review-row"
                onClick={() => {
                  actions.selectSession(w.id, s.id)
                  open(w)
                }}
              >
                <div style={{ minWidth: 0 }}>
                  <div className="need-title">
                    <span className="name">{workspaceLabel(w)}</span>
                    <span className="repo">{repoName(repositories, w.repositoryId)}</span>
                  </div>
                  <div className="sub">
                    <span>{s.title ?? NEW_SESSION}</span>
                  </div>
                </div>
                <span className="pill" data-tone={s.state === 'running' ? undefined : 'warning'}>
                  {s.state === 'running' ? 'Working' : 'Waiting for you'}
                </span>
              </button>
            )
          })}
        </section>
      </div>

      <div className="overview-grid">
        <section className="card" aria-labelledby="review-h">
          <div className="card-head">
            <h2 id="review-h">Ready for review</h2>
            <span className="stat">{inReview.length}</span>
          </div>
          {inReview.length === 0 && <p className="empty-line">Nothing is waiting for review.</p>}
          {inReview.map((w) => (
            <button key={w.id} className="review-row" data-state={displayState(w, sessions)} onClick={() => open(w)}>
              <div style={{ minWidth: 0 }}>
                <div className="need-title">
                  <span className="name">{workspaceLabel(w)}</span>
                  <span className="repo">{repoName(repositories, w.repositoryId)}</span>
                </div>
                <div className="sub">
                  <span>{w.branch}</span>
                </div>
              </div>
            </button>
          ))}
        </section>

        <section className="card" aria-labelledby="cost-h">
          <div className="card-head">
            <h2 id="cost-h">Cost by workspace</h2>
          </div>
          {costByWorkspace.length === 0 && <p className="empty-line">No agent has run yet.</p>}
          <ul className="costs">
            {costByWorkspace.map(({ w, usd }, i) => (
              <li key={w.id}>
                <span className="cost-name">
                  {workspaceLabel(w)}
                  <small>{repoName(repositories, w.repositoryId)}</small>
                </span>
                <span className="stat" style={{ color: 'var(--text)' }}>
                  {money(usd)}
                </span>
                <span className="cost-bar" data-top={i === 0}>
                  <i style={{ width: `${(usd / maxCost) * 100}%` }} />
                </span>
              </li>
            ))}
          </ul>
        </section>
      </div>
    </div>
  )
}
