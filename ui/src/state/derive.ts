// SPDX-License-Identifier: AGPL-3.0-or-later
import type { Repository, Session, SessionEvent, Workspace, WorkspaceStatus } from '../types'

export type DisplayState = 'creating' | 'failed' | 'waiting' | 'running' | 'error' | 'idle' | 'none'

export const sessionsOf = (workspaceId: string, sessions: Record<string, Session>): Session[] =>
  Object.values(sessions)
    .filter((s) => s.workspaceId === workspaceId)
    .sort((a, b) => a.createdAt - b.createdAt)

/** O estado mais urgente do workspace: waiting > running > erro > idle. */
export function displayState(w: Workspace, sessions: Record<string, Session>): DisplayState {
  if (w.state === 'creating') return 'creating'
  if (w.state === 'failed') return 'failed'
  const states = sessionsOf(w.id, sessions).map((s) => s.state)
  if (states.includes('waiting_for_user')) return 'waiting'
  if (states.includes('running')) return 'running'
  if (states.includes('failed')) return 'error'
  return states.length ? 'idle' : 'none'
}

export const repoName = (repositories: Repository[], id: string): string =>
  repositories.find((r) => r.id === id)?.name ?? ''

export const statusOrder: WorkspaceStatus[] = ['in_progress', 'review', 'backlog', 'done']
export const statusLabel: Record<WorkspaceStatus, string> = {
  in_progress: 'In progress',
  review: 'Review',
  backlog: 'Backlog',
  done: 'Done',
}

export type NeedItem =
  /** `conductor` traz o nome dele quando o pedido é da conversa do conductor. */
  | { kind: 'permission'; workspace: Workspace; session: Session; request: SessionEvent; conductor?: string }
  | { kind: 'setup'; workspace: Workspace }

/** O conductor como a UI o conhece. O workspace dele não está em `workspaces`. */
export type ConductorRef = { name: string; workspace: Workspace; sessionId: string }

/**
 * O que precisa do usuário agora: pedidos pendentes (o mais antigo primeiro) e setups que
 * falharam. Os pedidos do conductor entram junto, mesmo o workspace dele ficando fora da lista.
 */
export function needsYou(
  workspaces: Workspace[],
  sessions: Record<string, Session>,
  conductor?: ConductorRef | null,
): NeedItem[] {
  const permissions: Extract<NeedItem, { kind: 'permission' }>[] = []
  const setups: NeedItem[] = []
  const own = conductor && sessions[conductor.sessionId]
  if (conductor && own)
    for (const request of own.pendingPermissions)
      permissions.push({ kind: 'permission', workspace: conductor.workspace, session: own, request, conductor: conductor.name })
  for (const w of workspaces) {
    if (w.state === 'failed') setups.push({ kind: 'setup', workspace: w })
    for (const session of sessionsOf(w.id, sessions)) {
      for (const request of session.pendingPermissions)
        permissions.push({ kind: 'permission', workspace: w, session, request })
    }
  }
  permissions.sort((a, b) => a.request.createdAt - b.request.createdAt)
  return [...permissions, ...setups]
}

export const totalCost = (sessions: Session[]): number => sessions.reduce((sum, s) => sum + s.costUsd, 0)
