// SPDX-License-Identifier: AGPL-3.0-or-later
// Contas da tela Finished: filtros, mapa de calor por dia e agrupamentos para os gráficos.
import type { WorkspaceHistoryDto } from '../api/generated/WorkspaceHistoryDto'
import { modelLabel, money, plural, tokens } from './format'
import { finished, merged, totals } from './history'

type Entry = WorkspaceHistoryDto

export type Range = '7' | '30' | '90' | 'all'
export type Outcome = 'all' | 'merged' | 'done' | 'archived'
export type Metric = 'count' | 'cost' | 'tokens'

export interface Filters {
  range: Range
  outcome: Outcome
  repository: string
  query: string
}

export const DEFAULT_FILTERS: Filters = { range: '30', outcome: 'all', repository: '', query: '' }

const DAY = 24 * 60 * 60 * 1000

const startOfDay = (ms: number): Date => {
  const d = new Date(ms)
  d.setHours(0, 0, 0, 0)
  return d
}

/** Segunda-feira da semana de `ms`, à meia-noite local. */
const startOfWeek = (ms: number): Date => {
  const d = startOfDay(ms)
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7))
  return d
}

export const dayKey = (ms: number): string => {
  const d = new Date(ms)
  return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`
}

export function outcomeOf(e: Entry): Exclude<Outcome, 'all'> {
  return merged(e) ? 'merged' : finished(e) ? 'done' : 'archived'
}

/** Tudo menos o período: o mapa de calor tem o seu próprio recorte. */
export function matches(e: Entry, f: Filters): boolean {
  if (f.outcome !== 'all' && outcomeOf(e) !== f.outcome) return false
  if (f.repository && e.repositoryName !== f.repository) return false
  const q = f.query.trim().toLowerCase()
  if (!q) return true
  return [e.name, e.branch, e.repositoryName, ...e.sessions.map((s) => s.title ?? '')].some((t) =>
    t.toLowerCase().includes(q),
  )
}

export function inRange(e: Entry, range: Range, now: number): boolean {
  return range === 'all' || e.finishedAt >= startOfDay(now - (Number(range) - 1) * DAY).getTime()
}

export const valueOf = (e: Entry, metric: Metric): number => {
  if (metric === 'count') return 1
  const t = totals(e.sessions)
  return metric === 'cost' ? t.cost : t.tokens
}

export interface Cell {
  key: string
  time: number
  value: number
  /** 0 a 4 */
  level: number
  future: boolean
}

export const HEAT_WEEKS = 26

/** Colunas são semanas (segunda a domingo), as últimas `HEAT_WEEKS`. */
export function heatmap(entries: Entry[], metric: Metric, now: number): { weeks: Cell[][]; max: number } {
  const byDay = new Map<string, number>()
  for (const e of entries) byDay.set(dayKey(e.finishedAt), (byDay.get(dayKey(e.finishedAt)) ?? 0) + valueOf(e, metric))
  const first = startOfWeek(now)
  first.setDate(first.getDate() - (HEAT_WEEKS - 1) * 7)
  const weeks: Cell[][] = []
  let max = 0
  for (let w = 0; w < HEAT_WEEKS; w++) {
    const col: Cell[] = []
    for (let d = 0; d < 7; d++) {
      const day = new Date(first)
      day.setDate(first.getDate() + w * 7 + d)
      const value = byDay.get(dayKey(day.getTime())) ?? 0
      max = Math.max(max, value)
      col.push({ key: dayKey(day.getTime()), time: day.getTime(), value, level: 0, future: day.getTime() > now })
    }
    weeks.push(col)
  }
  for (const col of weeks)
    for (const c of col) c.level = c.value > 0 && max > 0 ? Math.max(1, Math.ceil((c.value / max) * 4)) : 0
  return { weeks, max }
}

export interface Bar {
  label: string
  title: string
  value: number
}

/** Barras por dia até 31 dias, por semana acima disso (no máximo 26). */
export function series(entries: Entry[], range: Range, metric: Metric, now: number): Bar[] {
  const oldest = entries.reduce((m, e) => Math.min(m, e.finishedAt), now)
  const days = range === 'all' ? Math.ceil((now - oldest) / DAY) + 1 : Number(range)
  const daily = days <= 31
  const step = daily ? 1 : 7
  const count = daily ? Math.max(days, 1) : Math.min(Math.ceil(days / 7), 26)
  const end = daily ? startOfDay(now) : startOfWeek(now)
  const buckets: Bar[] = []
  for (let i = count - 1; i >= 0; i--) {
    const from = new Date(end)
    from.setDate(end.getDate() - i * step)
    const label = from.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
    buckets.push({ label, title: daily ? label : `Week of ${label}`, value: 0 })
  }
  const origin = new Date(end)
  origin.setDate(end.getDate() - (count - 1) * step)
  for (const e of entries) {
    const i = Math.floor((startOfDay(e.finishedAt).getTime() - origin.getTime()) / DAY / step)
    if (i >= 0 && i < buckets.length) buckets[i].value += valueOf(e, metric)
  }
  return buckets
}

export interface Slice {
  label: string
  value: number
  cost: number
  tokens: number
}

function group(entries: Entry[], keyOf: (e: Entry) => { key: string; sessions: Entry['sessions'] }[]): Slice[] {
  const map = new Map<string, Slice>()
  for (const e of entries)
    for (const { key, sessions } of keyOf(e)) {
      const t = totals(sessions)
      const s = map.get(key) ?? { label: key, value: 0, cost: 0, tokens: 0 }
      s.cost += t.cost
      s.tokens += t.tokens
      map.set(key, s)
    }
  return [...map.values()].sort((a, b) => b.cost - a.cost || b.tokens - a.tokens)
}

export const byRepository = (entries: Entry[]): Slice[] =>
  group(entries, (e) => [{ key: e.repositoryName, sessions: e.sessions }]).map((s) => ({
    ...s,
    value: entries.filter((e) => e.repositoryName === s.label).length,
  }))

export const byModel = (entries: Entry[]): Slice[] =>
  group(entries, (e) => e.sessions.map((s) => ({ key: modelLabel(s.model), sessions: [s] }))).map((s) => ({
    ...s,
    value: entries.reduce((n, e) => n + e.sessions.filter((x) => modelLabel(x.model) === s.label).length, 0),
  }))

export const formatMetric = (metric: Metric, v: number): string =>
  metric === 'count' ? plural(v, 'workspace') : metric === 'cost' ? money(v) : `${tokens(v)} tokens`
