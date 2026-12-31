// SPDX-License-Identifier: AGPL-3.0-or-later
import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Check, CircleAlert, LoaderCircle, Paperclip, X } from 'lucide-react'
import { buildChat, isArtifactPath, mentionedPaths, relative, SEND_TOOL, summarize, type PermissionItem, type ToolItem } from '../state/chat'
import type { PermissionBody } from '../api/generated/PermissionBody'
import { splitAttachments } from '../state/attachments'
import { useStore } from '../state/ctx'
import type { Session, Workspace } from '../types'
import { Markdown } from './Markdown'
import { ArtifactCard } from './ArtifactCard'
import { worktree } from '../api/client'
import { useLoad, useWorktreeVersion } from '../state/useWorktree'
import { QuestionForm, type Question } from './QuestionForm'
import { TaskTool, TaskUpdate } from './TaskCards'
import { withFixture } from '../state/devFixtures'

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

function UserMessage({ message, workspaceId }: { message: string; workspaceId: string }) {
  const { actions } = useStore()
  const { text, paths } = splitAttachments(message)
  return (
    <div className="msg-user">
      <Rich text={text} />
      {!!paths.length && (
        <div className="msg-files">
          {paths.map((path) => (
            <button key={path} type="button" title={path} onClick={() => actions.openFile(workspaceId, path)}>
              <Paperclip size={12} className="icon" aria-hidden="true" />
              {path.split('/').pop()}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}

function Tool({ item }: { item: Omit<ToolItem, 'kind'> }) {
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

  // Texto puro e inteiro: é exatamente o que vai ser enviado.
  if (tool === SEND_TOOL)
    return (
      <>
        <p className="perm-desc">
          To workspace <strong>{text('workspace')}</strong>
          {text('session') && <>, session “{text('session')}”</>}. It runs in automatic mode: it will act on this without asking you.
        </p>
        <pre data-message="true">{text('text')}</pre>
      </>
    )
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
  const { state, actions } = useStore()
  // Numa conversa de rotina a regra fica guardada para as próximas execuções.
  const routine = !!state.sessions[sessionId]?.routine
  const [busy, setBusy] = useState(false)
  const { tool, status } = item
  const pending = status === 'pending'
  const plan = tool === 'ExitPlanMode'
  const questions = tool === 'AskUserQuestion' && Array.isArray(item.input.questions) ? (item.input.questions as Question[]) : null

  const answer = (body: PermissionBody) => {
    setBusy(true)
    void actions.respond(sessionId, item.requestId, body).finally(() => setBusy(false))
  }

  const send = tool === SEND_TOOL
  const subject = plan ? 'Plan' : questions ? 'Question' : tool
  const outcome =
    status === 'allowed' ? (plan ? 'approved' : questions ? 'answered' : 'allowed') : status === 'denied' ? (questions ? 'dismissed' : 'denied') : 'expired'
  const title = send
    ? pending
      ? 'Send this message?'
      : status === 'allowed'
        ? 'Message sent'
        : 'Message not sent'
    : !pending
    ? `${subject} ${outcome}`
    : plan
      ? 'Claude has a plan'
      : questions
        ? 'Claude has a question'
        : `Claude wants to use ${tool}`

  const note = send
    ? status === 'allowed'
      ? 'You approved it.'
      : status === 'denied'
        ? 'You denied it, and the conductor was told.'
        : `Nothing was sent: ${item.reason ?? 'the request is no longer active'}.`
    : status === 'expired'
      ? 'The agent stopped before you answered.'
      : status === 'denied'
        ? questions
          ? 'Reply in the chat.'
          : 'Claude was told it cannot do this.'
        : plan
          ? 'Claude can start on it.'
          : item.always && item.rule
            ? `Allowed, along with ${item.rule} ${routine ? 'in this routine from now on' : 'for the rest of this session'}.`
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
            {send ? 'Send message' : plan ? 'Approve plan' : 'Allow once'}
          </button>
          <button className="btn" disabled={busy} onClick={() => answer({ decision: 'deny' })}>
            {send ? 'Don’t send' : plan ? 'Keep planning' : 'Deny'}
          </button>
          {item.rule && !plan && (
            <button className="btn btn--text perm-rule" disabled={busy} onClick={() => answer({ decision: 'always' })}>
              Always allow {item.rule} in this {routine ? 'routine' : 'session'}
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

export function Transcript({
  session,
  workspace,
  conductor,
}: {
  session: Session | undefined
  workspace: Workspace
  conductor?: string
}) {
  const { state, actions } = useStore()
  const ref = useRef<HTMLDivElement>(null)
  /** Só acompanha o fim se o usuário não rolou para reler. */
  const follow = useRef(true)
  const stored = session ? state.events[session.id] : undefined
  // Só no servidor de desenvolvimento: `?fixture=task-update` mostra avisos feitos à mão.
  const events = useMemo(
    () => (import.meta.env.DEV && session && conductor ? withFixture(stored, session.id, state) : stored),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [stored, session?.id, conductor, state.workspaces, state.sessions],
  )
  const live = (session && state.live[session.id]) || ''
  const loading = !!session && !state.history[session.id]
  const items = useMemo(
    () => (session ? buildChat(events ?? [], session.state, live, workspace.path) : []),
    [events, live, session, workspace.path],
  )

  // Arquivos que o agente guardou: só viram cartão no chat os que existem de fato.
  const [version] = useWorktreeVersion(workspace.id)
  const { data: artifacts } = useLoad(`${workspace.id}/artifacts`, version, () => worktree.artifacts(workspace.id))
  const known = useMemo(() => new Map(artifacts?.map((a) => [a.path, a.size])), [artifacts])

  // Os cartões de tarefa crescem com o que a store recebe, sem mudar as linhas da conversa.
  const cards = items.some((i) => i.kind === 'task' || i.kind === 'update') ? state : null
  useLayoutEffect(() => {
    const el = ref.current
    if (el && follow.current) el.scrollTop = el.scrollHeight
  }, [items, known, cards?.events, cards?.live, cards?.sessions, cards?.workspaces])

  if (loading)
    return (
      <div className="transcript">
        <p className="muted">Loading conversation…</p>
      </div>
    )

  if (!items.length && conductor) {
    return (
      <div className="transcript">
        <p className="muted">Describe what you need done and {conductor} will hand it to an agent.</p>
      </div>
    )
  }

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

  const shown = new Set<string>()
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
        // Cada arquivo aparece uma vez, onde foi criado ou citado primeiro.
        const card = (path: string) => {
          if (shown.has(path)) return null
          shown.add(path)
          return <ArtifactCard key={path} workspaceId={workspace.id} path={path} size={known.get(path)} />
        }
        switch (item.kind) {
          case 'user':
            return <UserMessage key={item.id} message={item.text} workspaceId={workspace.id} />
          case 'assistant':
            return (
              <div className="msg-assistant md" data-streaming={item.streaming} key={item.id}>
                <Markdown text={item.text} />
                {!item.streaming &&
                  mentionedPaths(item.text)
                    .filter((p) => isArtifactPath(p) && known.has(p))
                    .map(card)}
              </div>
            )
          case 'note':
            return (
              <p className="chat-note" data-tone={item.tone} key={item.id}>
                {item.text}
              </p>
            )
          case 'task':
            return <TaskTool key={item.id} item={item} plain={<Tool item={item} />} />
          case 'update':
            return <TaskUpdate key={item.id} tasks={item.tasks} note={item.note} />
          case 'tool':
            return (
              <div key={item.id}>
                <Tool item={item} />
                {item.status === 'done' && item.file && card(item.file)}
              </div>
            )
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
