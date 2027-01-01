// SPDX-License-Identifier: AGPL-3.0-or-later
// A fila do balão do mascote. Funções puras: quem cuida do relógio é a tela.
import { stillPending, type Alert } from './alerts'

export const DONE_TTL_MS = 6_000

export type Bubbles = {
  /** Os que pedem o usuário, do mais antigo ao mais novo. */
  attention: Alert[]
  /** Os concluídos que chegaram juntos viram um só. */
  done: { alert: Alert; count: number; until: number } | null
}

export const noBubbles: Bubbles = { attention: [], done: null }

export type Notice = {
  alert: Alert
  /** Quantas tarefas o aviso de conclusão junta. */
  count: number
  /** Quantos outros avisos de atenção esperam atrás deste. */
  more: number
}

export type BubbleAction =
  | { type: 'push'; alert: Alert; now: number }
  | { type: 'dismiss'; alert: Alert }
  /** Tira o que se resolveu. */
  | { type: 'prune'; data: Parameters<typeof stillPending>[1] }
  | { type: 'expire'; now: number }

const key = (a: Alert) => `${a.cause}:${a.requestId ?? a.sessionId ?? a.workspaceId}`

export function bubbleReducer(state: Bubbles, action: BubbleAction): Bubbles {
  switch (action.type) {
    case 'push': {
      const { alert, now } = action
      if (alert.kind === 'attention')
        return { ...state, attention: [...state.attention.filter((a) => key(a) !== key(alert)), alert] }
      const joined = state.done && state.done.until > now ? state.done.count : 0
      return { ...state, done: { alert, count: joined + 1, until: now + DONE_TTL_MS } }
    }
    case 'dismiss':
      if (action.alert.kind === 'done') return { ...state, done: null }
      return { ...state, attention: state.attention.filter((a) => key(a) !== key(action.alert)) }
    case 'prune': {
      const attention = state.attention.filter((a) => stillPending(a, action.data))
      return attention.length === state.attention.length ? state : { ...state, attention }
    }
    case 'expire':
      return state.done && state.done.until <= action.now ? { ...state, done: null } : state
  }
}

/** A conversa aberta no mascote: a do conductor (`sessionId` ausente) ou a de um agente. */
export type Viewing = { sessionId?: string }

const isViewing = (a: Alert, { sessionId }: Viewing) => (sessionId ? a.sessionId === sessionId : !!a.conductor)

/** O que mostrar: o pedido mais novo; sem nenhum, os concluídos. */
export function currentNotice({ attention, done }: Bubbles, viewing: Viewing | null): Notice | null {
  // Com a conversa aberta, o pedido dela já está na tela.
  const shown = viewing ? attention.filter((a) => !isViewing(a, viewing)) : attention
  const newest = shown.at(-1)
  if (newest) return { alert: newest, count: 1, more: shown.length - 1 }
  return done ? { alert: done.alert, count: done.count, more: 0 } : null
}
