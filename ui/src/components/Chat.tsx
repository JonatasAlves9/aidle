import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { ArrowUp, Check, CircleAlert, LoaderCircle, Square, X } from 'lucide-react'
import { useStore } from '../state/ctx'
import { MODELS } from '../state/format'
import type { ChatEvent, PermissionMode, Session } from '../types'

/** Troca `código` entre crases por <code>, o suficiente para o protótipo. */
function Inline({ text }: { text: string }) {
  const parts = text.split(/(`[^`]+`)/g)
  return (
    <>
      {parts.map((p, i) =>
        p.startsWith('`') && p.endsWith('`') ? <code key={i}>{p.slice(1, -1)}</code> : <span key={i}>{p}</span>,
      )}
    </>
  )
}

function Tool({ ev }: { ev: Extract<ChatEvent, { kind: 'tool' }> }) {
  const multiline = ev.output?.includes('\n')
  return (
    <div className="tool">
      <div className="tool-line">
        {ev.status === 'running' && (
          <LoaderCircle size={14} className="icon spin" aria-label="Running" role="img" />
        )}
        {ev.status === 'done' && (
          <Check size={14} className="icon" stroke="var(--faint)" aria-label="Done" role="img" />
        )}
        {ev.status === 'error' && (
          <X size={14} className="icon" stroke="var(--negative)" aria-label="Failed" role="img" />
        )}
        {ev.status === 'denied' && (
          <X size={14} className="icon" stroke="var(--faint)" aria-label="Denied" role="img" />
        )}
        <span className="tool-name">{ev.name}</span>
        <span className="tool-summary" title={ev.summary}>
          {ev.summary}
        </span>
        {ev.output && !multiline && <span className="tool-out">{ev.output}</span>}
      </div>
      {ev.output && multiline && <pre>{ev.output}</pre>}
    </div>
  )
}

function Permission({ ev, sessionId }: { ev: Extract<ChatEvent, { kind: 'permission' }>; sessionId: string }) {
  const { actions } = useStore()
  const pending = ev.status === 'pending'
  return (
    <div className="perm" data-status={ev.status} role="group" aria-label="Permission request">
      <div className="perm-head">
        {pending ? (
          <CircleAlert size={16} className="icon" stroke="var(--warning)" aria-hidden="true" />
        ) : ev.status === 'allowed' ? (
          <Check size={16} className="icon" stroke="var(--positive)" aria-hidden="true" />
        ) : (
          <X size={16} className="icon" stroke="var(--faint)" aria-hidden="true" />
        )}
        {pending ? `Claude wants to use ${ev.tool}` : ev.status === 'allowed' ? `${ev.tool} allowed` : `${ev.tool} denied`}
      </div>
      <pre>{ev.command}</pre>
      {pending ? (
        <div className="perm-actions">
          <button className="btn btn--primary" onClick={() => actions.respond(sessionId, ev.id, 'allow')}>
            Allow once
          </button>
          <button className="btn" onClick={() => actions.respond(sessionId, ev.id, 'deny')}>
            Deny
          </button>
          {ev.suggestion && (
            <button className="btn btn--text" onClick={() => actions.respond(sessionId, ev.id, 'always')}>
              {ev.suggestion}
            </button>
          )}
        </div>
      ) : (
        <p className="perm-note">
          {ev.status === 'allowed' && ev.always && ev.suggestion
            ? `Rule saved: ${ev.suggestion.replace('Always allow', 'allow')}. Claude won't ask again for it.`
            : ev.status === 'allowed'
              ? 'Allowed for this call only.'
              : 'Denied. Claude was told it cannot run this.'}
        </p>
      )}
    </div>
  )
}

const STARTERS = [
  'Explain how this repository is structured and where the main entry points are.',
  'Find the riskiest recent change in the last 10 commits and review it.',
  'Write missing tests for the code I changed on this branch.',
]

export function Transcript({ session, workspaceId }: { session: Session | undefined; workspaceId: string }) {
  const { actions } = useStore()
  const ref = useRef<HTMLDivElement>(null)
  const last = session?.events[session.events.length - 1]
  const tick = `${session?.events.length}:${last && 'text' in last ? last.text.length : 0}`
  useEffect(() => {
    const el = ref.current
    if (el) el.scrollTop = el.scrollHeight
  }, [tick, session?.id])

  if (!session || session.events.length === 0) {
    return (
      <div className="transcript" ref={ref}>
        <div className="starter">
          <h2>Start a session</h2>
          <p className="muted">
            Claude works in this workspace's own worktree. Describe the task below, or start from one of these.
          </p>
          <ul>
            {STARTERS.map((t) => (
              <li key={t}>
                <button onClick={() => actions.send(workspaceId, session?.id, t)}>{t}</button>
              </li>
            ))}
          </ul>
        </div>
      </div>
    )
  }

  return (
    <div className="transcript" ref={ref} role="log" aria-label="Conversation">
      {session.events.map((ev) => {
        switch (ev.kind) {
          case 'user':
            return (
              <div className="msg-user" key={ev.id}>
                <Inline text={ev.text} />
              </div>
            )
          case 'assistant':
            return (
              <div className="msg-assistant" key={ev.id}>
                <Inline text={ev.text} />
                {ev.streaming && <span className="caret" aria-hidden="true" />}
              </div>
            )
          case 'tool':
            return <Tool key={ev.id} ev={ev} />
          case 'permission':
            return <Permission key={ev.id} ev={ev} sessionId={session.id} />
        }
      })}
      {session.state === 'running' && !session.events.some((e) => e.kind === 'assistant' && e.streaming) && (
        <div className="muted" aria-live="polite">
          Working…
        </div>
      )}
    </div>
  )
}

const MODES: { id: PermissionMode; label: string }[] = [
  { id: 'ask', label: 'Ask' },
  { id: 'plan', label: 'Plan' },
  { id: 'accept-edits', label: 'Accept edits' },
]

export function Composer({ workspaceId, session }: { workspaceId: string; session: Session | undefined }) {
  const { state, actions } = useStore()
  const [text, setText] = useState('')
  const running = session?.state === 'running'

  const submit = () => {
    const value = text.trim()
    if (!value || running) return
    actions.send(workspaceId, session?.id, value)
    setText('')
  }
  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key !== 'Enter' || e.shiftKey) return
    const needsMod = state.settings.sendKey === 'mod-enter'
    if (needsMod && !(e.metaKey || e.ctrlKey)) return
    e.preventDefault()
    submit()
  }

  return (
    <div className="composer">
      <label>
        <span className="sr-only">Message to Claude</span>
        <textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={onKey}
          placeholder={
            session?.state === 'waiting'
              ? 'Answer the permission request above, or type to redirect Claude…'
              : 'Describe the task or reply to Claude…'
          }
        />
      </label>
      <div className="composer-bar">
        <div className="composer-left">
          <label>
            <span className="sr-only">Model</span>
            <select
              value={session?.model ?? MODELS[0]}
              disabled={!session}
              onChange={(e) => session && actions.setModel(session.id, e.target.value)}
            >
              {MODELS.map((m) => (
                <option key={m}>{m}</option>
              ))}
            </select>
          </label>
          <div className="modes" role="group" aria-label="Permission mode">
            {MODES.map((m) => (
              <button
                key={m.id}
                className="mode"
                aria-pressed={(session?.permissionMode ?? 'ask') === m.id}
                disabled={!session}
                onClick={() => session && actions.setMode(session.id, m.id)}
              >
                {m.label}
              </button>
            ))}
          </div>
        </div>
        {running ? (
          <button className="btn" onClick={() => session && actions.stop(session.id)}>
            <Square size={14} className="icon" aria-hidden="true" />
            Stop
          </button>
        ) : (
          <button className="btn btn--primary" disabled={!text.trim()} onClick={submit}>
            <ArrowUp size={16} className="icon" aria-hidden="true" />
            Send
          </button>
        )}
      </div>
    </div>
  )
}
