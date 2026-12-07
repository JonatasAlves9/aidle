import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { ArrowUp, Check, CircleAlert, LoaderCircle, Square, X } from 'lucide-react'
import { buildChat, relative, summarize, type PermissionItem, type ToolItem } from '../state/chat'
import type { PermissionBody } from '../api/generated/PermissionBody'
import { useStore } from '../state/ctx'
import { EFFORTS, MODELS, MODES } from '../state/format'
import type { Draft } from '../state/store'
import type { Session, Workspace } from '../types'
import { Markdown } from './Markdown'
import { QuestionForm, type Question } from './QuestionForm'

/** O que o usuário digitou fica como está; só o código é destacado. */
function Rich({ text }: { text: string }) {
  return (
    <>
      {text.split(/^```[^\n]*\n?/m).map((block, i) => {
        if (i % 2) return <pre key={i}>{block.replace(/\n$/, '')}</pre>
        // Os índices ímpares são os trechos capturados.
        return block.split(/(`[^`\n]+`)/g).map((p, j) => {
          const key = `${i}-${j}`
          return j % 2 ? <code key={key}>{p.slice(1, -1)}</code> : <span key={key}>{p}</span>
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
      <div className="perm-plan md">
        <Markdown text={text('plan')!} />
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
  const questions = tool === 'AskUserQuestion' && Array.isArray(item.input.questions) ? (item.input.questions as Question[]) : null

  const answer = (body: PermissionBody) => {
    setBusy(true)
    void actions.respond(sessionId, item.requestId, body).finally(() => setBusy(false))
  }

  const subject = plan ? 'Plan' : questions ? 'Question' : tool
  const outcome =
    status === 'allowed' ? (plan ? 'approved' : questions ? 'answered' : 'allowed') : status === 'denied' ? (questions ? 'dismissed' : 'denied') : 'expired'
  const title = !pending
    ? `${subject} ${outcome}`
    : plan
      ? 'Claude has a plan'
      : questions
        ? 'Claude has a question'
        : `Claude wants to use ${tool}`

  const note =
    status === 'expired'
      ? 'The agent stopped before you answered.'
      : status === 'denied'
        ? questions
          ? 'Reply in the chat.'
          : 'Claude was told it cannot do this.'
        : plan
          ? 'Claude can start on it.'
          : item.always && item.rule
            ? `Allowed, along with ${item.rule} for the rest of this session.`
            : 'Allowed for this call only.'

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

      {!questions && <RequestBody item={item} root={root} />}
      {questions && !pending && (
        <dl className="answers">
          {questions.map((q) => (
            <div key={q.question}>
              <dt>{q.question}</dt>
              {item.answers?.[q.question] && <dd>{item.answers[q.question]}</dd>}
            </div>
          ))}
        </dl>
      )}

      {!pending ? (
        !(questions && status === 'allowed') && <p className="perm-note">{note}</p>
      ) : questions ? (
        <QuestionForm
          id={item.id}
          questions={questions}
          busy={busy}
          onAnswer={(answers) => answer({ decision: 'allow', answers })}
          onDismiss={() =>
            answer({ decision: 'deny', message: 'The user dismissed the form. Ask in plain text and wait for the reply.' })
          }
        />
      ) : (
        <div className="perm-actions">
          <button className="btn btn--primary" disabled={busy} onClick={() => answer({ decision: 'allow' })}>
            {plan ? 'Approve plan' : 'Allow once'}
          </button>
          <button className="btn" disabled={busy} onClick={() => answer({ decision: 'deny' })}>
            {plan ? 'Keep planning' : 'Deny'}
          </button>
          {item.rule && !plan && (
            <button className="btn btn--text perm-rule" disabled={busy} onClick={() => answer({ decision: 'always' })}>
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
              <div className="msg-assistant md" data-streaming={item.streaming} key={item.id}>
                <Markdown text={item.text} />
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
    effort: state.settings.defaultEffort,
  }))
  const busy = session?.state === 'running' || session?.state === 'waiting_for_user'
  const model = session ? (session.model ?? '') : draft.model
  const mode = session?.permissionMode ?? draft.permissionMode
  const effort = session ? (session.effort ?? '') : draft.effort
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
          <label>
            <span className="sr-only">Effort</span>
            <select
              value={effort}
              disabled={busy}
              onChange={(e) =>
                session ? actions.setEffort(session.id, e.target.value) : setDraft({ ...draft, effort: e.target.value })
              }
            >
              {EFFORTS.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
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
