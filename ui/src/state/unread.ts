// SPDX-License-Identifier: AGPL-3.0-or-later
// Workspaces cujo agente terminou e que o usuário ainda não abriu. Guardado no navegador, para
// sobreviver a um reload; vive fora do store do app porque é só estado de tela.
import { useSyncExternalStore } from 'react'

const KEY = 'aidle-unread'

function load(): Set<string> {
  try {
    return new Set(JSON.parse(localStorage.getItem(KEY) ?? '[]') as string[])
  } catch {
    return new Set()
  }
}

let ids = load()
let snapshot = [...ids]
const listeners = new Set<() => void>()

function commit() {
  snapshot = [...ids]
  try {
    localStorage.setItem(KEY, JSON.stringify(snapshot))
  } catch {
    /* sem storage: vale só agora */
  }
  listeners.forEach((l) => l())
}

export function markUnread(workspaceId: string) {
  if (ids.has(workspaceId)) return
  ids = new Set(ids).add(workspaceId)
  commit()
}

export function clearUnread(workspaceId: string) {
  if (!ids.has(workspaceId)) return
  ids = new Set([...ids].filter((id) => id !== workspaceId))
  commit()
}

export function useUnread(): string[] {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l)
      return () => listeners.delete(l)
    },
    () => snapshot,
  )
}
