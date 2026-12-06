import { NOW, repos, waitingSince } from '../mock/data'
import type { Session, Workspace, WorkspaceStatus } from '../types'

export type DisplayState = 'creating' | 'failed' | 'waiting' | 'running' | 'idle' | 'none'

/** O estado mais urgente entre as sessões do workspace: waiting > running > idle. */
export function displayState(w: Workspace, sessions: Record<string, Session>): DisplayState {
  if (w.life === 'creating') return 'creating'
  if (w.life === 'failed') return 'failed'
  const states = w.sessionIds.map((id) => sessions[id]?.state)
  if (states.includes('waiting')) return 'waiting'
  if (states.includes('running')) return 'running'
  if (states.length) return 'idle'
  return 'none'
}

export const repoName = (id: string): string => repos.find((r) => r.id === id)?.name ?? id

export const statusOrder: WorkspaceStatus[] = ['in_progress', 'review', 'backlog', 'done']
export const statusLabel: Record<WorkspaceStatus, string> = {
  in_progress: 'In progress',
  review: 'Review',
  backlog: 'Backlog',
  done: 'Done',
}

export type NeedItem =
  | { kind: 'permission'; workspace: Workspace; session: Session; eventId: string; tool: string; command: string; waitedMin: number; suggestion?: string }
  | { kind: 'setup'; workspace: Workspace; error: string }

/** O que precisa do usuário agora: pedidos de permissão pendentes e setups que falharam. */
export function needsYou(workspaces: Workspace[], sessions: Record<string, Session>): NeedItem[] {
  const out: NeedItem[] = []
  for (const w of workspaces) {
    if (w.life === 'failed' && w.setup?.error) out.push({ kind: 'setup', workspace: w, error: w.setup.error })
    for (const sid of w.sessionIds) {
      const s = sessions[sid]
      const ev = s?.events.find((e) => e.kind === 'permission' && e.status === 'pending')
      if (s && ev && ev.kind === 'permission') {
        out.push({
          kind: 'permission',
          workspace: w,
          session: s,
          eventId: ev.id,
          tool: ev.tool,
          command: ev.command,
          waitedMin: NOW - (waitingSince(w.id) ?? NOW),
          suggestion: ev.suggestion,
        })
      }
    }
  }
  // Quem espera há mais tempo primeiro; setups falhos depois dos pedidos.
  return out.sort((a, b) => {
    if (a.kind !== b.kind) return a.kind === 'permission' ? -1 : 1
    return (b.kind === 'permission' ? b.waitedMin : 0) - (a.kind === 'permission' ? a.waitedMin : 0)
  })
}

export const money = (usd: number): string => `$${usd.toFixed(2)}`
