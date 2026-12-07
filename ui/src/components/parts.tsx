import { CircleAlert, CircleCheck, Circle, LoaderCircle, TriangleAlert } from 'lucide-react'
import type { DisplayState } from '../state/derive'

/** A marca: três faixas em paralelo, de comprimentos diferentes, como as faixas do Overview. */
export function BrandMark({ size = 22 }: { size?: number }) {
  return (
    <svg
      className="brand-mark"
      width={size}
      height={size}
      viewBox="0 0 22 22"
      aria-hidden="true"
      fill="none"
      stroke="var(--accent)"
      strokeLinecap="round"
    >
      <rect x="1" y="1" width="20" height="20" rx="5.5" strokeWidth="1.5" />
      <path d="M6 7.5h10" strokeWidth="1.8" />
      <path d="M6 11h5.5" strokeWidth="1.8" />
      <path d="M6 14.5h8" strokeWidth="1.8" />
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
