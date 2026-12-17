// SPDX-License-Identifier: AGPL-3.0-or-later
// Preferências deste navegador. O que é do repositório (scripts, base) mora no daemon.
import type { PermissionMode } from '../types'

export type Sound = 'none' | 'chime' | 'ping' | 'knock'

export type Settings = {
  sendKey: 'enter' | 'mod-enter'
  reduceMotion: boolean
  /** Vazio: o padrão do Claude Code. */
  defaultModel: string
  defaultMode: PermissionMode
  defaultEffort: string
  /** Painel de contexto, uso e limites aberto acima do campo de mensagem. */
  showUsage: boolean
  /** Notificação do sistema quando um agente termina ou precisa do usuário. */
  notifications: boolean
  doneSound: Sound
  attentionSound: Sound
  /** Um clique abre o arquivo numa aba provisória, reaproveitada pelo próximo. */
  previewTabs: boolean
  /** Vazio: o primeiro editor instalado. */
  editor: string
}

export const defaultSettings = (): Settings => ({
  sendKey: 'enter',
  reduceMotion: false,
  defaultModel: '',
  defaultMode: 'ask',
  defaultEffort: '',
  showUsage: false,
  notifications: true,
  doneSound: 'chime',
  attentionSound: 'knock',
  previewTabs: true,
  editor: '',
})

// "v2": o protótipo guardava nomes de modelo que o daemon não aceita.
const KEY = 'aidle-settings-v2'

export function loadSettings(): Settings {
  const base = defaultSettings()
  try {
    const raw = localStorage.getItem(KEY)
    return raw ? { ...base, ...(JSON.parse(raw) as Partial<Settings>) } : base
  } catch {
    return base
  }
}

export function saveSettings(s: Settings) {
  try {
    localStorage.setItem(KEY, JSON.stringify(s))
  } catch {
    /* sem storage: vale só nesta sessão */
  }
}
