// SPDX-License-Identifier: AGPL-3.0-or-later
// Mensagens escritas enquanto o Claude ainda responde: esperam aqui, na ordem, até a vez delas.
// Ficam só na memória (os anexos são arquivos), mas sobrevivem à troca de tela.
import { useCallback, useSyncExternalStore } from 'react'
import type { Attached } from './drafts'

export type Queued = { id: string; text: string; files: Attached[] }

const none: Queued[] = []
const queues = new Map<string, Queued[]>()
const listeners = new Set<() => void>()

const set = (workspaceId: string, next: Queued[]) => {
  if (next.length) queues.set(workspaceId, next)
  else queues.delete(workspaceId)
  listeners.forEach((notify) => notify())
}
const get = (workspaceId: string) => queues.get(workspaceId) ?? none

export const enqueue = (workspaceId: string, item: Omit<Queued, 'id'>) =>
  set(workspaceId, [...get(workspaceId), { ...item, id: crypto.randomUUID() }])

export const dequeue = (workspaceId: string, id: string) =>
  set(
    workspaceId,
    get(workspaceId).filter((q) => q.id !== id),
  )

/** Devolve à frente da fila uma mensagem que não saiu. */
export const requeue = (workspaceId: string, item: Queued) => set(workspaceId, [item, ...get(workspaceId)])

/** Põe a mensagem na frente das outras. */
export const promote = (workspaceId: string, id: string) => {
  const list = get(workspaceId)
  const item = list.find((q) => q.id === id)
  if (item) set(workspaceId, [item, ...list.filter((q) => q.id !== id)])
}

const subscribe = (notify: () => void) => {
  listeners.add(notify)
  return () => void listeners.delete(notify)
}

export function useQueue(workspaceId: string): Queued[] {
  return useSyncExternalStore(
    subscribe,
    useCallback(() => get(workspaceId), [workspaceId]),
  )
}
