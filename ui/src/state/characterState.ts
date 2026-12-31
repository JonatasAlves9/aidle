// SPDX-License-Identifier: AGPL-3.0-or-later
// Que estado o mascote mostra. Função pura: o que o daemon mandou mais a hora de agora.
import type { ServerData } from './server'

export const CHARACTER_STATES = [
  'idle',
  'thinking',
  'working',
  'waiting',
  'done',
  'error',
  'sleeping',
  'talking',
] as const

/** `talking` é do chat do conductor: nada aqui o deriva. */
export type CharacterStateName = (typeof CHARACTER_STATES)[number]

export const DONE_MS = 4_000
export const ERROR_MS = 8_000
export const SLEEP_MS = 10 * 60_000

type Input = Pick<ServerData, 'sessions' | 'events' | 'conductorId'>

/**
 * Por prioridade: waiting > error > done > thinking > working > idle > sleeping.
 * `since` é quando a tela abriu: o sono só conta a partir daí.
 */
export function characterState(data: Input, now: number, since = 0): CharacterStateName {
  const sessions = Object.values(data.sessions)
  if (sessions.some((s) => s.state === 'waiting_for_user')) return 'waiting'

  let done = false
  let lastActivity = since
  for (const session of sessions) {
    const events = data.events[session.id] ?? []
    lastActivity = Math.max(lastActivity, session.updatedAt, events.at(-1)?.createdAt ?? 0)
    // Os eventos estão em ordem: basta olhar o fim, até onde ainda é recente.
    for (let i = events.length - 1; i >= 0 && now - events[i].createdAt < ERROR_MS; i--) {
      const event = events[i]
      if (event.type === 'error') return 'error'
      if (event.type === 'usage' && now - event.createdAt < DONE_MS) {
        done ||= (event.payload as { ok?: boolean } | null)?.ok === true
      }
    }
  }
  if (done) return 'done'

  const running = sessions.filter((s) => s.state === 'running')
  if (running.some((s) => s.workspaceId === data.conductorId)) return 'thinking'
  if (running.length) return 'working'
  return now - lastActivity >= SLEEP_MS ? 'sleeping' : 'idle'
}
