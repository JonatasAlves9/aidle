import { useState } from 'react'
import { CalendarClock, ChevronDown, CircleCheckBig, LayoutDashboard, Moon, Plus, Settings, Sun } from 'lucide-react'
import { displayState, needsYou, repoName, statusLabel, statusOrder, type DisplayState } from '../state/derive'
import { useStore } from '../state/ctx'
import type { Workspace } from '../types'
import { BrandMark, StateIcon } from './parts'
import { Resizer } from './Resizer'
import { SIDEBAR } from '../state/panelWidth'
import { NavControls, TitleBar } from './TitleBar'

const shortState: Partial<Record<DisplayState, string>> = {
  running: 'working',
  waiting: 'waiting',
  failed: 'failed',
  error: 'error',
  creating: 'creating',
}

export function Sidebar() {
  const { state, actions } = useStore()
  const [scope, setScope] = useState('all')
  const { workspaces, sessions, repositories, route } = state

  const needs = needsYou(workspaces, sessions).length
  // Um repositório removido não pode continuar filtrando.
  const repo = repositories.some((r) => r.id === scope) ? scope : 'all'
  const visible = repo === 'all' ? workspaces : workspaces.filter((w) => w.repositoryId === repo)

  const row = (w: Workspace) => {
    const ds = displayState(w, sessions)
    const current = route.name === 'workspace' && route.id === w.id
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
        <span className="ws-state mono">
          {shortState[ds] || (w.pullRequest ? `#${w.pullRequest.number}` : '')}
        </span>
        <span className="ws-sub">
          {repo === 'all' ? `${repoName(repositories, w.repositoryId)} · ` : ''}
          {w.branch}
        </span>
      </button>
    )
  }

  return (
    <aside className="sidebar" data-open={state.sidebarOpen} aria-label="Workspaces">
      <TitleBar>
        <NavControls />
      </TitleBar>
      <div className="brand">
        <BrandMark />
        <span className="brand-name">Aidle</span>
      </div>

      <label className="scope">
        <span className="sr-only">Repository</span>
        <select value={repo} onChange={(e) => setScope(e.target.value)}>
          <option value="all">All repositories</option>
          {repositories.map((r) => (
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

        <button
          className="nav-item"
          aria-current={route.name === 'routines' ? 'page' : undefined}
          onClick={() => actions.go({ name: 'routines' })}
        >
          <CalendarClock size={16} className="icon" aria-hidden="true" />
          Routines
        </button>

        <button
          className="nav-item"
          aria-current={route.name === 'finished' ? 'page' : undefined}
          onClick={() => actions.go({ name: 'finished' })}
        >
          <CircleCheckBig size={16} className="icon" aria-hidden="true" />
          Finished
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
        {state.loaded && !visible.length && <p className="empty-line">No workspaces yet.</p>}
      </div>

      <div className="sidebar-foot">
        <button className="btn btn--primary" disabled={!state.loaded} onClick={() => actions.openDialog({ type: 'workspace' })}>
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
      <Resizer panel={SIDEBAR} label="Resize sidebar" />
    </aside>
  )
}
