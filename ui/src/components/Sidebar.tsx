import { useState, type CSSProperties } from 'react'
import { CalendarClock, CircleCheckBig, Folder, FolderOpen, LayoutDashboard, Moon, Plus, Settings, Sun } from 'lucide-react'
import { displayState, needsYou, repoName, statusLabel, statusOrder, type DisplayState } from '../state/derive'
import { useStore } from '../state/ctx'
import type { Workspace } from '../types'
import { BrandMark, StateIcon } from './parts'
import { NavControls, TitleBar } from './TitleBar'

const shortState: Partial<Record<DisplayState, string>> = {
  running: 'working',
  waiting: 'waiting',
  failed: 'failed',
  error: 'error',
  creating: 'creating',
}

/** Cor estável por repositório: o mesmo nome sempre cai na mesma cor. */
const FOLDER_COLORS = ['#4cb8d4', '#e5a23c', '#b48bf7', '#5fc39c', '#e5566f', '#6e9bf5', '#e58ac1', '#a3c24a']
function folderColor(key: string): string {
  let h = 0
  for (const c of key) h = (h * 31 + c.charCodeAt(0)) >>> 0
  return FOLDER_COLORS[h % FOLDER_COLORS.length]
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

      <nav className="folders" aria-label="Repositories">
        {[{ id: 'all', name: 'All repositories' }, ...repositories].map((r) => {
          const active = repo === r.id
          const count = r.id === 'all' ? workspaces.length : workspaces.filter((w) => w.repositoryId === r.id).length
          const Icon = active ? FolderOpen : Folder
          return (
            <button
              key={r.id}
              className="folder"
              style={{ '--folder': folderColor(r.id === 'all' ? 'all' : r.name) } as CSSProperties}
              aria-pressed={active}
              onClick={() => setScope(r.id)}
            >
              <Icon size={16} className="icon folder-icon" aria-hidden="true" />
              <span className="folder-name">{r.name}</span>
              <span className="mono folder-count">{count}</span>
            </button>
          )
        })}
      </nav>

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
    </aside>
  )
}
