import { useState } from 'react'
import { ChevronDown, LayoutDashboard, Moon, Plus, Settings, Sun } from 'lucide-react'
import { repos } from '../mock/data'
import { displayState, needsYou, repoName, statusLabel, statusOrder } from '../state/derive'
import { useStore } from '../state/ctx'
import type { Workspace } from '../types'
import { BrandMark, StateIcon } from './parts'

const shortState: Record<string, string> = {
  running: 'working',
  waiting: 'waiting',
  failed: 'failed',
  creating: 'creating',
}

export function Sidebar() {
  const { state, actions } = useStore()
  const [scope, setScope] = useState('all')
  const { workspaces, sessions, route } = state

  const needs = needsYou(workspaces, sessions).length
  const visible = scope === 'all' ? workspaces : workspaces.filter((w) => w.repoId === scope)

  const row = (w: Workspace) => {
    const ds = displayState(w, sessions)
    const current = route.name === 'workspace' && route.id === w.id
    const right = w.pr ? `#${w.pr.number}` : (shortState[ds] ?? '')
    return (
      <button
        key={w.id}
        className="ws-item"
        data-state={ds}
        aria-current={current ? 'page' : undefined}
        onClick={() => actions.go({ name: 'workspace', id: w.id })}
      >
        <span className="ws-icon">
          <StateIcon state={ds} done={w.status === 'done'} />
        </span>
        <span className="ws-name">{w.name}</span>
        <span className="ws-state mono">{right}</span>
        <span className="ws-sub">
          {scope === 'all' ? `${repoName(w.repoId)} · ` : ''}
          {w.branch}
        </span>
      </button>
    )
  }

  return (
    <aside className="sidebar" data-open={state.sidebarOpen} aria-label="Workspaces">
      <div className="brand">
        <BrandMark />
        <span className="brand-name">Aidle</span>
      </div>

      <label className="scope">
        <span className="sr-only">Repository</span>
        <select value={scope} onChange={(e) => setScope(e.target.value)}>
          <option value="all">All repositories</option>
          {repos.map((r) => (
            <option key={r.id} value={r.id}>
              {r.name}
            </option>
          ))}
        </select>
        <ChevronDown size={14} className="icon" aria-hidden="true" />
      </label>

      <div className="sidebar-scroll">
        <button
          className="nav-item"
          aria-current={route.name === 'overview' ? 'page' : undefined}
          onClick={() => actions.go({ name: 'overview' })}
        >
          <LayoutDashboard size={16} className="icon" aria-hidden="true" />
          Overview
          {needs > 0 && (
            <span className="count" title={`${needs} need you`}>
              {needs} need you
            </span>
          )}
        </button>

        {statusOrder.map((status) => {
          const items = visible.filter((w) => w.status === status)
          if (!items.length) return null
          return (
            <section key={status}>
              <div className="group-label">
                <span>{statusLabel[status]}</span>
                <span className="mono">{items.length}</span>
              </div>
              {items.map(row)}
            </section>
          )
        })}
        {!visible.length && <p className="empty-line">No workspaces in this repository.</p>}
      </div>

      <div className="sidebar-foot">
        <button className="btn btn--primary" onClick={() => actions.openDialog(true)}>
          <Plus size={16} className="icon" aria-hidden="true" />
          New workspace
        </button>
        <button
          className="icon-btn"
          aria-label="Settings"
          title="Settings (⌘,)"
          onClick={() => actions.go({ name: 'settings', section: 'general' })}
        >
          <Settings size={16} className="icon" aria-hidden="true" />
        </button>
        <button
          className="icon-btn"
          aria-label={state.theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
          title={state.theme === 'dark' ? 'Light theme' : 'Dark theme'}
          onClick={() => actions.setTheme(state.theme === 'dark' ? 'light' : 'dark')}
        >
          {state.theme === 'dark' ? (
            <Sun size={16} className="icon" aria-hidden="true" />
          ) : (
            <Moon size={16} className="icon" aria-hidden="true" />
          )}
        </button>
      </div>
    </aside>
  )
}
