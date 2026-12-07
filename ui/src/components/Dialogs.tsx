import { useEffect, useState, type FormEvent, type ReactNode } from 'react'
import { ApiError } from '../api/client'
import { useStore } from '../state/ctx'
import { message, NEW_SESSION, plural } from '../state/format'
import { useBranches } from '../state/useBranches'

function Modal({ title, onSubmit, children }: { title: string; onSubmit: () => void; children: ReactNode }) {
  const { actions } = useStore()
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && actions.openDialog(null)
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [actions])
  const submit = (e: FormEvent) => {
    e.preventDefault()
    onSubmit()
  }
  return (
    <div className="scrim" onMouseDown={(e) => e.target === e.currentTarget && actions.openDialog(null)}>
      <form className="dialog" role="dialog" aria-modal="true" aria-label={title} onSubmit={submit}>
        <h2>{title}</h2>
        {children}
      </form>
    </div>
  )
}

/** Roda uma ação do formulário: trava o botão e guarda o erro para mostrar ali mesmo. */
function useSubmit() {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<{ text: string; status: number } | null>(null)
  const run = (action: () => Promise<void>) => {
    setBusy(true)
    setError(null)
    action().then(
      () => setBusy(false),
      (e) => {
        setBusy(false)
        setError({ text: message(e), status: e instanceof ApiError ? e.status : 0 })
      },
    )
  }
  return { busy, error, run }
}

function Actions({ children }: { children: ReactNode }) {
  const { actions } = useStore()
  return (
    <div className="dialog-actions">
      <button type="button" className="btn" onClick={() => actions.openDialog(null)}>
        Cancel
      </button>
      {children}
    </div>
  )
}

function AddRepository() {
  const { actions } = useStore()
  const [path, setPath] = useState('')
  const { busy, error, run } = useSubmit()
  const value = path.trim()
  return (
    <Modal title="Add repository" onSubmit={() => value && run(() => actions.addRepository(value))}>
      <p className="muted" style={{ marginTop: 4 }}>
        A git repository on this computer. Aidle creates worktrees from it and never changes your checkout.
      </p>
      <label className="field">
        <span>Path</span>
        <input
          value={path}
          onChange={(e) => setPath(e.target.value)}
          placeholder="/Users/you/code/project"
          autoFocus
          spellCheck={false}
        />
        <small>Absolute path. In Finder, ⌥⌘C copies it.</small>
      </label>
      {error && <p className="form-error">{error.text}</p>}
      <Actions>
        <button type="submit" className="btn btn--primary" disabled={!value || busy}>
          {busy ? 'Adding…' : 'Add repository'}
        </button>
      </Actions>
    </Modal>
  )
}

const NAME = /^[A-Za-z0-9_-]([A-Za-z0-9._-]{0,62}[A-Za-z0-9_-])?$/

function NewWorkspace() {
  const { state, actions } = useStore()
  const { repositories } = state
  const [repoId, setRepoId] = useState(repositories[0]?.id ?? '')
  const [name, setName] = useState('')
  const [base, setBase] = useState('')
  const [branch, setBranch] = useState('')
  const { busy, error, run } = useSubmit()

  const repo = repositories.find((r) => r.id === repoId)
  const selectedBase = base || repo?.defaultBranch || ''
  const branches = useBranches(repoId, selectedBase)
  const clean = name.trim()
  const invalid = !!clean && !NAME.test(clean)

  const submit = () => {
    if (!repo || invalid) return
    run(() =>
      actions.createWorkspace({
        repositoryId: repo.id,
        name: clean || undefined,
        baseBranch: base.trim() || undefined,
        branch: branch.trim() || undefined,
      }),
    )
  }

  return (
    <Modal title="New workspace" onSubmit={submit}>
      <p className="muted" style={{ marginTop: 4 }}>
        A new git worktree and branch. Claude works there without touching your other checkouts.
      </p>

      <label className="field">
        <span>Repository</span>
        <select
          value={repoId}
          onChange={(e) => {
            setRepoId(e.target.value)
            setBase('')
          }}
        >
          {repositories.map((r) => (
            <option key={r.id} value={r.id}>
              {r.name}
            </option>
          ))}
        </select>
        <small>{repo?.path}</small>
      </label>

      <label className="field">
        <span>Name</span>
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="Leave empty to pick a city"
          autoFocus
          spellCheck={false}
        />
        {invalid && (
          <small style={{ color: 'var(--negative)' }}>
            Use letters, digits, dot, dash or underscore (up to 64, no dot at the ends).
          </small>
        )}
      </label>

      <label className="field">
        <span>Base branch</span>
        <select value={selectedBase} onChange={(e) => setBase(e.target.value)}>
          {branches.map((b) => (
            <option key={b}>{b}</option>
          ))}
        </select>
      </label>

      <label className="field">
        <span>New branch</span>
        <input
          value={branch}
          onChange={(e) => setBranch(e.target.value)}
          placeholder={`aidle/${clean || '<name>'}`}
          spellCheck={false}
        />
      </label>

      {error && <p className="form-error">{error.text}</p>}
      <Actions>
        <button type="submit" className="btn btn--primary" disabled={!repo || invalid || busy}>
          {busy ? 'Creating…' : 'Create workspace'}
        </button>
      </Actions>
    </Modal>
  )
}

function Archive({ workspaceId }: { workspaceId: string }) {
  const { state, actions } = useStore()
  const workspace = state.workspaces.find((w) => w.id === workspaceId)
  const { busy, error, run } = useSubmit()
  // O daemon recusa (409) quando há alterações não commitadas: só então oferecemos descartar.
  const dirty = error?.status === 409
  if (!workspace) return null
  return (
    <Modal title={`Archive ${workspace.name}?`} onSubmit={() => run(() => actions.archiveWorkspace(workspaceId, dirty))}>
      <p className="muted" style={{ marginTop: 4 }}>
        Removes the worktree and its sessions from Aidle. The branch <code>{workspace.branch}</code> is kept, with its
        commits.
      </p>
      <p className="muted mono" style={{ marginTop: 8, wordBreak: 'break-all' }}>
        {workspace.path}
      </p>
      {error && <p className="form-error">{error.text}</p>}
      {dirty && <p className="form-error">Archiving anyway deletes those uncommitted changes for good.</p>}
      <Actions>
        <button type="submit" className="btn btn--primary" disabled={busy}>
          {busy ? 'Archiving…' : dirty ? 'Discard changes and archive' : 'Archive'}
        </button>
      </Actions>
    </Modal>
  )
}

function DeleteSession({ sessionId, messages }: { sessionId: string; messages: number }) {
  const { state, actions } = useStore()
  const session = state.sessions[sessionId]
  const { busy, error, run } = useSubmit()
  if (!session) return null
  return (
    <Modal title="Delete this session?" onSubmit={() => run(() => actions.deleteSession(sessionId))}>
      <p className="muted" style={{ marginTop: 4 }}>
        <strong>{session.title ?? NEW_SESSION}</strong> and its {plural(messages, 'message')} are removed from Aidle
        for good{session.state === 'running' || session.state === 'waiting_for_user' ? ', and its agent is stopped' : ''}.
        Files it changed in the workspace stay as they are.
      </p>
      {error && <p className="form-error">{error.text}</p>}
      <Actions>
        <button type="submit" className="btn btn--primary" disabled={busy}>
          {busy ? 'Deleting…' : 'Delete session'}
        </button>
      </Actions>
    </Modal>
  )
}

export function Dialogs() {
  const { state } = useStore()
  const { dialog } = state
  if (!dialog) return null
  if (dialog.type === 'repository') return <AddRepository />
  if (dialog.type === 'archive') return <Archive workspaceId={dialog.workspaceId} />
  if (dialog.type === 'delete-session')
    return <DeleteSession sessionId={dialog.sessionId} messages={dialog.messages} />
  // Sem repositório não há o que criar: começa por registrar um.
  return state.repositories.length ? <NewWorkspace /> : <AddRepository />
}
