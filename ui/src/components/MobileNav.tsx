// SPDX-License-Identifier: AGPL-3.0-or-later
// Só no celular: a barra de baixo, com as quatro portas do app ao alcance do polegar.
import { LayoutGrid, MessagesSquare, Rows3, Settings } from 'lucide-react'
import { useStore } from '../state/ctx'

export function MobileNav() {
  const { state, actions } = useStore()
  const { route } = state
  const items = [
    { label: 'Overview', icon: LayoutGrid, on: route.name === 'overview', go: () => actions.go({ name: 'overview' }) },
    { label: 'Workspaces', icon: Rows3, on: state.sidebarOpen || route.name === 'workspace', go: () => actions.openSidebar(true) },
    { label: 'Maestro', icon: MessagesSquare, on: route.name === 'conductor', go: () => actions.go({ name: 'conductor' }) },
    { label: 'Settings', icon: Settings, on: false, go: () => actions.go({ name: 'settings', section: 'general' }) },
  ]
  return (
    <nav className="mobile-nav" aria-label="Main">
      {items.map(({ label, icon: Icon, on, go }) => (
        <button key={label} className="mobile-nav-item" aria-label={label} aria-current={on ? 'page' : undefined} onClick={go}>
          <Icon size={20} className="icon" aria-hidden="true" />
          <span>{label}</span>
        </button>
      ))}
    </nav>
  )
}
