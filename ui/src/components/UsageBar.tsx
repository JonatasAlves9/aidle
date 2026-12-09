// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect } from 'react'
import { Coins } from 'lucide-react'
import { loadCatalog, useCatalog } from '../state/catalog'
import { useStore } from '../state/ctx'
import { money, tokens } from '../state/format'
import { usageOf } from '../state/usage'
import type { Session } from '../types'
import { Popover } from './Popover'

const COLUMNS = 12

/** Medidor pontilhado de 12 colunas; muda de cor quando está quase cheio. */
function Meter({ value, label }: { value: number; label: string }) {
  const percent = Math.min(100, Math.round(value * 100))
  const filled = value > 0 ? Math.max(1, Math.round(Math.min(1, value) * COLUMNS)) : 0
  return (
    <span
      className="meter"
      role="meter"
      aria-label={label}
      aria-valuenow={percent}
      aria-valuemin={0}
      aria-valuemax={100}
      data-tone={percent >= 90 ? 'negative' : undefined}
    >
      <span style={{ width: filled * 3 }} />
    </span>
  )
}

/** O bichinho do Claude Code, em pixels. */
function ClaudeIcon() {
  return (
    <svg width="15" height="11" viewBox="0 0 15 11" fill="#d97757" shapeRendering="crispEdges" aria-hidden="true">
      <path
        fillRule="evenodd"
        d="M2 0H13V3H15V6H13V8H12V11H11V8H10V11H9V8H6V11H5V8H4V11H3V8H2V6H0V3H2ZM4 2V4H5V2ZM10 2V4H11V2Z"
      />
    </svg>
  )
}

const percent = (value: number) => `${Math.round(value * 100)}%`

/** `/compact` e `/clear` são do próprio Claude Code: vão como uma mensagem qualquer. */
function ContextMenu({ session, close }: { session: Session; close: () => void }) {
  const { actions } = useStore()
  const busy = session.state === 'running' || session.state === 'waiting_for_user'
  const run = (command: string) => {
    close()
    void actions.send(session.workspaceId, session.id, command)
  }
  return (
    <div className="menu-list">
      <button type="button" className="menu-row menu-row--tall" disabled={busy} onClick={() => run('/compact')}>
        <span>Compact context</span>
        <span className="faint">Summarize the conversation to free up space</span>
      </button>
      <button type="button" className="menu-row menu-row--tall" disabled={busy} onClick={() => run('/clear')}>
        <span>Clear context</span>
        <span className="faint">Claude forgets this conversation; it stays on screen</span>
      </button>
      {busy && <p className="menu-note">Available when Claude finishes this turn.</p>}
    </div>
  )
}

export function UsageBar({ workspaceId, session }: { workspaceId: string; session: Session | undefined }) {
  const { state } = useStore()
  const catalog = useCatalog(workspaceId)
  // Limites e login existem antes de qualquer turno; um turno que termina pede de novo.
  const busy = session?.state === 'running' || session?.state === 'waiting_for_user'
  useEffect(() => {
    if (!busy) loadCatalog(workspaceId)
  }, [workspaceId, busy])
  const { context, totalTokens, limits, auth } = usageOf(session?.id, state.events, state.progress, {
    catalog: catalog.data,
    at: catalog.at,
  })
  if (!context && !totalTokens && !limits)
    return (
      <p className="usage-bar usage-empty">
        {catalog.loading ? 'Asking Claude Code…' : 'Usage appears after the first turn.'}
      </p>
    )

  return (
    <div className="usage-frame">
      <div className="usage-bar" role="group" aria-label="Usage">
        {session && context && (
          <Popover
            label={`Context ${percent(context.tokens / context.window)} used (${context.tokens.toLocaleString('en-US')} of ${context.window.toLocaleString('en-US')} tokens). Compact or clear`}
            className="usage-cell"
            align="left"
            trigger={
              <>
                <span className="usage-label">Context</span>
                <span className="usage-value">
                  <Meter value={context.tokens / context.window} label="Context used" />
                  <span className="muted usage-detail">
                    {tokens(context.tokens)} / {tokens(context.window)}
                  </span>
                  <span>{percent(context.tokens / context.window)}</span>
                </span>
              </>
            }
          >
            {(close) => <ContextMenu session={session} close={close} />}
          </Popover>
        )}
        {session && totalTokens > 0 && (
          <div className="usage-cell" title="Tokens and cost of every turn in this session">
            <span className="usage-label">Usage</span>
            <span className="usage-value">
              <span className="usage-pair muted usage-detail">
                <Coins size={14} className="icon" aria-hidden="true" />
                {tokens(totalTokens)}
              </span>
              <span>{money(session.costUsd)}</span>
            </span>
          </div>
        )}
        {limits && (
          <div className="usage-cell" title="Account limits">
            <span className="usage-label">Limits</span>
            <span className="usage-value">
              {limits.fiveHour !== null && (
                <>
                  <span className="muted">5h</span>
                  <Meter value={limits.fiveHour} label="Five hour limit used" />
                  <span>{percent(limits.fiveHour)}</span>
                </>
              )}
              {limits.sevenDay !== null && (
                <>
                  <span className="muted">7d</span>
                  <Meter value={limits.sevenDay} label="Weekly limit used" />
                  <span>{percent(limits.sevenDay)}</span>
                </>
              )}
            </span>
          </div>
        )}
        {auth && (
          <div className="usage-cell" title={auth}>
            <span className="usage-label">Auth</span>
            <span className="usage-value">
              <span className="usage-pair muted">
                <ClaudeIcon />
                <span className="usage-auth">{auth}</span>
              </span>
            </span>
          </div>
        )}
      </div>
    </div>
  )
}
