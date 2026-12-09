// SPDX-License-Identifier: AGPL-3.0-or-later
import { CircleAlert, CircleCheck, Circle, LoaderCircle, TriangleAlert } from 'lucide-react'
import type { DisplayState } from '../state/derive'

/** A marca: o mesmo desenho do ícone do app (desktop/icon.svg). */
export function BrandMark({ size = 22 }: { size?: number }) {
  return (
    <svg className="brand-mark" width={size} height={size} viewBox="100 100 824 824" aria-hidden="true" fill="none">
      <rect x="112" y="112" width="800" height="800" rx="180" fill="#171719" stroke="#3a3a3e" strokeWidth="24" />
      <g strokeWidth="108" strokeLinecap="round">
        <path d="M300 354h300" stroke="#4cb8d4" />
        <path d="M420 512h304" stroke="#f2f2f3" />
        <path d="M300 670h220" stroke="#4cb8d4" />
      </g>
    </svg>
  )
}

const stateLabel: Record<DisplayState, string> = {
  creating: 'Creating workspace',
  failed: 'Setup failed',
  waiting: 'Waiting for you',
  running: 'Agent working',
  error: 'Agent stopped with an error',
  idle: 'Agent idle',
  none: 'No session yet',
}

export function StateIcon({ state, done }: { state: DisplayState; done?: boolean }) {
  const label = stateLabel[state]
  const common = { size: 16, className: 'icon', 'aria-label': label, role: 'img' } as const
  if (state === 'running') return <LoaderCircle {...common} className="icon spin" stroke="var(--text)" />
  if (state === 'creating') return <LoaderCircle {...common} className="icon spin" stroke="var(--faint)" />
  if (state === 'waiting') return <CircleAlert {...common} stroke="var(--warning)" />
  if (state === 'failed' || state === 'error') return <TriangleAlert {...common} stroke="var(--negative)" />
  if (done) return <CircleCheck {...common} stroke="var(--faint)" />
  return <Circle {...common} stroke="var(--faint)" />
}
