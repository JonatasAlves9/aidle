// SPDX-License-Identifier: AGPL-3.0-or-later
// Os comandos do shell para o mascote. No navegador não há janela flutuante: não fazem nada.
import { invoke } from '@tauri-apps/api/core'
import { emit, listen } from '@tauri-apps/api/event'
import { desktop as shell, mobile } from '../api/connection'

/** O mascote e os atalhos são do app desktop; o celular não tem esses comandos. */
const desktop = shell && !mobile
import type { Route } from './store'

export type PetMode = 'sprite' | 'bubble' | 'chat'
/** O canto da janela em que o personagem está. */
export type PetLayout = { right: boolean; bottom: boolean }

export type Navigation = { route: Route; sessionId?: string | null }

const run = <T>(command: string, args?: Record<string, unknown>, fallback?: T): Promise<T> =>
  desktop ? invoke<T>(command, args) : Promise.resolve(fallback as T)

export const pet = {
  setVisible: (visible: boolean) => run<void>('set_pet_visible', { visible }),
  ready: () => run('pet_ready', undefined, { layout: { right: true, bottom: true }, openChat: false }),
  layout: (mode: PetMode) => run<PetLayout>('pet_layout', { mode }, { right: true, bottom: true }),
  menu: () => run<void>('pet_menu'),
  resetPosition: () => run<void>('pet_reset_position'),
  /** `null` desliga. Rejeita se o sistema não aceitar o atalho. */
  setShortcut: (accelerator: string | null) => run<void>('set_shortcut', { accelerator }),
  /** Mostra a janela principal e, com `to`, a leva até lá. */
  openMain: (to?: Navigation) => run<void>('open_main', { to: to ?? null }),
  takeNavigation: () => run<Navigation | null>('take_navigation', undefined, null),
}

/** Escuta um evento do shell; devolve como parar. */
export function on<T>(event: string, handler: (payload: T) => void): () => void {
  if (!desktop) return () => {}
  const listening = listen<T>(event, (e) => handler(e.payload))
  return () => void listening.then((stop) => stop())
}

/** Cada janela é uma WebView: as preferências de uma chegam à outra por evento. */
export const PREFS = 'prefs:changed'
export const announcePrefs = (payload: string) => void (desktop && emit(PREFS, payload))

/** Uma rota vinda de outra janela, se for uma que existe. */
export function isRoute(route: unknown): route is Route {
  const r = route as { name?: unknown; id?: unknown; section?: unknown } | null
  switch (r?.name) {
    case 'overview':
    case 'routines':
    case 'conductor':
    case 'finished':
      return true
    case 'workspace':
      return typeof r.id === 'string'
    case 'settings':
      return typeof r.section === 'string'
    default:
      return false
  }
}
