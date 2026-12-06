import { Menu } from 'lucide-react'
import { NewWorkspaceDialog } from './components/NewWorkspaceDialog'
import { Overview } from './components/Overview'
import { BrandMark } from './components/parts'
import { Sidebar } from './components/Sidebar'
import { WorkspaceView } from './components/WorkspaceView'
import { useStore } from './state/ctx'
import { StoreProvider } from './state/store'

function Shell() {
  const { state, actions } = useStore()
  const { route, workspaces } = state
  const workspace = route.name === 'workspace' ? workspaces.find((w) => w.id === route.id) : undefined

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
        {workspace ? <WorkspaceView key={workspace.id} workspace={workspace} /> : <Overview />}
      </div>
      {state.dialogOpen && <NewWorkspaceDialog />}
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
