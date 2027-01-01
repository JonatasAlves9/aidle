// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useState } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { Menu, X } from 'lucide-react'
import { daemonOutdated, desktop, mobileUi } from './api/connection'
import { workspaceLabel } from './api/workspaceLabel'
import { ConductorView } from './components/ConductorView'
import { Dialogs } from './components/Dialogs'
import { FinishedView } from './components/FinishedView'
import { MobileNav } from './components/MobileNav'
import { Onboarding } from './components/Onboarding'
import { Overview } from './components/Overview'
import { RoutinesView } from './components/RoutinesView'
import { BrandMark } from './components/parts'
import { SettingsView } from './components/SettingsView'
import { Sidebar } from './components/Sidebar'
import { NavControls, TitleBar } from './components/TitleBar'
import { WorkspaceView } from './components/WorkspaceView'
import { useStore } from './state/ctx'
import { mac } from './state/platform'
import { StoreProvider } from './state/store'
import { useRequirements } from './state/useRequirements'

/** Os agentes que seguram a troca do daemon; sem nenhum, só falta reabrir o app. */
function OutdatedDaemon() {
  const { state } = useStore()
  const [dismissed, setDismissed] = useState(false)
  if (dismissed) return null
  const busy = Object.values(state.sessions).filter((s) => s.state === 'running' || s.state === 'waiting_for_user')
  return (
    <div className="notice" role="status">
      <div>
        <p>
          Aidle was updated, but the previous daemon is still running, so some features won't work.{' '}
          {busy.length > 0 ? 'When these agents finish, quit Aidle and open it again:' : 'Quit Aidle and open it again.'}
        </p>
        {busy.length > 0 && (
          <ul className="notice-list">
            {busy.map((s) => (
              <li key={s.id}>
                {state.workspaces.find((w) => w.id === s.workspaceId)?.name} · {s.title ?? 'New session'}
                {s.state === 'waiting_for_user' && ' (waiting for you)'}
              </li>
            ))}
          </ul>
        )}
        <p className="muted">Open terminals close when the daemon restarts.</p>
      </div>
      <button className="icon-btn" aria-label="Dismiss" onClick={() => setDismissed(true)}>
        <X size={16} className="icon" aria-hidden="true" />
      </button>
    </div>
  )
}

function Notices() {
  const { state, actions } = useStore()
  const offline = state.connection === 'offline'
  if (!offline && !state.error && !daemonOutdated) return null
  return (
    <div className="notices">
      {daemonOutdated && <OutdatedDaemon />}
      {offline && (
        <div className="notice" role="status">
          {desktop ? (
            <span>Lost the connection to the daemon. Starting it again…</span>
          ) : (
            <span>
              Can't reach the daemon. Start it with <code>cargo run -p aidle-daemon</code>. Retrying…
            </span>
          )}
        </div>
      )}
      {state.error && (
        <div className="notice" data-tone="negative" role="alert">
          <span>{state.error}</span>
          <button className="icon-btn" aria-label="Dismiss" onClick={actions.dismissError}>
            <X size={16} className="icon" aria-hidden="true" />
          </button>
        </div>
      )}
    </div>
  )
}

/** No app do macOS os botões da janela ficam sobre a UI; em tela cheia eles somem. */
function useWindowButtons() {
  useEffect(() => {
    if (!desktop || !mac) return
    const win = getCurrentWindow()
    const update = () =>
      void win.isFullscreen().then((full) => {
        document.documentElement.dataset.titlebar = full ? 'full' : 'inset'
      })
    document.documentElement.dataset.titlebar = 'inset'
    const listening = win.onResized(update)
    update()
    return () => void listening.then((stop) => stop())
  }, [])
}

/** O título da barra de cima no celular: onde você está. */
function screenTitle(route: ReturnType<typeof useStore>['state']['route'], workspaces: { id: string; name: string; title: string | null }[]) {
  switch (route.name) {
    case 'workspace': {
      const w = workspaces.find((x) => x.id === route.id)
      return w ? workspaceLabel(w) : 'Workspace'
    }
    case 'conductor':
      return 'Maestro'
    case 'routines':
      return 'Routines'
    case 'finished':
      return 'Finished'
    default:
      return 'Overview'
  }
}

function Shell() {
  const { state, actions } = useStore()
  const { route, workspaces } = state
  const workspace = route.name === 'workspace' ? workspaces.find((w) => w.id === route.id) : undefined

  useWindowButtons()
  const setup = useRequirements()
  const [skippedSetup, setSkippedSetup] = useState(false)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(mac ? e.metaKey : e.ctrlKey)) return
      // Fora do macOS, Ctrl+B e companhia são do shell quando o foco está no terminal.
      if (!mac && (e.target as Element).closest?.('.xterm')) return
      const run =
        e.key === ','
          ? () => actions.go({ name: 'settings', section: 'general' })
          : e.code === 'KeyK'
            ? () => actions.openDialog({ type: 'search' })
            : e.code === 'KeyB'
            ? () => actions.togglePanel(e.altKey ? 'right' : 'left')
            : e.key === '['
              ? () => actions.travel(-1)
              : e.key === ']'
                ? () => actions.travel(1)
                : null
      if (!run) return
      e.preventDefault()
      run()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [actions])

  if (setup.requirements?.ready === false && !skippedSetup)
    return (
      <>
        <Onboarding
          requirements={setup.requirements}
          checking={setup.checking}
          error={setup.error}
          onCheck={setup.check}
          onSkip={() => setSkippedSetup(true)}
        />
        <Notices />
      </>
    )

  if (route.name === 'settings')
    return (
      <>
        <SettingsView section={route.section} />
        <Dialogs />
        <Notices />
      </>
    )

  return (
    <div className="app" data-left={state.panels.left}>
      <Sidebar />
      {state.sidebarOpen && <div className="scrim-nav" onClick={() => actions.openSidebar(false)} />}
      <div className="main">
        <div className="topbar">
          <button className="icon-btn" aria-label="Open navigation" onClick={() => actions.openSidebar(true)}>
            <Menu size={18} className="icon" aria-hidden="true" />
          </button>
          {mobileUi ? (
            <strong className="topbar-title">{screenTitle(route, workspaces)}</strong>
          ) : (
            <>
              <BrandMark size={20} />
              <strong>Aidle</strong>
            </>
          )}
        </div>
        {/* A tela do workspace tem a própria barra, com título e controles. */}
        {!workspace && route.name !== 'conductor' && <TitleBar className="plain">{!state.panels.left && <NavControls />}</TitleBar>}
        {!state.loaded ? (
          <div className="canvas">
            <p className="muted">Connecting to the daemon…</p>
          </div>
        ) : route.name === 'conductor' ? (
          <ConductorView />
        ) : route.name === 'routines' ? (
          <RoutinesView />
        ) : route.name === 'finished' ? (
          <FinishedView id={route.id} celebrate={route.celebrate} />
        ) : workspace ? (
          <WorkspaceView key={workspace.id} workspace={workspace} />
        ) : (
          <Overview />
        )}
      </div>
      {mobileUi && <MobileNav />}
      <Dialogs />
      <Notices />
    </div>
  )
}

export default function App() {
  return (
    <StoreProvider>
      <Shell />
    </StoreProvider>
  )
}
