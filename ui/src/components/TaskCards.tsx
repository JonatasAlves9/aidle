// SPDX-License-Identifier: AGPL-3.0-or-later
// As ferramentas do MCP do Aidle viram cartões de tarefa. Do resultado só saem os ids; tudo o
// que o cartão mostra vem da store, ao vivo. Ferramenta nova: uma entrada em `REGISTRY`.
import { useEffect, type ComponentType, type ReactNode } from 'react'
import { GitBranch, GitPullRequest, LoaderCircle } from 'lucide-react'
import { workspaceLabel } from '../api/workspaceLabel'
import { AIDLE_TOOL, taskRef, type TaskItem, type TaskRef } from '../state/chat'
import { useStore } from '../state/ctx'
import { displayState, repoName, sessionsOf } from '../state/derive'
import type { SessionEvent } from '../types'
import { StateIcon } from './parts'

/** A última linha com texto do que o agente escreveu (ou está escrevendo). */
function lastLine(events: SessionEvent[] | undefined, live: string | undefined): string {
  const stored = events?.findLast((e) => e.type === 'assistant_message')?.payload as { text?: unknown } | undefined
  const text = live?.trim() ? live : typeof stored?.text === 'string' ? stored.text : ''
  return text.trim().split('\n').at(-1) ?? ''
}

export function TaskCard({ task }: { task: TaskRef }) {
  const { state, actions } = useStore()
  const { sessions, workspaces, connection } = state
  const named = task.sessionId ? sessions[task.sessionId] : undefined
  const workspaceId = task.workspaceId ?? named?.workspaceId
  const workspace = workspaces.find((w) => w.id === workspaceId)
  const session = named ?? (workspace && !task.sessionId ? sessionsOf(workspace.id, sessions).at(-1) : undefined)
  const sessionId = session?.id

  useEffect(() => {
    if (sessionId) actions.loadHistory(sessionId)
  }, [sessionId, connection, actions])

  if (!workspace)
    return (
      <div className="task-card" data-removed="true">
        <span className="faint">Task removed</span>
        <span className="faint mono">{(task.workspaceId ?? task.sessionId ?? '').slice(0, 8)}</span>
      </div>
    )

  // Com a sessão citada, o estado é o dela; sem, o do workspace.
  const ds = displayState(workspace, task.sessionId && session ? { [session.id]: session } : sessions)
  const gone = !!task.sessionId && !session
  const pr = state.pulls[workspace.id]?.pr ?? workspace.pullRequest
  const line = sessionId ? lastLine(state.events[sessionId], state.live[sessionId]) : ''
  const waiting = ds === 'waiting'

  return (
    <button
      type="button"
      className="task-card"
      data-state={ds}
      onClick={() => {
        actions.go({ name: 'workspace', id: workspace.id })
        if (sessionId) actions.selectSession(workspace.id, sessionId)
      }}
    >
      <span className="task-head">
        <StateIcon state={ds} done={workspace.status === 'done'} />
        <span className="task-name">{workspaceLabel(workspace)}</span>
        {waiting && (
          <span className="pill" data-tone="warning">
            Needs you
          </span>
        )}
        {pr && (
          <span className="pill" data-tone={pr.state === 'open' ? 'positive' : undefined}>
            <GitPullRequest size={12} className="icon" aria-hidden="true" />#{pr.number} {pr.state}
          </span>
        )}
      </span>
      <span className="task-meta">
        {repoName(state.repositories, workspace.repositoryId)}
        <GitBranch size={12} className="icon" aria-hidden="true" />
        <span className="mono">{workspace.branch}</span>
      </span>
      {gone ? <span className="task-line faint">Session removed</span> : line && <span className="task-line">{line}</span>}
    </button>
  )
}

function TaskList({ tasks }: { tasks: TaskRef[] }) {
  return (
    <div className="task-list">
      {tasks.map((task, i) => (
        <TaskCard key={`${task.sessionId ?? task.workspaceId}-${i}`} task={task} />
      ))}
    </div>
  )
}

/** Aviso do daemon sobre as tarefas: uma linha discreta, não uma mensagem do usuário. */
export function TaskUpdate({ tasks, note }: { tasks: TaskRef[]; note?: string }) {
  return (
    <div className="task-update">
      <p className="chat-note">Update from your tasks</p>
      {tasks.length ? <TaskList tasks={tasks} /> : note && <p className="chat-note task-note">{note}</p>}
    </div>
  )
}

type Card = {
  /** O que mostrar enquanto a ferramenta roda. */
  pending: string
  /** Os ids do resultado; `null` se o formato não for o esperado. */
  parse: (result: unknown) => TaskRef[] | null
  Component: ComponentType<{ tasks: TaskRef[] }>
}

const all = (refs: (TaskRef | null)[]): TaskRef[] | null =>
  refs.length && refs.every((r) => r !== null) ? refs : null

const one = (result: unknown) => all([taskRef(result)])

/** `list_workspaces` devolve workspaces: o id é `id`, e a sessão só é certa quando há uma. */
function workspaces(result: unknown): TaskRef[] | null {
  if (!Array.isArray(result)) return null
  return all(
    result.map((w: unknown) => {
      const { id, sessions } = (w ?? {}) as { id?: unknown; sessions?: unknown }
      const only = Array.isArray(sessions) && sessions.length === 1 ? (sessions[0] as { id?: unknown } | null) : null
      return taskRef({ workspaceId: id, sessionId: only?.id })
    }),
  )
}

function waited(result: unknown): TaskRef[] | null {
  const sessions = (result as { sessions?: unknown } | null)?.sessions
  return Array.isArray(sessions) ? all(sessions.map(taskRef)) : null
}

const REGISTRY: Partial<Record<string, Card>> = {
  start_task: { pending: 'Starting a task…', parse: one, Component: TaskList },
  send_message: { pending: 'Sending a message…', parse: one, Component: TaskList },
  get_session: { pending: 'Checking a task…', parse: one, Component: TaskList },
  stop_session: { pending: 'Stopping a task…', parse: one, Component: TaskList },
  archive_workspace: { pending: 'Archiving a task…', parse: one, Component: TaskList },
  list_workspaces: { pending: 'Looking at the tasks…', parse: workspaces, Component: TaskList },
  wait_for_sessions: { pending: 'Waiting for tasks…', parse: waited, Component: TaskList },
}

function json(text: string | undefined): unknown {
  try {
    return JSON.parse(text ?? '')
  } catch {
    return null
  }
}

/** Sem cartão para a ferramenta, ou com erro ou um resultado estranho, vale a linha simples. */
export function TaskTool({ item, plain }: { item: TaskItem; plain: ReactNode }) {
  const card = REGISTRY[item.name.slice(AIDLE_TOOL.length)]
  if (!card) return plain
  if (item.status === 'running')
    return (
      <div className="task-card" data-pending="true">
        <span className="task-head">
          <LoaderCircle size={16} className="icon spin" aria-hidden="true" />
          <span className="muted">{card.pending}</span>
        </span>
      </div>
    )
  const tasks = item.status === 'done' ? card.parse(json(item.output)) : null
  return tasks ? <card.Component tasks={tasks} /> : plain
}
