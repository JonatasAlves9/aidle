// SPDX-License-Identifier: AGPL-3.0-or-later
// Som e notificação quando um agente termina o turno ou precisa do usuário. Quem decide é o
// que o daemon manda ao vivo pelo WebSocket; o histórico e o snapshot não tocam nada.
import { workspaceLabel } from '../api/workspaceLabel'
import { invoke } from '@tauri-apps/api/core'
import { desktop } from '../api/connection'
import type { ServerMessage } from '../api/generated/ServerMessage'
import type { ServerData } from './server'
import type { Settings, Sound } from './settings'

export type Alert = { kind: 'done' | 'attention'; workspaceId: string; title: string; body: string }

/** `before` é o estado anterior à mensagem. */
export function alertFor(before: ServerData, message: ServerMessage): Alert | null {
  if (message.type === 'workspace.updated') {
    if (message.workspace.kind === 'conductor') return null
    const { id, name, state } = message.workspace
    const was = before.workspaces.find((w) => w.id === id)?.state
    if (state !== 'failed' || was === 'failed') return null
    return { kind: 'attention', workspaceId: id, title: name, body: 'Setup failed' }
  }
  if (message.type !== 'session.event') return null

  const { event } = message
  const session = before.sessions[event.sessionId]
  const workspace = before.workspaces.find((w) => w.id === session?.workspaceId)
  if (!session || !workspace) return null
  const payload = (event.payload ?? {}) as { ok?: boolean; toolName?: string }
  const alert = (kind: Alert['kind'], what: string): Alert => ({
    kind,
    workspaceId: workspace.id,
    title: workspaceLabel(workspace),
    body: session.title ? `${what} · ${session.title}` : what,
  })

  if (event.type === 'permission_request') {
    if (payload.toolName === 'AskUserQuestion') return alert('attention', 'The agent has a question')
    if (payload.toolName === 'ExitPlanMode') return alert('attention', 'A plan is ready for review')
    return alert('attention', `Permission needed for ${payload.toolName ?? 'a tool'}`)
  }
  if (event.type === 'error') return alert('attention', 'The agent stopped with an error')
  // Um turno interrompido pelo usuário não gera `usage`; um que falhou já vem com `error`.
  if (event.type === 'usage' && payload.ok) {
    // Uma rotina sem nada a fazer é arquivada sozinha: não há por que chamar o usuário.
    const reply = before.events[event.sessionId]?.findLast((e) => e.type === 'assistant_message')
    const text = (reply?.payload as { text?: string } | undefined)?.text
    if (session.routine && text?.trimEnd().endsWith('[nothing-to-do]')) return null
    return alert('done', 'The agent finished')
  }
  return null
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
  if (desktop) void invoke('notify', { title, body }).catch((e) => console.warn('notificação falhou', e))
  else if ('Notification' in window && Notification.permission === 'granted') new Notification(title, { body })
}

/** O navegador só libera áudio e pede permissão de notificação depois de um gesto do usuário. */
export function unlockAlerts(settings: Settings) {
  try {
    if (settings.doneSound !== 'none' || settings.attentionSound !== 'none') context()
    if (!desktop && settings.notifications && 'Notification' in window && Notification.permission === 'default')
      void Notification.requestPermission()
  } catch {
    /* sem áudio ou sem notificações: ignora */
  }
}

const last: Partial<Record<Alert['kind'], number>> = {}

/** `watching`: o usuário está com o workspace do aviso na tela, então o banner sobra. */
export function raise(alert: Alert, settings: Settings, watching: boolean) {
  // Vários pedidos ao mesmo tempo tocam um som só.
  const now = Date.now()
  if (now - (last[alert.kind] ?? 0) > 1500) play(alert.kind === 'done' ? settings.doneSound : settings.attentionSound)
  last[alert.kind] = now
  if (settings.notifications && !watching) notify(alert.title, alert.body)
}
