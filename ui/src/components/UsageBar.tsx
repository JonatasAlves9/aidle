import { useStore } from '../state/ctx'
import { money, tokens } from '../state/format'
import { usageOf } from '../state/usage'
import type { Session } from '../types'

/** Medidor pontilhado; muda de cor perto do limite. */
function Meter({ value, label }: { value: number; label: string }) {
  const percent = Math.min(100, Math.round(value * 100))
  return (
    <span
      className="meter"
      role="meter"
      aria-label={label}
      aria-valuenow={percent}
      aria-valuemin={0}
      aria-valuemax={100}
      data-tone={percent >= 90 ? 'negative' : percent >= 75 ? 'warning' : undefined}
    >
      <span style={{ width: `${percent}%` }} />
    </span>
  )
}

const percent = (value: number) => `${Math.round(value * 100)}%`

export function UsageBar({ session }: { session: Session | undefined }) {
  const { state } = useStore()
  const { context, totalTokens, limits, auth } = usageOf(session?.id, state.events)
  if (!context && !totalTokens && !limits)
    return <p className="usage-bar usage-empty">Usage appears after the first turn.</p>

  return (
    <dl className="usage-bar">
      {context && (
        <div title={`${context.tokens.toLocaleString('en-US')} of ${context.window.toLocaleString('en-US')} tokens`}>
          <dt>Context</dt>
          <dd>
            <Meter value={context.tokens / context.window} label="Context used" />
            <span className="faint">
              {tokens(context.tokens)} / {tokens(context.window)}
            </span>
            <span>{percent(context.tokens / context.window)}</span>
          </dd>
        </div>
      )}
      {session && totalTokens > 0 && (
        <div title="Tokens and cost of every turn in this session">
          <dt>Usage</dt>
          <dd>
            <span className="faint">{tokens(totalTokens)}</span>
            <span>{money(session.costUsd)}</span>
          </dd>
        </div>
      )}
      {limits && (
        <div title="Account limits, as of the last turn">
          <dt>Limits</dt>
          <dd>
            {limits.fiveHour !== null && (
              <>
                <span className="faint">5h</span>
                <Meter value={limits.fiveHour} label="Five hour limit used" />
                <span>{percent(limits.fiveHour)}</span>
              </>
            )}
            {limits.sevenDay !== null && (
              <>
                <span className="faint">7d</span>
                <Meter value={limits.sevenDay} label="Weekly limit used" />
                <span>{percent(limits.sevenDay)}</span>
              </>
            )}
          </dd>
        </div>
      )}
      {auth && (
        <div>
          <dt>Auth</dt>
          <dd>
            <span className="faint">{auth}</span>
          </dd>
        </div>
      )}
    </dl>
  )
}
