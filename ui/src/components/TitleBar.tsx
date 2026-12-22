// SPDX-License-Identifier: AGPL-3.0-or-later
// A barra do topo faz as vezes da barra de título: arrasta a janela (no app) e carrega os
// controles de navegação e de painéis. No macOS os botões da janela ficam por cima dela.
import type { ReactNode } from 'react'
import { ArrowLeft, ArrowRight, PanelLeft } from 'lucide-react'
import { useStore } from '../state/ctx'
import { canTravel } from '../state/nav'
import { shortcut } from '../state/platform'

export function TitleBar({ className, children }: { className?: string; children?: ReactNode }) {
  return (
    <div className={className ? `titlebar ${className}` : 'titlebar'} data-tauri-drag-region="deep">
      {children}
    </div>
  )
}

/** Recolher a sidebar, voltar e avançar. Fica na sidebar e, com ela recolhida, no painel central. */
export function NavControls() {
  const { state, actions } = useStore()
  const open = state.panels.left
  const exists = new Set(state.workspaces.map((w) => w.id))
  const toggle = `${open ? 'Hide' : 'Show'} sidebar`
  return (
    <div className="nav-controls">
      <button
        className="bar-btn"
        aria-label={toggle}
        aria-pressed={open}
        title={`${toggle} (${shortcut('B')})`}
        onClick={() => actions.togglePanel('left')}
      >
        <PanelLeft size={16} className="icon" aria-hidden="true" />
      </button>
      <span className="nav-arrows">
        <button
          className="bar-btn"
          aria-label="Back"
          title={`Back (${shortcut('[')})`}
          disabled={!canTravel(state.past, exists)}
          onClick={() => actions.travel(-1)}
        >
          <ArrowLeft size={16} className="icon" aria-hidden="true" />
        </button>
        <button
          className="bar-btn"
          aria-label="Forward"
          title={`Forward (${shortcut(']')})`}
          disabled={!canTravel(state.future, exists)}
          onClick={() => actions.travel(1)}
        >
          <ArrowRight size={16} className="icon" aria-hidden="true" />
        </button>
      </span>
    </div>
  )
}
