// SPDX-License-Identifier: AGPL-3.0-or-later
// Larguras dos painéis redimensionáveis, guardadas no navegador.
export type Panel = { name: string; css: string; min: number; max: number; from: 'left' | 'right' }

export const SIDEBAR: Panel = { name: 'sidebar', css: '--sidebar-width', min: 200, max: 420, from: 'left' }
export const REVIEW: Panel = { name: 'review', css: '--right-width', min: 300, max: 900, from: 'right' }

export const key = (p: Panel) => `aidle-width-${p.name}`
export const clamp = (p: Panel, v: number) => Math.round(Math.min(p.max, Math.max(p.min, v)))

export function apply(p: Panel, width: number | null) {
  const root = document.documentElement.style
  if (width === null) root.removeProperty(p.css)
  else root.setProperty(p.css, `${width}px`)
}

/** Restaura as larguras guardadas; chamado uma vez ao abrir. */
export function restoreWidths() {
  for (const p of [SIDEBAR, REVIEW]) {
    const saved = Number(localStorage.getItem(key(p)))
    if (saved) apply(p, clamp(p, saved))
  }
}
