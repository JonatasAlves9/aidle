import { useEffect, useState } from 'react'
import { Menu, X } from 'lucide-react'
import { daemonOutdated, desktop } from './api/connection'
import { Dialogs } from './components/Dialogs'
import { FinishedView } from './components/FinishedView'
import { Overview } from './components/Overview'
import { BrandMark } from './components/parts'
import { SettingsView } from './components/SettingsView'
import { Sidebar } from './components/Sidebar'
import { WorkspaceView } from './components/WorkspaceView'
import { useStore } from './state/ctx'
import { StoreProvider } from './state/store'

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

function Shell() {
  const { state, actions } = useStore()
  const { route, workspaces } = state
  const workspace = route.name === 'workspace' ? workspaces.find((w) => w.id === route.id) : undefined

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === ',') {
        e.preventDefault()
        actions.go({ name: 'settings', section: 'general' })
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [actions])

  if (route.name === 'settings')
    return (
      <>
        <SettingsView section={route.section} />
        <Dialogs />
        <Notices />
      </>
    )

  return (
    <div className="app">
      <Sidebar />
      {state.sidebarOpen && <div className="scrim-nav" onClick={() => actions.openSidebar(false)} />}
      <div className="main">
        <div className="topbar">
          <button className="icon-btn" aria-label="Open navigation" onClick={() => actions.openSidebar(true)}>
            <Menu size={18} className="icon" aria-hidden="true" />
          </button>
          <BrandMark size={20} />
          <strong>Aidle</strong>
        </div>
        {!state.loaded ? (
          <div className="canvas">
            <p className="muted">Connecting to the daemon…</p>
          </div>
        ) : route.name === 'finished' ? (
          <FinishedView id={route.id} celebrate={route.celebrate} />
        ) : workspace ? (
          <WorkspaceView key={workspace.id} workspace={workspace} />
        ) : (
          <Overview />
        )}
      </div>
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
