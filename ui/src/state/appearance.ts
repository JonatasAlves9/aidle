// SPDX-License-Identifier: AGPL-3.0-or-later
// Cor de destaque e sidebars de vidro: preferências visuais aplicadas direto no <html>.
import { getCurrentWindow, Effect, EffectState } from '@tauri-apps/api/window'
import { desktop } from '../api/connection'
import { mac } from './platform'
import type { Settings } from './settings'

/** O vidro precisa do app (janela transparente) no macOS. */
export const glassAvailable = desktop && mac

export const ACCENTS: { value: string; label: string }[] = [
  { value: '', label: 'Default' },
  { value: '#4cb8d4', label: 'Cyan' },
  { value: '#6c8cf5', label: 'Blue' },
  { value: '#a78bfa', label: 'Violet' },
  { value: '#ee7fb0', label: 'Pink' },
  { value: '#f0875a', label: 'Orange' },
  { value: '#e5b84c', label: 'Amber' },
  { value: '#5fc39c', label: 'Green' },
]

const HEX = /^#[0-9a-f]{6}$/i

/** `native`: mexe também no vidro da janela, o que só a principal pode. */
export function applyAppearance(s: Pick<Settings, 'accent' | 'glass' | 'glassTint'>, native = true) {
  const root = document.documentElement
  if (HEX.test(s.accent)) root.style.setProperty('--accent', s.accent)
  else root.style.removeProperty('--accent')

  const glass = glassAvailable && s.glass
  root.dataset.glass = glass ? 'on' : 'off'
  root.style.setProperty('--glass-tint', String(Math.min(1, Math.max(0.2, s.glassTint))))
  if (!native || !desktop || !mac) return
  const win = getCurrentWindow()
  // Liquid Glass no macOS 26+; nas versões antes, o Tauri cai no material de sidebar.
  const apply = glass
    ? win.setEffects({ effects: [Effect.LiquidGlassRegular, Effect.Sidebar], state: EffectState.Active })
    : win.clearEffects()
  void apply.catch(() => {
    /* sem suporte: as sidebars seguem sólidas */
  })
}
