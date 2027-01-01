// SPDX-License-Identifier: AGPL-3.0-or-later
// Som e notificação quando um agente termina o turno ou precisa do usuário. Quem decide é o
// que o daemon manda ao vivo pelo WebSocket; o histórico e o snapshot não tocam nada.
import { workspaceLabel } from '../api/workspaceLabel'
import { invoke } from '@tauri-apps/api/core'
import { desktop, mobile } from '../api/connection'
import type { ServerMessage } from '../api/generated/ServerMessage'
import { SEND_TOOL } from './chat'
import type { ServerData } from './server'
import type { NotificationMode, Settings, Sound } from './settings'

export type Alert = {
  kind: 'done' | 'attention'
  /** O que gerou o aviso: é o que diz quando ele se resolveu. */
  cause: 'done' | 'permission' | 'error' | 'setup'
  workspaceId: string
  sessionId?: string
  requestId?: string
  /** Id do evento que gerou o aviso. */
  eventId?: number
  /** É da conversa do conductor, que não é um workspace da lista. */
  conductor?: boolean
  /** Quando aconteceu (relógio do daemon). */
  at: number
  title: string
  body: string
}

/** O modo de avisos deixa este passar? */
export const allowed = (alert: Alert, mode: NotificationMode) =>
  mode === 'all' || (mode === 'needs-you' && alert.kind === 'attention')

/** `before` é o estado anterior à mensagem; o nome do conductor, se a tela já o souber. */
export function alertFor(
  before: ServerData & { conductor?: { name: string } | null },
  message: ServerMessage,
): Alert | null {
  if (message.type === 'workspace.updated') {
    if (message.workspace.kind === 'conductor') return null
    const { id, name, state } = message.workspace
    const was = before.workspaces.find((w) => w.id === id)?.state
    if (state !== 'failed' || was === 'failed') return null
    return { kind: 'attention', cause: 'setup', workspaceId: id, at: Date.now(), title: name, body: 'Setup failed' }
  }
  if (message.type !== 'session.event') return null

  const { event } = message
  const session = before.sessions[event.sessionId]
  if (!session) return null
  const conductor = session.workspaceId === before.conductorId
  const workspace = before.workspaces.find((w) => w.id === session.workspaceId)
  if (!workspace && !conductor) return null
  const payload = (event.payload ?? {}) as { ok?: boolean; toolName?: string; requestId?: string }
  const title = workspace ? workspaceLabel(workspace) : (before.conductor?.name ?? 'Conductor')
  // O título do conductor já é o nome dele: repetir no texto não diz nada.
  const who = (rest: string) => (conductor ? rest[0].toUpperCase() + rest.slice(1) : `The agent ${rest}`)
  const alert = (kind: Alert['kind'], cause: Alert['cause'], what: string): Alert => ({
    kind,
    cause,
    workspaceId: session.workspaceId,
    sessionId: session.id,
    requestId: payload.requestId,
    eventId: event.id,
    conductor,
    at: event.createdAt,
    title,
    // A sessão do conductor tem o nome dele como título: repetir não diz nada.
    body: session.title && !conductor ? `${what} · ${session.title}` : what,
  })

  if (event.type === 'permission_request') {
    const ask = (what: string) => alert('attention', 'permission', what)
    if (payload.toolName === 'AskUserQuestion') return ask(who('has a question'))
    if (payload.toolName === 'ExitPlanMode') return ask('A plan is ready for review')
    if (payload.toolName === SEND_TOOL) return ask('A message is waiting for your approval')
    return ask(`Permission needed for ${payload.toolName ?? 'a tool'}`)
  }
  if (event.type === 'error') return alert('attention', 'error', who('stopped with an error'))
  // O fim de cada resposta do conductor não é uma tarefa concluída.
  if (conductor) return null
  // Um turno interrompido pelo usuário não gera `usage`; um que falhou já vem com `error`.
  if (event.type === 'usage' && payload.ok) {
    // Uma rotina sem nada a fazer é arquivada sozinha: não há por que chamar o usuário.
    const reply = before.events[event.sessionId]?.findLast((e) => e.type === 'assistant_message')
    const text = (reply?.payload as { text?: string } | undefined)?.text
    if (session.routine && text?.trimEnd().endsWith('[nothing-to-do]')) return null
    return alert('done', 'done', 'The agent finished')
  }
  return null
}

/** A causa de um aviso de atenção ainda existe? */
export function stillPending(alert: Alert, data: Pick<ServerData, 'sessions' | 'events' | 'workspaces'>): boolean {
  if (alert.cause === 'setup') return data.workspaces.find((w) => w.id === alert.workspaceId)?.state === 'failed'
  const session = alert.sessionId ? data.sessions[alert.sessionId] : undefined
  if (!session) return false
  const events = data.events[session.id] ?? []
  const later = session.updatedAt > alert.at
  if (alert.cause === 'permission') {
    const resolved = events.some(
      (e) => e.type === 'permission_resolved' && (e.payload as { requestId?: string }).requestId === alert.requestId,
    )
    // Sem o evento (perdido numa reconexão), vale o estado que veio depois do pedido.
    return !resolved && !(later && session.state !== 'waiting_for_user')
  }
  const resumed = events.some((e) => e.type === 'user_message' && e.id > (alert.eventId ?? Infinity))
  return !resumed && !(later && session.state === 'running')
}

/** Notas de cada som: [frequência em Hz, início em segundos, duração]. */
const NOTES: Record<Exclude<Sound, 'none'>, [number, number, number][]> = {
  // sobe: terminou
  chime: [[660, 0, 0.3], [880, 0.14, 0.45]],
  ping: [[1040, 0, 0.35]],
  // três toques curtos descendo: pede atenção
  knock: [[880, 0, 0.12], [880, 0.15, 0.12], [587, 0.3, 0.35]],
}

let audio: AudioContext | undefined

function context(): AudioContext {
  audio ??= new AudioContext()
  if (audio.state !== 'running') void audio.resume()
  return audio
}

export function play(sound: Sound) {
  if (sound === 'none') return
  try {
    const ctx = context()
    for (const [hz, at, length] of NOTES[sound]) {
      const start = ctx.currentTime + at
      const osc = ctx.createOscillator()
      const gain = ctx.createGain()
      osc.frequency.value = hz
      gain.gain.setValueAtTime(0.0001, start)
      gain.gain.exponentialRampToValueAtTime(0.2, start + 0.02)
      gain.gain.exponentialRampToValueAtTime(0.0001, start + length)
      osc.connect(gain).connect(ctx.destination)
      osc.start(start)
      osc.stop(start + length + 0.02)
    }
  } catch {
    /* sem áudio: ignora */
  }
}

export function notify(title: string, body: string) {
  if (desktop && !mobile) void invoke('notify', { title, body }).catch((e) => console.warn('notificação falhou', e))
  else if ('Notification' in window && Notification.permission === 'granted') new Notification(title, { body })
}

/** O navegador só libera áudio e pede permissão de notificação depois de um gesto do usuário. */
export function unlockAlerts(settings: Settings) {
  try {
    if (settings.doneSound !== 'none' || settings.attentionSound !== 'none') context()
    if (!desktop && settings.notificationMode !== 'off' && 'Notification' in window && Notification.permission === 'default')
      void Notification.requestPermission()
  } catch {
    /* sem áudio ou sem notificações: ignora */
  }
}

const last: Partial<Record<Alert['kind'], number>> = {}

/**
 * `watching`: o usuário está com o workspace do aviso na tela, então o banner sobra.
 * `bubble`: o mascote está na tela e o balão dele faz o papel do banner; o som toca igual.
 */
export function raise(alert: Alert, settings: Settings, { watching, bubble }: { watching: boolean; bubble: boolean }) {
  // Vários pedidos ao mesmo tempo tocam um som só.
  const now = Date.now()
  if (now - (last[alert.kind] ?? 0) > 1500) play(alert.kind === 'done' ? settings.doneSound : settings.attentionSound)
  last[alert.kind] = now
  if (allowed(alert, settings.notificationMode) && !watching && !bubble) notify(alert.title, alert.body)
}
