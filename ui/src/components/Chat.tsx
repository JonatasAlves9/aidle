import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { ArrowUp, Check, CircleAlert, LoaderCircle, Square, X } from 'lucide-react'
import { buildChat, relative, summarize, type PermissionItem, type ToolItem } from '../state/chat'
import { useStore } from '../state/ctx'
import { MODELS, MODES } from '../state/format'
import type { Draft } from '../state/store'
import type { Session, Workspace } from '../types'

/** Blocos ``` viram <pre>, `código` vira <code> e **destaque** vira <strong>. Não é markdown completo. */
function Rich({ text }: { text: string }) {
  return (
    <>
      {text.split(/^```[^\n]*\n?/m).map((block, i) => {
        if (i % 2) return <pre key={i}>{block.replace(/\n$/, '')}</pre>
        // Os índices ímpares são os trechos capturados.
        return block.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/g).map((p, j) => {
          const key = `${i}-${j}`
          if (!(j % 2)) return <span key={key}>{p}</span>
          return p.startsWith('`') ? <code key={key}>{p.slice(1, -1)}</code> : <strong key={key}>{p.slice(2, -2)}</strong>
        })
      })}
    </>
  )
}

function Tool({ item }: { item: ToolItem }) {
  const long = !!item.output && (item.output.includes('\n') || item.output.length > 80)
  return (
    <div className="tool">
      <div className="tool-line">
        {item.status === 'running' && <LoaderCircle size={14} className="icon spin" aria-label="Running" role="img" />}
        {item.status === 'done' && <Check size={14} className="icon" stroke="var(--faint)" aria-label="Done" role="img" />}
        {item.status === 'error' && <X size={14} className="icon" stroke="var(--negative)" aria-label="Failed" role="img" />}
        {item.status === 'denied' && <X size={14} className="icon" stroke="var(--faint)" aria-label="Denied" role="img" />}
        <span className="tool-name">{item.name}</span>
        <span className="tool-summary" title={item.summary}>
          {item.summary}
        </span>
        {item.output && !long && <span className="tool-out">{item.output}</span>}
      </div>
      {long && (
        <details>
          <summary>Output</summary>
          <pre>{item.output}</pre>
        </details>
      )}
    </div>
  )
}

type Question = { question?: string; options?: { label?: string }[] }

/** Tudo o que a ferramenta vai receber, sem cortar: quem aprova precisa ler. */
function RequestBody({ item, root }: { item: PermissionItem; root: string }) {
  const { input, tool } = item
  const text = (key: string) => (typeof input[key] === 'string' ? (input[key] as string) : undefined)

  if (tool === 'Bash' && text('command'))
    return (
      <>
        {text('description') && <p className="perm-desc">{text('description')}</p>}
        <pre data-shell="true">{text('command')}</pre>
      </>
    )
  if (tool === 'ExitPlanMode' && text('plan'))
    return (
      <div className="perm-plan">
        <Rich text={text('plan')!} />
      </div>
    )
  if (tool === 'AskUserQuestion' && Array.isArray(input.questions))
    return (
      <div className="perm-plan">
        {(input.questions as Question[]).map((q) => (
          <div key={q.question}>
            <p>{q.question}</p>
            <ul>
              {q.options?.map((o) => (
                <li key={o.label}>{o.label}</li>
              ))}
            </ul>
          </div>
        ))}
      </div>
    )
  const path = text('file_path')
  if (path) {
    const rest = Object.entries(input).filter(([k]) => k !== 'file_path')
    return (
      <>
        <pre>{relative(path, root)}</pre>
        {rest.map(([k, v]) => (
          <div key={k}>
            <p className="perm-desc">{k}</p>
            <pre>{typeof v === 'string' ? v : JSON.stringify(v, null, 2)}</pre>
          </div>
        ))}
      </>
    )
  }
  return <pre>{Object.keys(input).length ? JSON.stringify(input, null, 2) : summarize(input)}</pre>
}

function Permission({ item, sessionId, root }: { item: PermissionItem; sessionId: string; root: string }) {
  const { actions } = useStore()
  const [busy, setBusy] = useState(false)
  const { tool, status } = item
  const pending = status === 'pending'
  const plan = tool === 'ExitPlanMode'
  const question = tool === 'AskUserQuestion'

  const answer = (decision: 'allow' | 'deny' | 'always', message?: string) => {
    setBusy(true)
    void actions.respond(sessionId, item.requestId, decision, message).finally(() => setBusy(false))
  }

  const subject = plan ? 'Plan' : question ? 'Question' : tool
  const title = pending
    ? plan
      ? 'Claude has a plan'
      : question
        ? 'Claude has a question'
        : `Claude wants to use ${tool}`
    : `${subject} ${status === 'allowed' ? 'allowed' : status === 'denied' ? 'denied' : 'expired'}`

  return (
    <div className="perm" data-status={status} role="group" aria-label="Permission request">
      <div className="perm-head">
        {pending ? (
          <CircleAlert size={16} className="icon" stroke="var(--warning)" aria-hidden="true" />
        ) : status === 'allowed' ? (
          <Check size={16} className="icon" stroke="var(--positive)" aria-hidden="true" />
        ) : (
          <X size={16} className="icon" stroke="var(--faint)" aria-hidden="true" />
        )}
        {title}
      </div>
      <RequestBody item={item} root={root} />
      {!pending ? (
        <p className="perm-note">
          {status === 'expired'
            ? 'The agent stopped before you answered.'
            : status === 'denied'
              ? 'Claude was told it cannot do this.'
              : item.always && item.rule
                ? `Allowed, along with ${item.rule} for the rest of this session.`
                : 'Allowed for this call only.'}
        </p>
      ) : question ? (
        <>
          <p className="perm-note" style={{ marginBottom: 10 }}>
            Picking an option here isn't supported yet. Dismiss it and answer in the chat.
          </p>
          <div className="perm-actions">
            <button
              className="btn btn--primary"
              disabled={busy}
              onClick={() => answer('deny', 'The user cannot answer this form. Ask in plain text and wait for the reply.')}
            >
              Dismiss and answer in chat
            </button>
          </div>
        </>
      ) : (
        <div className="perm-actions">
          <button className="btn btn--primary" disabled={busy} onClick={() => answer('allow')}>
            {plan ? 'Approve plan' : 'Allow once'}
          </button>
          <button className="btn" disabled={busy} onClick={() => answer('deny')}>
            {plan ? 'Keep planning' : 'Deny'}
          </button>
          {item.rule && !plan && (
            <button className="btn btn--text perm-rule" disabled={busy} onClick={() => answer('always')}>
              Always allow {item.rule} in this session
            </button>
          )}
        </div>
      )}
    </div>
  )
}

const STARTERS = [
  'Explain how this repository is structured and where the main entry points are.',
  'Find the riskiest recent change in the last 10 commits and review it.',
  'Write missing tests for the code I changed on this branch.',
]

export function Transcript({ session, workspace }: { session: Session | undefined; workspace: Workspace }) {
  const { state, actions } = useStore()
  const ref = useRef<HTMLDivElement>(null)
  /** Só acompanha o fim se o usuário não rolou para reler. */
  const follow = useRef(true)
  const events = session ? state.events[session.id] : undefined
  const live = (session && state.live[session.id]) || ''
  const loading = !!session && !state.history[session.id]
  const items = useMemo(
    () => (session ? buildChat(events ?? [], session.state, live, workspace.path) : []),
    [events, live, session, workspace.path],
  )

  useEffect(() => {
    const el = ref.current
    if (el && follow.current) el.scrollTop = el.scrollHeight
  }, [items])

  if (loading)
    return (
      <div className="transcript">
        <p className="muted">Loading conversation…</p>
      </div>
    )

  if (!items.length) {
    return (
      <div className="transcript">
        <div className="starter">
          <h2>Start a session</h2>
          <p className="muted">
            Claude works in this workspace's own worktree. Describe the task below, or start from one of these.
          </p>
          <ul>
            {STARTERS.map((t) => (
              <li key={t}>
                <button onClick={() => void actions.send(workspace.id, session?.id, t)}>{t}</button>
              </li>
            ))}
          </ul>
        </div>
      </div>
    )
  }

  return (
    <div
      className="transcript"
      ref={ref}
      role="log"
      aria-label="Conversation"
      onScroll={(e) => {
        const el = e.currentTarget
        follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80
      }}
    >
      {items.map((item) => {
        switch (item.kind) {
          case 'user':
            return (
              <div className="msg-user" key={item.id}>
                <Rich text={item.text} />
              </div>
            )
          case 'assistant':
            return (
              <div className="msg-assistant" key={item.id}>
                <Rich text={item.text} />
                {item.streaming && <span className="caret" aria-hidden="true" />}
              </div>
            )
          case 'note':
            return (
              <p className="chat-note" data-tone={item.tone} key={item.id}>
                {item.text}
              </p>
            )
          case 'tool':
            return <Tool key={item.id} item={item} />
          case 'permission':
            return <Permission key={item.id} item={item} sessionId={session!.id} root={workspace.path} />
        }
      })}
      {session?.state === 'running' && !live && (
        <div className="muted" aria-live="polite">
          Working…
        </div>
      )}
    </div>
  )
}

export function Composer({ workspaceId, session }: { workspaceId: string; session: Session | undefined }) {
  const { state, actions } = useStore()
  const [text, setText] = useState('')
  const [sending, setSending] = useState(false)
  // Antes da primeira mensagem não há sessão: modelo e modo ficam aqui.
  const [draft, setDraft] = useState<Draft>(() => ({
    model: state.settings.defaultModel,
    permissionMode: state.settings.defaultMode,
  }))
  const busy = session?.state === 'running' || session?.state === 'waiting_for_user'
  const model = session ? (session.model ?? '') : draft.model
  const mode = session?.permissionMode ?? draft.permissionMode
  const models = MODELS.some((m) => m.value === model) ? MODELS : [...MODELS, { value: model, label: model }]

  const submit = () => {
    const value = text.trim()
    if (!value || busy || sending) return
    setSending(true)
    setText('')
    void actions.send(workspaceId, session?.id, value, draft).then((sent) => {
      setSending(false)
      if (!sent) setText(value)
    })
  }
  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return
    if (state.settings.sendKey === 'mod-enter' && !(e.metaKey || e.ctrlKey)) return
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
            session?.state === 'waiting_for_user'
              ? 'Answer the request above, or press Stop to redirect Claude…'
              : 'Describe the task or reply to Claude…'
          }
        />
      </label>
      <div className="composer-bar">
        <div className="composer-left">
          <label>
            <span className="sr-only">Model</span>
            <select
              value={model}
              disabled={busy}
              onChange={(e) =>
                session ? actions.setModel(session.id, e.target.value) : setDraft({ ...draft, model: e.target.value })
              }
            >
              {models.map((m) => (
                <option key={m.value} value={m.value}>
                  {m.label}
                </option>
              ))}
            </select>
          </label>
          <div className="modes" role="group" aria-label="Permission mode">
            {MODES.map((m) => (
              <button
                key={m.value}
                className="mode"
                aria-pressed={mode === m.value}
                disabled={busy}
                onClick={() =>
                  session ? actions.setMode(session.id, m.value) : setDraft({ ...draft, permissionMode: m.value })
                }
              >
                {m.label}
              </button>
            ))}
          </div>
        </div>
        {busy ? (
          <button className="btn" onClick={() => session && actions.stop(session.id)}>
            <Square size={14} className="icon" aria-hidden="true" />
            Stop
          </button>
        ) : (
          <button className="btn btn--primary" disabled={!text.trim() || sending} onClick={submit}>
            <ArrowUp size={16} className="icon" aria-hidden="true" />
            Send
          </button>
        )}
      </div>
    </div>
  )
}
