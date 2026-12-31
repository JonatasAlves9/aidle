// SPDX-License-Identifier: AGPL-3.0-or-later
// O que o daemon sabe, espelhado no cliente. Funções puras: snapshot + mensagens do WebSocket.
import type { LimitsDto } from '../api/generated/LimitsDto'
import type { ServerMessage } from '../api/generated/ServerMessage'
import type { SnapshotDto } from '../api/generated/SnapshotDto'
import type { Repository, Section, Session, SessionEvent, Workspace } from '../types'

/** Uso de um turno em andamento (não gravado); `at` é quando chegou. */
export type Progress = {
  contextTokens: number | null
  contextWindow: number | null
  limits: LimitsDto | null
  at: number
}

export type ServerData = {
  repositories: Repository[]
  sections: Section[]
  workspaces: Workspace[]
  sessions: Record<string, Session>
  /** Eventos por sessão, em ordem de id. Incompletos até o histórico ser carregado. */
  events: Record<string, SessionEvent[]>
  /** Resposta em streaming (não gravada) de cada sessão. */
  live: Record<string, string>
  progress: Record<string, Progress>
  /** Sobe quando as rotinas mudam: a tela delas busca a lista de novo. */
  routinesRev: number
  /** Idem, para os personagens. */
  charactersRev: number
  /** O workspace do conductor, que não entra em `workspaces`. */
  conductorId: string | null
}

export const emptyData: ServerData = { repositories: [], sections: [], workspaces: [], sessions: {}, events: {}, live: {}, progress: {}, routinesRev: 0, charactersRev: 0, conductorId: null }

/** Junta duas listas de eventos; o mesmo evento pode chegar por REST e pelo WebSocket. */
function merge(current: SessionEvent[], incoming: SessionEvent[]): SessionEvent[] {
  const last = current.at(-1)?.id ?? 0
  if (incoming.every((e, i) => e.id > (i ? incoming[i - 1].id : last))) return [...current, ...incoming]
  const byId = new Map([...current, ...incoming].map((e) => [e.id, e]))
  return [...byId.values()].sort((a, b) => a.id - b.id)
}

export function addEvents(data: ServerData, sessionId: string, events: SessionEvent[]): ServerData {
  return { ...data, events: { ...data.events, [sessionId]: merge(data.events[sessionId] ?? [], events) } }
}

export function fromSnapshot(data: ServerData, snapshot: SnapshotDto): ServerData {
  return {
    ...data,
    repositories: snapshot.repositories,
    sections: snapshot.sections,
    // o conductor ainda não tem tela: fica fora da sidebar, do Overview e dos avisos
    workspaces: snapshot.workspaces.filter((w) => w.kind !== 'conductor'),
    sessions: Object.fromEntries(snapshot.sessions.map((s) => [s.id, s])),
    live: {},
    progress: {},
    // reconectou: o que mudou nesse meio tempo não chega mais como aviso
    routinesRev: data.routinesRev + 1,
    charactersRev: data.charactersRev + 1,
    conductorId: snapshot.workspaces.find((w) => w.kind === 'conductor')?.id ?? null,
  }
}

const without = <T>(record: Record<string, T>, key: string): Record<string, T> => {
  if (!(key in record)) return record
  const next = { ...record }
  delete next[key]
  return next
}

/** Arquivar não manda `session.updated`: as sessões do workspace saem junto com ele. */
export function upsertWorkspace(data: ServerData, workspace: Workspace): ServerData {
  if (workspace.kind === 'conductor') return { ...data, conductorId: workspace.id }
  const others = data.workspaces.filter((w) => w.id !== workspace.id)
  if (workspace.state === 'archived') {
    return {
      ...data,
      workspaces: others,
      sessions: Object.fromEntries(Object.entries(data.sessions).filter(([, s]) => s.workspaceId !== workspace.id)),
    }
  }
  const known = others.length !== data.workspaces.length
  return {
    ...data,
    workspaces: known
      ? data.workspaces.map((w) => (w.id === workspace.id ? workspace : w))
      : [...data.workspaces, workspace],
  }
}

export function removeSession(data: ServerData, id: string): ServerData {
  return {
    ...data,
    sessions: without(data.sessions, id),
    events: without(data.events, id),
    live: without(data.live, id),
    progress: without(data.progress, id),
  }
}

export function upsertSession(data: ServerData, session: Session): ServerData {
  if (session.state === 'archived') return removeSession(data, session.id)
  const busy = session.state === 'running' || session.state === 'waiting_for_user'
  return {
    ...data,
    sessions: { ...data.sessions, [session.id]: session },
    live: busy ? data.live : without(data.live, session.id),
    // um turno cancelado não manda `usage`: o último uso visto fica até o próximo
  }
}

export function applyMessage(data: ServerData, message: ServerMessage): ServerData {
  switch (message.type) {
    case 'sections.changed':
      return { ...data, sections: message.sections }
    case 'characters.changed':
      return { ...data, charactersRev: data.charactersRev + 1 }
    case 'routines.changed':
      return { ...data, routinesRev: data.routinesRev + 1 }
    case 'workspace.updated':
      return upsertWorkspace(data, message.workspace)
    case 'session.updated':
      return upsertSession(data, message.session)
    case 'session.event': {
      const { event } = message
      const next = addEvents(data, event.sessionId, [event])
      if (event.type === 'assistant_message') return { ...next, live: without(next.live, event.sessionId) }
      // os números gravados substituem os do meio do turno
      if (event.type === 'usage' || event.type === 'context')
        return { ...next, progress: without(next.progress, event.sessionId) }
      return next
    }
    case 'session.usage': {
      const { sessionId, contextTokens, contextWindow, limits } = message
      const progress = { contextTokens, contextWindow, limits, at: Date.now() }
      return { ...data, progress: { ...data.progress, [sessionId]: progress } }
    }
    case 'session.delta':
      return {
        ...data,
        live: { ...data.live, [message.sessionId]: (data.live[message.sessionId] ?? '') + message.text },
      }
    default:
      return data
  }
}
