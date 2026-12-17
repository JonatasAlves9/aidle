// SPDX-License-Identifier: AGPL-3.0-or-later
// Mantém o cliente em dia: WebSocket primeiro, snapshot depois (ver docs/api.md).
// O que chega enquanto o snapshot é buscado fica na fila e é aplicado por cima dele.
import { api } from '../api/client'
import { connectDaemon, desktop, socketUrl } from '../api/connection'
import type { ServerMessage } from '../api/generated/ServerMessage'
import type { SnapshotDto } from '../api/generated/SnapshotDto'
import type { SessionEvent } from '../types'

export type SyncHandlers = {
  onSnapshot: (snapshot: SnapshotDto, histories: [string, SessionEvent[]][]) => void
  onMessage: (message: ServerMessage) => void
  onOnline: (online: boolean) => void
  /** Sessões cujo histórico está aberto e precisa ser buscado de novo ao reconectar. */
  openSessions: () => string[]
}

export function startSync(handlers: SyncHandlers): () => void {
  let socket: WebSocket | undefined
  let retry: number | undefined
  let attempt = 0
  let stopped = false
  let queue: ServerMessage[] | null = []
  let generation = 0

  const load = async () => {
    const mine = ++generation
    queue ??= []
    try {
      const snapshot = await api.snapshot()
      const alive = new Set(snapshot.sessions.map((s) => s.id))
      const histories = await Promise.all(
        handlers
          .openSessions()
          .filter((id) => alive.has(id))
          .map(async (id): Promise<[string, SessionEvent[]]> => [id, await api.history(id)]),
      )
      if (stopped || mine !== generation) return
      handlers.onSnapshot(snapshot, histories)
      queue?.forEach(handlers.onMessage)
      queue = null
      attempt = 0
      handlers.onOnline(true)
    } catch {
      if (!stopped && mine === generation) socket?.close()
    }
  }

  const connect = () => {
    queue = []
    const ws = new WebSocket(socketUrl('/ws'))
    socket = ws
    ws.onmessage = (e: MessageEvent<string>) => {
      const message = JSON.parse(e.data) as ServerMessage
      if (message.type === 'hello' || message.type === 'resync') void load()
      else if (queue) queue.push(message)
      else handlers.onMessage(message)
    }
    ws.onclose = () => {
      if (stopped || ws !== socket) return
      generation++
      handlers.onOnline(false)
      retry = window.setTimeout(reconnect, Math.min(500 * 2 ** attempt++, 5000))
    }
  }

  // No app, o daemon pode ter parado: pede ao shell que o suba de novo antes de reconectar.
  const reconnect = async () => {
    if (desktop) await connectDaemon().catch(() => {})
    if (!stopped) connect()
  }

  connect()
  return () => {
    stopped = true
    window.clearTimeout(retry)
    socket?.close()
  }
}
