// SPDX-License-Identifier: AGPL-3.0-or-later
import { workspaceLabel } from '../api/workspaceLabel'
import { useEffect, useState } from 'react'
import { CalendarClock, CircleCheckBig, FolderPlus, LayoutDashboard, MessagesSquare, Moon, Plus, Search, Settings, Sun } from 'lucide-react'
import { displayState, needsYou, repoName, statusLabel, statusOrder, type DisplayState } from '../state/derive'
import { useStore } from '../state/ctx'
import { clearUnread, useUnread } from '../state/unread'
import { DRAG_TYPE, useCollapsed, useGroupBy, useRepoScope } from '../state/groups'
import type { Workspace } from '../types'
import { BrandMark, StateIcon } from './parts'
import { Resizer } from './Resizer'
import { SIDEBAR } from '../state/panelWidth'
import { shortcut } from '../state/platform'
import { Group, MoveMenu, NameForm, SectionGroup } from './Sections'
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
  const scope = useRepoScope()
  const collapsed = useCollapsed()
  const groupBy = useGroupBy()
  const unread = useUnread()
  /** Nomeando uma seção nova; com `workspaceId`, ele vai para ela. */
  const [creating, setCreating] = useState<{ workspaceId: string | null } | null>(null)
  const { workspaces, sessions, repositories, sections, route, conductor } = state
  // A conversa do conductor não está na lista: a entrada dele é o único lugar que mostra o estado.
  const conductorSession = conductor && sessions[conductor.sessionId]

  // Abrir o workspace (com a janela em foco) conta como ter visto a resposta.
  const openId = route.name === 'workspace' ? route.id : null
  useEffect(() => {
    if (!openId) return
    const seen = () => document.hasFocus() && clearUnread(openId)
    seen()
    window.addEventListener('focus', seen)
    return () => window.removeEventListener('focus', seen)
  }, [openId, unread])

  const needs = needsYou(workspaces, sessions, conductor).length
  // Repositórios removidos não podem continuar filtrando; vazio significa todos.
  const selected = scope.selected.filter((id) => repositories.some((r) => r.id === id))
  const filtering = selected.length > 0
  const visible = filtering ? workspaces.filter((w) => selected.includes(w.repositoryId)) : workspaces
  const showRepo = repositories.length > 1 && (!filtering || selected.length > 1)

  // Quem precisa de você sobe para o topo e não se repete nos grupos abaixo.
  const attention = visible.filter((w) => ['waiting', 'failed'].includes(displayState(w, sessions)))
  const rest = visible.filter((w) => !attention.includes(w))

  const move = (workspaceId: string, sectionId: string | null) => {
    const w = workspaces.find((x) => x.id === workspaceId)
    if (w && w.sectionId !== sectionId) actions.setSection(workspaceId, sectionId)
  }
  const noFolder = rest.filter((w) => !sections.some((x) => x.id === w.sectionId))
  const sectionName = (w: Workspace) => sections.find((x) => x.id === w.sectionId)?.name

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
        }}
      >
      <button
        className="ws-item"
        data-state={ds}
        data-unread={unread.includes(w.id) || undefined}
        aria-current={current ? 'page' : undefined}
        onClick={() => actions.go({ name: 'workspace', id: w.id })}
      >
        <span className="ws-icon">
          <StateIcon state={ds} done={w.status === 'done'} />
        </span>
        <span className="ws-name">{workspaceLabel(w)}</span>
        <span className="ws-state mono">
          {unread.includes(w.id) && <span className="ws-unread" role="img" aria-label="Finished, not viewed yet" title="Finished, not viewed yet" />}
          {shortState[ds] || (w.pullRequest ? `#${w.pullRequest.number}` : '')}
        </span>
        <span className="ws-sub">
          {conductor && w.parentSessionId && <span className="ws-from">from {conductor.name} · </span>}
          {groupBy.value === 'status' && sectionName(w) ? `${sectionName(w)} · ` : ''}
          {showRepo ? `${repoName(repositories, w.repositoryId)} · ` : ''}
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

      {repositories.length > 1 && (
        <div className="scope" role="group" aria-label="Repositories">
          <button className="chip" aria-pressed={!filtering} onClick={() => scope.set([])}>
            All
          </button>
          {repositories.map((r) => (
            <button
              key={r.id}
              className="chip"
              aria-pressed={selected.includes(r.id)}
              title={selected.includes(r.id) ? `Hide ${r.name}` : `Show ${r.name}`}
              onClick={() => scope.set(selected.includes(r.id) ? selected.filter((x) => x !== r.id) : [...selected, r.id])}
            >
              {r.name}
            </button>
          ))}
        </div>
      )}

      <div className="sidebar-scroll">
        <button
          className="nav-item"
          aria-current={route.name === 'conductor' ? 'page' : undefined}
          onClick={() => actions.go({ name: 'conductor' })}
        >
          <MessagesSquare size={16} className="icon" aria-hidden="true" />
          {conductor?.name ?? 'Conductor'}
          {(conductorSession?.state === 'running' || conductorSession?.state === 'waiting_for_user') && (
            <span className="nav-state">
              <StateIcon state={conductorSession.state === 'running' ? 'running' : 'waiting'} />
            </span>
          )}
        </button>

        <button className="nav-item" title={`Search conversations (${shortcut('K')})`} onClick={() => actions.openDialog({ type: 'search' })}>
          <Search size={16} className="icon" aria-hidden="true" />
          Search
          <kbd className="nav-kbd">{shortcut('K')}</kbd>
        </button>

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
          <div className="group-switch" role="group" aria-label="Group by">
            {(['status', 'folder'] as const).map((v) => (
              <button key={v} aria-pressed={groupBy.value === v} onClick={() => groupBy.set(v)}>
                {v === 'status' ? 'Status' : 'Folders'}
              </button>
            ))}
          </div>
          {groupBy.value === 'folder' && (
            <button className="icon-btn" aria-label="New folder" title="New folder" onClick={() => setCreating({ workspaceId: null })}>
              <FolderPlus size={14} className="icon" aria-hidden="true" />
            </button>
          )}
        </div>
        {creating && (
          <NameForm
            label="New folder"
            onSave={(name) => actions.addSection(creating.workspaceId, name).then(() => setCreating(null))}
            onCancel={() => setCreating(null)}
          />
        )}

        {attention.length > 0 && (
          <Group
            title="Needs you"
            count={attention.length}
            open={collapsed.isOpen('attention')}
            onToggle={() => collapsed.toggle('attention')}
            onDropWorkspace={() => {}}
            attention
          >
            {attention.map(row)}
          </Group>
        )}

        {groupBy.value === 'status' ? (
          statusOrder.map((status) => {
            const items = rest.filter((w) => w.status === status)
            if (!items.length) return null
            // Done começa recolhido (a chave guarda quando está aberto): o histórico está em Finished.
            const key = status === 'done' ? 'open:done' : status
            const open = status === 'done' ? !collapsed.isOpen(key) : collapsed.isOpen(key)
            return (
              <Group
                key={status}
                title={statusLabel[status]}
                count={items.length}
                open={open}
                onToggle={() => collapsed.toggle(key)}
                onDropWorkspace={(id) => {
                  if (workspaces.find((w) => w.id === id)?.status !== status) actions.setStatus(id, status)
                }}
              >
                {items.map(row)}
              </Group>
            )
          })
        ) : (
          <>
            {sections.map((section) => {
              const items = rest.filter((w) => w.sectionId === section.id)
              // Vazia só aparece sem filtro, para poder renomear ou excluir.
              if (!items.length && filtering) return null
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
            {noFolder.length > 0 && (
              <Group
                title="No folder"
                count={noFolder.length}
                open={collapsed.isOpen('nofolder')}
                onToggle={() => collapsed.toggle('nofolder')}
                onDropWorkspace={(id) => move(id, null)}
              >
                {noFolder.map(row)}
              </Group>
            )}
          </>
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
