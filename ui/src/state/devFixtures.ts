// SPDX-License-Identifier: AGPL-3.0-or-later
// Só para desenvolvimento: avisos `task_update` feitos à mão, para ver o desenho deles sem o
// daemon os enviar. Abra com `?fixture=task-update`. Não vai para o build de produção.
import type { SessionEvent } from '../types'
import type { ServerData } from './server'

export function withFixture(
  events: SessionEvent[] | undefined,
  sessionId: string,
  data: Pick<ServerData, 'workspaces' | 'sessions'>,
): SessionEvent[] | undefined {
  if (new URLSearchParams(window.location.search).get('fixture') !== 'task-update') return events
  const workspaceIds = new Set(data.workspaces.map((w) => w.id))
  const tasks = Object.values(data.sessions)
    .filter((s) => workspaceIds.has(s.workspaceId))
    .slice(0, 2)
    .map((s) => ({
      workspaceId: s.workspaceId,
      sessionId: s.id,
      state: s.state === 'waiting_for_user' ? 'needs_user' : 'finished',
    }))
  const fake = (n: number, payload: object): SessionEvent => ({
    id: Number.MAX_SAFE_INTEGER - n,
    sessionId,
    type: 'user_message',
    payload: { source: 'task_update', ...payload } as SessionEvent['payload'],
    createdAt: Date.now(),
  })
  return [
    ...(events ?? []),
    fake(1, { text: 'Task update (raw text that must not be shown)', tasks }),
    fake(0, { text: 'Two tasks changed state.\nThis second line must not be shown.' }),
  ]
}
