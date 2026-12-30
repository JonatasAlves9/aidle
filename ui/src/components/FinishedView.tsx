// SPDX-License-Identifier: AGPL-3.0-or-later
// Atividades finalizadas: a lista por dia e o resumo de uma, que também é a tela de sucesso.
// O worktree e a conversa já saíram; o que aparece aqui são as métricas.
import { useEffect, useMemo, useState } from 'react'
import { ArrowUpRight, CircleCheckBig, Plus } from 'lucide-react'
import { api } from '../api/client'
import type { WorkspaceHistoryDto } from '../api/generated/WorkspaceHistoryDto'
import { useStore } from '../state/ctx'
import { date, duration, message, modelLabel, money, NEW_SESSION, plural, tokens } from '../state/format'
import { finished, merged, totals } from '../state/history'
import { DEFAULT_FILTERS, type Filters, heatmap, inRange, matches, type Metric, byModel, byRepository, series } from '../state/stats'
import { Fireworks } from './Fireworks'
import { BarChart, Breakdown, FinishedSkeleton, Heatmap, Segmented } from './FinishedCharts'

type Entry = WorkspaceHistoryDto

function Outcome({ entry }: { entry: Entry }) {
  return (
    <span className="pill" data-tone={finished(entry) ? 'positive' : undefined}>
      {merged(entry) ? 'Merged' : entry.completed ? 'Done' : 'Archived'}
    </span>
  )
}

function Kpi({ label, value, unit, title }: { label: string; value: string | number; unit?: string; title?: string }) {
  return (
    <div className="kpi" title={title}>
      <div className="label">{label}</div>
      <div className="value">
        {value}
        {unit && <span className="unit">{unit}</span>}
      </div>
    </div>
  )
}

const breakdown = (t: ReturnType<typeof totals>) =>
  `${tokens(t.input)} input · ${tokens(t.output)} output · ${tokens(t.cacheRead)} cache read · ${tokens(t.cacheCreation)} cache write`

/** "35 min", "5 h 10 min", "3 days" */
const span = (ms: number) => {
  const min = Math.max(1, Math.round(ms / 60_000))
  return min < 24 * 60 ? duration(min) : plural(Math.round(min / (24 * 60)), 'day')
}

function Detail({ entry, celebrate }: { entry: Entry; celebrate: boolean }) {
  const { actions } = useStore()
  const t = totals(entry.sessions)
  const done = finished(entry)
  const pulls = entry.pullRequests.filter((p) => p.state === 'merged')

  return (
    <div className="canvas">
      <div className="finish-hero" data-celebrate={celebrate}>
        {celebrate && <Fireworks />}
        {done && (
          <span className="finish-mark">
            <CircleCheckBig size={28} aria-hidden="true" />
          </span>
        )}
        <h1 className="title">
          {entry.name} {done ? 'is finished' : 'was archived'}
        </h1>
        <p className="subline">
          {entry.repositoryName} · {date(entry.finishedAt)}
          {pulls.map((p) => (
            <a key={p.url} href={p.url} target="_blank" rel="noreferrer">
              #{p.number} merged
              <ArrowUpRight size={14} className="icon" aria-hidden="true" />
            </a>
          ))}
        </p>
        <div className="finish-actions">
          <button className="btn" onClick={() => actions.go({ name: 'finished' })}>
            All finished
          </button>
          <button className="btn btn--primary" onClick={() => actions.openDialog({ type: 'workspace' })}>
            <Plus size={16} className="icon" aria-hidden="true" />
            New workspace
          </button>
        </div>
      </div>

      <section className="card kpis" aria-label="Summary">
        <Kpi label="Tokens" value={tokens(t.tokens)} title={breakdown(t)} />
        <Kpi label="Cost" value={money(t.cost)} unit="USD" />
        <Kpi label="Sessions" value={entry.sessions.length} />
        <Kpi label="Open for" value={span(entry.finishedAt - entry.createdAt)} />
      </section>

      <section className="card" aria-labelledby="sessions-h">
        <div className="card-head">
          <h2 id="sessions-h">Sessions</h2>
          {t.tokens > 0 && <span className="stat">{breakdown(t)}</span>}
        </div>
        {entry.sessions.length === 0 && <p className="empty-line">No agent ran here.</p>}
        {entry.sessions.map((s) => {
          const own = totals([s])
          return (
            <div className="history-row" key={s.sessionId}>
              <div style={{ minWidth: 0 }}>
                <div className="need-title">
                  <span className="name">{s.title ?? NEW_SESSION}</span>
                </div>
                <div className="sub">
                  {[date(s.createdAt), modelLabel(s.model), plural(s.turns, 'turn')].join(' · ')}
                </div>
              </div>
              <span className="history-num" title={breakdown(own)}>
                {tokens(own.tokens)} tokens
              </span>
              <span className="history-num">{money(own.cost)}</span>
            </div>
          )
        })}
      </section>
    </div>
  )
}

const RANGES = [
  { value: '7', label: '7 days' },
  { value: '30', label: '30 days' },
  { value: '90', label: '90 days' },
  { value: 'all', label: 'All time' },
] as const

const OUTCOMES = [
  { value: 'all', label: 'All' },
  { value: 'merged', label: 'Merged' },
  { value: 'done', label: 'Done' },
  { value: 'archived', label: 'Archived' },
] as const

const METRICS = [
  { value: 'count', label: 'Workspaces' },
  { value: 'cost', label: 'Cost' },
  { value: 'tokens', label: 'Tokens' },
] as const

function List({ entries }: { entries: Entry[] }) {
  const { actions } = useStore()
  const [filters, setFilters] = useState<Filters>(DEFAULT_FILTERS)
  const [metric, setMetric] = useState<Metric>('count')
  const [now] = useState(() => Date.now())
  const set = (patch: Partial<Filters>) => setFilters((f) => ({ ...f, ...patch }))

  const repositories = useMemo(() => [...new Set(entries.map((e) => e.repositoryName))].sort(), [entries])
  // o mapa de calor tem seu próprio recorte de 26 semanas: só os outros filtros valem nele
  const scoped = useMemo(() => entries.filter((e) => matches(e, filters)), [entries, filters])
  const shown = useMemo(() => scoped.filter((e) => inRange(e, filters.range, now)), [scoped, filters.range, now])
  const all = totals(shown.flatMap((e) => e.sessions))
  const heat = useMemo(() => heatmap(scoped, metric, now), [scoped, metric, now])
  const bars = useMemo(() => series(shown, filters.range, metric, now), [shown, filters.range, metric, now])
  const days = useMemo(() => {
    const map = new Map<string, Entry[]>()
    for (const e of shown) map.set(date(e.finishedAt), [...(map.get(date(e.finishedAt)) ?? []), e])
    return [...map]
  }, [shown])
  const filtered = filters.outcome !== 'all' || filters.repository !== '' || filters.query !== ''

  return (
    <div className="canvas">
      <div className="title-row">
        <div>
          <h1 className="title">Finished</h1>
          <p className="subline">Tokens and cost stay here after the worktree is gone.</p>
        </div>
      </div>

      <div className="filters">
        <Segmented label="Period" value={filters.range} options={RANGES} onChange={(range) => set({ range })} />
        <Segmented label="Outcome" value={filters.outcome} options={OUTCOMES} onChange={(outcome) => set({ outcome })} />
        {repositories.length > 1 && (
          <select
            aria-label="Repository"
            value={filters.repository}
            onChange={(e) => set({ repository: e.target.value })}
          >
            <option value="">All repositories</option>
            {repositories.map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>
        )}
        <input
          type="search"
          aria-label="Search"
          placeholder="Search workspaces and sessions"
          value={filters.query}
          onChange={(e) => set({ query: e.target.value })}
        />
      </div>

      <section className="card kpis" aria-label="Summary">
        <Kpi label="Finished" value={shown.length} title={plural(shown.filter(merged).length, 'merged workspace')} />
        <Kpi label="Sessions" value={shown.reduce((n, e) => n + e.sessions.length, 0)} />
        <Kpi label="Tokens" value={tokens(all.tokens)} title={breakdown(all)} />
        <Kpi label="Cost" value={money(all.cost)} unit="USD" />
      </section>

      <section className="card" aria-labelledby="activity-h">
        <div className="card-head">
          <h2 id="activity-h">Activity</h2>
          <Segmented label="Measure" value={metric} options={METRICS} onChange={setMetric} />
        </div>
        <div className="chart-pad">
          <Heatmap weeks={heat.weeks} metric={metric} />
        </div>
      </section>

      <div className="chart-grid">
        <section className="card" aria-labelledby="over-time-h">
          <div className="card-head">
            <h2 id="over-time-h">{METRICS.find((m) => m.value === metric)?.label} over time</h2>
          </div>
          <div className="chart-pad">
            <BarChart bars={bars} metric={metric} />
          </div>
        </section>
        <section className="card" aria-labelledby="models-h">
          <div className="card-head">
            <h2 id="models-h">Cost by model</h2>
          </div>
          <div className="chart-pad">
            <Breakdown slices={byModel(shown)} empty="No agent ran in this period." />
          </div>
        </section>
        {repositories.length > 1 && (
          <section className="card" aria-labelledby="repos-h">
            <div className="card-head">
              <h2 id="repos-h">Cost by repository</h2>
            </div>
            <div className="chart-pad">
              <Breakdown slices={byRepository(shown)} empty="Nothing in this period." />
            </div>
          </section>
        )}
      </div>

      {entries.length === 0 && <p className="empty-line">Nothing finished yet. Merged workspaces end up here.</p>}
      {entries.length > 0 && shown.length === 0 && (
        <p className="empty-line">
          Nothing matches these filters.{' '}
          {filtered && (
            <button type="button" className="link" onClick={() => setFilters({ ...DEFAULT_FILTERS, range: filters.range })}>
              Clear filters
            </button>
          )}
        </p>
      )}
      {days.map(([day, list]) => (
        <section className="card" key={day} aria-label={day}>
          <div className="card-head">
            <h2>{day}</h2>
            <span className="stat">{list.length}</span>
          </div>
          {list.map((e) => {
            const t = totals(e.sessions)
            return (
              <button
                key={e.workspaceId}
                className="history-row"
                onClick={() => actions.go({ name: 'finished', id: e.workspaceId })}
              >
                <div style={{ minWidth: 0 }}>
                  <div className="need-title">
                    <span className="name">{e.name}</span>
                    <span className="repo">{e.repositoryName}</span>
                    <Outcome entry={e} />
                  </div>
                  <div className="sub">{e.sessions.map((s) => s.title ?? NEW_SESSION).join(' · ') || 'No sessions'}</div>
                </div>
                <span className="history-num">{tokens(t.tokens)} tokens</span>
                <span className="history-num">{money(t.cost)}</span>
              </button>
            )
          })}
        </section>
      ))}
    </div>
  )
}

export function FinishedView({ id, celebrate = false }: { id?: string; celebrate?: boolean }) {
  const [entries, setEntries] = useState<Entry[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    let live = true
    api.finished().then(
      (list) => live && setEntries(list),
      (e) => live && setError(message(e)),
    )
    return () => {
      live = false
    }
  }, [id])

  const entry = entries?.find((e) => e.workspaceId === id)
  if (entry) return <Detail key={entry.workspaceId} entry={entry} celebrate={celebrate} />
  if (entries && !id) return <List entries={entries} />
  if (!error && !entries) return <FinishedSkeleton />
  return (
    <div className="canvas">
      <p className="muted">{error ?? 'This workspace is not in the history.'}</p>
    </div>
  )
}
