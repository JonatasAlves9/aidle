// SPDX-License-Identifier: AGPL-3.0-or-later
// Preferências deste navegador. O que é do repositório (scripts, base) mora no daemon.
import type { PermissionMode } from '../types'

export type Sound = 'none' | 'chime' | 'ping' | 'knock'

/** O que vira aviso (notificação do sistema ou balão do mascote). Os sons são à parte. */
export type NotificationMode = 'off' | 'needs-you' | 'all'

/** Ctrl+Alt+M (⌃⌥M no macOS): ver `state/shortcut.ts`. */
export const DEFAULT_SHORTCUT = 'Control+Alt+KeyM'

export type Settings = {
  sendKey: 'enter' | 'mod-enter'
  reduceMotion: boolean
  /** Vazio: o padrão do Claude Code. */
  defaultModel: string
  defaultMode: PermissionMode
  defaultEffort: string
  /** Painel de contexto, uso e limites aberto acima do campo de mensagem. */
  showUsage: boolean
  /** Avisos quando um agente termina ou precisa do usuário. */
  notificationMode: NotificationMode
  doneSound: Sound
  attentionSound: Sound
  /** Um clique abre o arquivo numa aba provisória, reaproveitada pelo próximo. */
  previewTabs: boolean
  /** Vazio: o primeiro editor instalado. */
  editor: string
  /** Cor de destaque (#rrggbb). Vazio: a do tema. */
  accent: string
  /** Sidebars de vidro (só no app, no macOS). */
  glass: boolean
  /** Quanto da cor da sidebar fica sólida sobre o vidro, de 0.2 a 1. */
  glassTint: number
  /** O mascote flutuando na tela (só no app). */
  petShow: boolean
  /** Uma curiosidade do dia na conversa do mascote (busca na Wikipedia). */
  petCuriosities: boolean
  /** Atalho global que abre a mini conversa. Vazio: nenhum. */
  petShortcut: string
}

export const defaultSettings = (): Settings => ({
  sendKey: 'enter',
  reduceMotion: false,
  defaultModel: '',
  defaultMode: 'ask',
  defaultEffort: '',
  showUsage: false,
  notificationMode: 'all',
  doneSound: 'chime',
  attentionSound: 'knock',
  previewTabs: true,
  editor: '',
  accent: '',
  glass: false,
  glassTint: 0.55,
  petShow: false,
  petCuriosities: false,
  petShortcut: DEFAULT_SHORTCUT,
})

// "v2": o protótipo guardava nomes de modelo que o daemon não aceita.
const KEY = 'aidle-settings-v2'

export function loadSettings(): Settings {
  const base = defaultSettings()
  try {
    const raw = localStorage.getItem(KEY)
    if (!raw) return base
    // `notifications` era um liga-desliga antes dos modos.
    const { notifications, ...saved } = JSON.parse(raw) as Partial<Settings> & { notifications?: boolean }
    if (notifications === false) base.notificationMode = 'off'
    return { ...base, ...saved }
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
