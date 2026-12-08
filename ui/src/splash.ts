// SPDX-License-Identifier: AGPL-3.0-or-later
// A splash está no `index.html`; aqui ficam só o tema dela e a hora de sair.
import { loadSettings } from './state/settings'

/** O desenho dos três traços leva isto; antes disso a saída pareceria um piscar. */
const MIN_MS = 1000

/** Aplica o tema e o "reduce motion" salvos antes de a UI existir. */
export function prepareSplash() {
  const root = document.documentElement
  try {
    const theme = new URLSearchParams(window.location.search).get('theme') ?? localStorage.getItem('aidle-theme')
    if (theme === 'light') root.dataset.theme = theme
  } catch {
    /* sem storage: fica o escuro */
  }
  if (loadSettings().reduceMotion) root.dataset.motion = 'reduced'
}

export function dismissSplash() {
  const splash = document.getElementById('splash')
  if (!splash) return
  const wait = document.documentElement.dataset.motion === 'reduced' ? 0 : Math.max(0, MIN_MS - performance.now())
  window.setTimeout(() => {
    splash.dataset.out = ''
    window.setTimeout(() => splash.remove(), 300)
  }, wait)
}
