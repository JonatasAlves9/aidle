// SPDX-License-Identifier: AGPL-3.0-or-later
export const plural = (n: number, one: string, many = `${one}s`): string => `${n} ${n === 1 ? one : many}`

/** "20 min", "1 h 05 min" */
export function duration(min: number): string {
  if (min < 60) return `${min} min`
  const h = Math.floor(min / 60)
  const m = min % 60
  return m ? `${h} h ${String(m).padStart(2, '0')} min` : `${h} h`
}

/** "Dec 7, 2026" */
export const date = (ms: number): string =>
  new Date(ms).toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric' })

export const money = (usd: number): string => `$${usd.toFixed(2)}`

export const NEW_SESSION = 'New session'

/** `value` vai para `claude --model`; vazio usa o padrão do Claude Code. */
export const MODELS = [
  { value: '', label: 'Default model' },
  { value: 'claude-sonnet-5-5', label: 'Sonnet 5.5' },
  { value: 'claude-opus-5-5', label: 'Opus 5.5' },
  { value: 'claude-haiku-5-5', label: 'Haiku 5.5' },
]

export const modelLabel = (model: string | null): string =>
  MODELS.find((m) => m.value === (model ?? ''))?.label ?? model ?? ''

/** `value` vai para `claude --effort`; vazio usa o padrão do Claude Code. */
export const EFFORTS = [
  { value: '', label: 'Default effort' },
  { value: 'low', label: 'Low' },
  { value: 'medium', label: 'Medium' },
  { value: 'high', label: 'High' },
  { value: 'xhigh', label: 'Extra high' },
  { value: 'max', label: 'Max' },
]

/** 950, 141.9k, 26.4M */
export const tokens = (n: number): string =>
  n < 1000 ? String(n) : n < 1_000_000 ? `${(n / 1000).toFixed(1)}k` : `${(n / 1_000_000).toFixed(1)}M`

export const MODES = [
  { value: 'ask', label: 'Ask' },
  { value: 'plan', label: 'Plan' },
  { value: 'accept-edits', label: 'Accept edits' },
  { value: 'auto', label: 'Auto' },
] as const

/** Título de sessão a partir da primeira mensagem. */
export function titleFrom(text: string): string {
  const line = text.trim().split('\n')[0]
  return line.length > 40 ? `${line.slice(0, 39)}…` : line
}

export const message = (e: unknown): string => (e instanceof Error ? e.message : String(e))
