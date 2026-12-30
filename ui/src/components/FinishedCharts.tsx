// SPDX-License-Identifier: AGPL-3.0-or-later
// Gráficos da tela Finished, em CSS puro: nada de biblioteca para quatro desenhos.
import { money, tokens } from '../state/format'
import { type Bar, type Cell, formatMetric, HEAT_WEEKS, type Metric, type Slice } from '../state/stats'

export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string
  value: T
  options: readonly { value: T; label: string }[]
  onChange: (v: T) => void
}) {
  return (
    <div className="segmented" role="group" aria-label={label}>
      {options.map((o) => (
        <button key={o.value} type="button" aria-pressed={value === o.value} onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  )
}

const MONTHS = (weeks: Cell[][]) => {
  let last = -1
  return weeks.map((col) => {
    const m = new Date(col[0].time).getMonth()
    const show = m !== last
    last = m
    return show ? new Date(col[0].time).toLocaleDateString('en-US', { month: 'short' }) : ''
  })
}

export function Heatmap({ weeks, metric }: { weeks: Cell[][]; metric: Metric }) {
  const months = MONTHS(weeks)
  return (
    <div className="heat" style={{ ['--weeks' as string]: HEAT_WEEKS }}>
      <div className="heat-days" aria-hidden="true">
        <span>Mon</span>
        <span>Wed</span>
        <span>Fri</span>
      </div>
      <div className="heat-body">
        <div className="heat-months" aria-hidden="true">
          {months.map((m, i) => (
            <span key={i}>{m}</span>
          ))}
        </div>
        <div className="heat-grid" role="img" aria-label="Activity by day">
          {weeks.map((col) =>
            col.map((c) => (
              <span
                key={c.key}
                className="heat-cell"
                data-level={c.future ? undefined : c.level}
                data-future={c.future || undefined}
                title={`${new Date(c.time).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' })}: ${
                  c.value ? formatMetric(metric, c.value) : 'nothing'
                }`}
              />
            )),
          )}
        </div>
        <div className="heat-legend" aria-hidden="true">
          Less
          {[0, 1, 2, 3, 4].map((l) => (
            <span key={l} className="heat-cell" data-level={l} />
          ))}
          More
        </div>
      </div>
    </div>
  )
}

export function BarChart({ bars, metric }: { bars: Bar[]; metric: Metric }) {
  const max = Math.max(...bars.map((b) => b.value), 0)
  const every = Math.ceil(bars.length / 6)
  return (
    <div className="bars" role="img" aria-label="Over time">
      {bars.map((b, i) => (
        <div key={i} className="bar" title={`${b.title}: ${b.value ? formatMetric(metric, b.value) : 'nothing'}`}>
          <span className="bar-fill" style={{ height: `${max ? Math.max((b.value / max) * 100, b.value ? 3 : 0) : 0}%` }} />
          <span className="bar-label" aria-hidden="true">
            {i % every === 0 ? b.label : ''}
          </span>
        </div>
      ))}
    </div>
  )
}

export function Breakdown({ slices, empty }: { slices: Slice[]; empty: string }) {
  if (slices.length === 0) return <p className="empty-line">{empty}</p>
  const max = Math.max(...slices.map((s) => s.cost), 0)
  const top = Math.max(...slices.map((s) => s.tokens), 1)
  return (
    <ul className="breakdown">
      {slices.slice(0, 6).map((s) => (
        <li key={s.label} title={`${s.label}: ${money(s.cost)} · ${tokens(s.tokens)} tokens`}>
          <span className="name">{s.label}</span>
          <span className="track">
            <span className="fill" style={{ width: `${((max ? s.cost / max : s.tokens / top) * 100).toFixed(1)}%` }} />
          </span>
          <span className="history-num">{money(s.cost)}</span>
        </li>
      ))}
    </ul>
  )
}

export function FinishedSkeleton() {
  return (
    <div className="canvas" aria-busy="true" aria-label="Loading">
      <div className="skeleton" style={{ width: 180, height: 32, marginBottom: 8 }} />
      <div className="skeleton" style={{ width: 320, height: 18, marginBottom: 24 }} />
      <div className="card skeleton-card" style={{ height: 82, marginBottom: 24 }}>
        <div className="skeleton" />
      </div>
      <div className="card skeleton-card" style={{ height: 190, marginBottom: 24 }}>
        <div className="skeleton" />
      </div>
      <div className="card skeleton-card" style={{ height: 260 }}>
        <div className="skeleton" />
      </div>
    </div>
  )
}
