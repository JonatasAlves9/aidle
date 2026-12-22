// SPDX-License-Identifier: AGPL-3.0-or-later
import { useState, type CSSProperties } from 'react'
import {
  CalendarClock,
  CircleCheckBig,
  Folder,
  FolderOpen,
  FolderPlus,
  LayoutDashboard,
  Moon,
  Plus,
  Settings,
  Sun,
} from 'lucide-react'
import { displayState, needsYou, repoName, statusLabel, statusOrder, type DisplayState } from '../state/derive'
import { useStore } from '../state/ctx'
import { DRAG_TYPE, useCollapsed } from '../state/groups'
import type { Workspace } from '../types'
import { BrandMark, StateIcon } from './parts'
import { Resizer } from './Resizer'
import { SIDEBAR } from '../state/panelWidth'
import { Group, MoveMenu, NameForm, SectionGroup } from './Sections'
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
  const collapsed = useCollapsed()
  /** Nomeando uma seção nova; com `workspaceId`, ele vai para ela. */
  const [creating, setCreating] = useState<{ workspaceId: string | null } | null>(null)
  const [dragging, setDragging] = useState<string | null>(null)
  const { workspaces, sessions, repositories, sections, route } = state

  const needs = needsYou(workspaces, sessions).length
  // Um repositório removido não pode continuar filtrando.
  const repo = repositories.some((r) => r.id === scope) ? scope : 'all'
  const visible = repo === 'all' ? workspaces : workspaces.filter((w) => w.repositoryId === repo)

  const loose = visible.filter((w) => !sections.some((s) => s.id === w.sectionId))

  const move = (workspaceId: string, sectionId: string | null) => {
    setDragging(null)
    const w = workspaces.find((x) => x.id === workspaceId)
    if (w && w.sectionId !== sectionId) actions.setSection(workspaceId, sectionId)
  }
  const sectioned = workspaces.some((w) => w.id === dragging && sections.some((s) => s.id === w.sectionId))

  const row = (w: Workspace) => {
    const ds = displayState(w, sessions)
    const current = route.name === 'workspace' && route.id === w.id
    return (
      <div
        key={w.id}
        className="ws-row"
        draggable
        onDragStart={(e) => {
          e.dataTransfer.setData(DRAG_TYPE, w.id)
          e.dataTransfer.effectAllowed = 'move'
          // mudar o DOM dentro do próprio `dragstart` cancela o arrasto em alguns navegadores
          setTimeout(() => setDragging(w.id))
        }}
        onDragEnd={() => setDragging(null)}
      >
      <button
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
        <MoveMenu workspace={w} onNewSection={() => setCreating({ workspaceId: w.id })} />
      </div>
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

        <div className="group-label side-head">
          <span>Workspaces</span>
          <button className="icon-btn" aria-label="New section" title="New section" onClick={() => setCreating({ workspaceId: null })}>
            <FolderPlus size={14} className="icon" aria-hidden="true" />
          </button>
        </div>
        {creating && (
          <NameForm
            label="New section"
            onSave={(name) => actions.addSection(creating.workspaceId, name).then(() => setCreating(null))}
            onCancel={() => setCreating(null)}
          />
        )}

        {sections.map((section) => {
          const items = visible.filter((w) => w.sectionId === section.id)
          // Vazia só aparece sem filtro, para poder renomear ou excluir.
          if (!items.length && repo !== 'all') return null
          return (
            <SectionGroup
              key={section.id}
              section={section}
              items={items}
              open={collapsed.isOpen(section.id)}
              onToggle={() => collapsed.toggle(section.id)}
              onDropWorkspace={(id) => move(id, section.id)}
              row={row}
            />
          )
        })}

        {statusOrder.map((status) => {
          const items = loose.filter((w) => w.status === status)
          if (!items.length) return null
          return (
            <Group
              key={status}
              title={statusLabel[status]}
              count={items.length}
              open={collapsed.isOpen(status)}
              onToggle={() => collapsed.toggle(status)}
              // soltar num status tira da seção e assume o status
              onDropWorkspace={(id) => {
                move(id, null)
                if (workspaces.find((w) => w.id === id)?.status !== status) actions.setStatus(id, status)
              }}
            >
              {items.map(row)}
            </Group>
          )
        })}
        {sectioned && (
          <div
            className="drop-out"
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault()
              move(e.dataTransfer.getData(DRAG_TYPE), null)
            }}
          >
            Drop here to remove from the section
          </div>
        )}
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
