import { Plus } from 'lucide-react'
import { diffs, fileStats, hhmm, lanes, NOW, WINDOW_START } from '../mock/data'
import { money, needsYou, prChecks, repoName } from '../state/derive'
import { useStore } from '../state/ctx'
import { duration, plural } from '../state/format'
import type { Workspace } from '../types'

const TICKS = ['14:00', '14:15']
const toMin = (t: string) => Number(t.slice(0, 2)) * 60 + Number(t.slice(3))
const pct = (min: number) => ((min - WINDOW_START) / (NOW - WINDOW_START)) * 100

export function Overview() {
  const { state, actions } = useStore()
  const { workspaces, sessions } = state
  const open = (w: Workspace) => actions.go({ name: 'workspace', id: w.id })

  const needs = needsYou(workspaces, sessions)
  const permissions = needs.filter((n) => n.kind === 'permission').length
  const failedSetups = needs.filter((n) => n.kind === 'setup').length

  const all = Object.values(sessions)
  const running = all.filter((s) => s.state === 'running').length
  const waiting = all.filter((s) => s.state === 'waiting').length
  const inReview = workspaces.filter((w) => w.status === 'review')
  const merged = workspaces.filter((w) => w.pr?.state === 'merged')
  const costToday = Math.round(all.reduce((sum, s) => sum + s.costUsd, 0) * 100) / 100

  const finding =
    needs.length === 0
      ? 'Nothing needs you right now. Agents are working or idle.'
      : `${plural(needs.length, 'thing')} ${needs.length === 1 ? 'needs' : 'need'} you: ` +
        [
          permissions ? plural(permissions, 'permission request') : '',
          failedSetups ? plural(failedSetups, 'failed setup') : '',
        ]
          .filter(Boolean)
          .join(' and ') +
        '.'

  const laneRows = workspaces.filter((w) => lanes[w.id])

  const costByWorkspace = workspaces
    .map((w) => ({
      w,
      usd: Math.round(w.sessionIds.reduce((sum, id) => sum + (sessions[id]?.costUsd ?? 0), 0) * 100) / 100,
    }))
    .filter((x) => x.usd > 0)
    .sort((a, b) => b.usd - a.usd)
  const maxCost = costByWorkspace[0]?.usd ?? 1

  return (
    <div className="canvas">
      <div className="title-row">
        <div>
          <h1 className="title">Overview</h1>
          <p className="subline">{finding}</p>
        </div>
        <button className="btn btn--primary" onClick={() => actions.openDialog(true)}>
          <Plus size={16} className="icon" aria-hidden="true" />
          New workspace
        </button>
      </div>

      <section className="card kpis" aria-label="Summary">
        <div className="kpi">
          <div className="label">Running</div>
          <div className="value">{running}</div>
        </div>
        <div className="kpi">
          <div className="label">Waiting on you</div>
          <div className="value">{waiting}</div>
        </div>
        <div className="kpi">
          <div className="label">In review</div>
          <div className="value">{inReview.length}</div>
        </div>
        <div className="kpi">
          <div className="label">Cost today</div>
          <div className="value">
            {money(costToday)}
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
          {needs.map((n) =>
            n.kind === 'permission' ? (
              <div className="need-row" key={n.eventId}>
                <div style={{ minWidth: 0 }}>
                  <div className="need-title">
                    <span className="name">{n.workspace.name}</span>
                    <span className="repo">{repoName(n.workspace.repoId)}</span>
                    <span className="pill" data-tone="warning">
                      Waiting {duration(n.waitedMin)}
                    </span>
                  </div>
                  <p className="need-desc">
                    Wants to run <code>{n.command}</code>
                  </p>
                </div>
                <div className="need-actions">
                  <button className="btn btn--sm" onClick={() => actions.respond(n.session.id, n.eventId, 'deny')}>
                    Deny
                  </button>
                  <button
                    className="btn btn--sm btn--primary"
                    onClick={() => actions.respond(n.session.id, n.eventId, 'allow')}
                  >
                    Allow
                  </button>
                  <button className="btn btn--sm btn--text" onClick={() => open(n.workspace)}>
                    Open
                  </button>
                </div>
              </div>
            ) : (
              <div className="need-row" key={n.workspace.id}>
                <div style={{ minWidth: 0 }}>
                  <div className="need-title">
                    <span className="name">{n.workspace.name}</span>
                    <span className="repo">{repoName(n.workspace.repoId)}</span>
                    <span className="pill" data-tone="negative">
                      Setup failed
                    </span>
                  </div>
                  <p className="need-desc">{n.error}</p>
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
            ),
          )}
        </section>

        <section className="card" aria-labelledby="review-h">
          <div className="card-head">
            <h2 id="review-h">Ready for review</h2>
            <span className="stat">{inReview.length}</span>
          </div>
          {inReview.length === 0 && <p className="empty-line">Nothing is waiting for review.</p>}
          {inReview.map((w) => {
            const files = diffs[w.id] ?? []
            const add = files.reduce((s, f) => s + fileStats(f).add, 0)
            const del = files.reduce((s, f) => s + fileStats(f).del, 0)
            const checks = w.pr ? prChecks(w.pr) : undefined
            const tone = checks === 'passing' ? 'positive' : checks === 'failing' ? 'negative' : 'neutral'
            return (
              <button key={w.id} className="review-row" onClick={() => open(w)}>
                <div style={{ minWidth: 0 }}>
                  <div className="need-title">
                    <span className="name">{w.name}</span>
                    <span className="repo">{repoName(w.repoId)}</span>
                  </div>
                  <div className="sub">
                    <span>{w.branch}</span>
                    <span>
                      +{add} −{del}
                    </span>
                  </div>
                </div>
                {w.pr && (
                  <span className="pill" data-tone={tone}>
                    #{w.pr.number} · checks {checks}
                  </span>
                )}
              </button>
            )
          })}
          {merged.length > 0 && <div className="sub-label">Merged today</div>}
          {merged.map((w) => (
            <button key={w.id} className="review-row" onClick={() => open(w)}>
              <div style={{ minWidth: 0 }}>
                <div className="need-title">
                  <span className="name">{w.name}</span>
                  <span className="repo">{repoName(w.repoId)}</span>
                </div>
                <div className="sub">
                  <span>{w.branch}</span>
                </div>
              </div>
              {w.pr && (
                <span className="pill" data-tone="positive">
                  #{w.pr.number} · merged
                </span>
              )}
            </button>
          ))}
        </section>
      </div>

      <div className="overview-grid">
        <section className="card" aria-labelledby="runs-h">
          <div className="card-head">
            <h2 id="runs-h">Parallel runs</h2>
            <div className="legend" aria-label="Legend">
              <span>
                <i data-kind="working" />
                Working
              </span>
              <span>
                <i data-kind="waiting" />
                Waiting on you
              </span>
              <span>
                <i data-kind="idle" />
                Idle
              </span>
            </div>
          </div>
          <div className="lanes">
            <div className="axis" aria-hidden="true">
              {TICKS.map((t) => (
                <span key={t} style={{ left: `${pct(toMin(t))}%` }}>
                  {t}
                </span>
              ))}
              <span className="now" style={{ left: '100%', transform: 'translateX(-100%)' }}>
                {hhmm(NOW)} now
              </span>
            </div>
            {laneRows.map((w) => {
              const segs = lanes[w.id]
              const last = segs[segs.length - 1]
              const end =
                last.kind === 'working'
                  ? 'working'
                  : `${last.kind === 'waiting' ? 'waiting' : 'idle'} ${duration(last.to - last.from)}`
              return (
                <button key={w.id} className="lane" onClick={() => open(w)} aria-label={`${w.name}, ${end}`}>
                  <span className="lane-name">
                    {w.name}
                    <small>{repoName(w.repoId)}</small>
                  </span>
                  <span className="track">
                    {segs.map((s) => (
                      <span
                        key={s.from}
                        className="seg"
                        data-kind={s.kind}
                        style={{ left: `${pct(s.from)}%`, width: `${pct(s.to) - pct(s.from)}%` }}
                      />
                    ))}
                  </span>
                  <span className="lane-end" data-tone={last.kind}>
                    {end}
                  </span>
                </button>
              )
            })}
          </div>
        </section>

        <section className="card" aria-labelledby="cost-h">
          <div className="card-head">
            <h2 id="cost-h">Cost by workspace</h2>
            <span className="stat">today</span>
          </div>
          <ul className="costs">
            {costByWorkspace.map(({ w, usd }, i) => (
              <li key={w.id}>
                <span className="cost-name">
                  {w.name}
                  <small>{repoName(w.repoId)}</small>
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
