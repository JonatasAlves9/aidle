// SPDX-License-Identifier: AGPL-3.0-or-later
// O que está no campo de mensagem de cada workspace. Fica fora do componente para sobreviver à
// troca de tela; o texto também sobrevive a recarregar (os anexos, só enquanto o app está aberto).
import { useCallback, useSyncExternalStore } from 'react'

export type Attached = { id: string; file: File; preview: string | null }
export type MessageDraft = { text: string; files: Attached[] }

const KEY = 'aidle-draft:'
const drafts = new Map<string, MessageDraft>()
const listeners = new Set<() => void>()

function read(workspaceId: string): MessageDraft {
  let draft = drafts.get(workspaceId)
  if (!draft) {
    let text = ''
    try {
      text = localStorage.getItem(KEY + workspaceId) ?? ''
    } catch {
      /* sem storage: começa vazio */
    }
    draft = { text, files: [] }
    drafts.set(workspaceId, draft)
  }
  return draft
}

export function updateDraft(workspaceId: string, update: (draft: MessageDraft) => Partial<MessageDraft>) {
  const draft = read(workspaceId)
  const next = { ...draft, ...update(draft) }
  drafts.set(workspaceId, next)
  try {
    if (next.text) localStorage.setItem(KEY + workspaceId, next.text)
    else localStorage.removeItem(KEY + workspaceId)
  } catch {
    /* fica só na memória */
  }
  listeners.forEach((notify) => notify())
}

const subscribe = (notify: () => void) => {
  listeners.add(notify)
  return () => void listeners.delete(notify)
}

export function useMessageDraft(workspaceId: string): MessageDraft {
  return useSyncExternalStore(
    subscribe,
    useCallback(() => read(workspaceId), [workspaceId]),
  )
}
