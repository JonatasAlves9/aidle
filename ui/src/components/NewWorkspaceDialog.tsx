import { useEffect, useState, type FormEvent } from 'react'
import { repos } from '../mock/data'
import { useStore } from '../state/ctx'

const SUGGESTED = ['nairobi', 'oslo', 'porto', 'quito', 'hanoi', 'accra', 'split']

export function NewWorkspaceDialog() {
  const { state, actions } = useStore()
  const taken = new Set(state.workspaces.map((w) => w.id))
  const [repoId, setRepoId] = useState(repos[0].id)
  const [name, setName] = useState(() => SUGGESTED.find((n) => !taken.has(n)) ?? 'workspace')
  const [base, setBase] = useState(state.settings.repos[repos[0].id]?.base ?? state.settings.defaultBase)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && actions.openDialog(false)
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [actions])

  const clean = name.trim().toLowerCase().replace(/[^a-z0-9-]+/g, '-')
  const clash = taken.has(clean)
  const repoName = repos.find((r) => r.id === repoId)?.name ?? repoId

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (!clean || clash) return
    actions.createWorkspace(repoId, clean, base)
  }

  return (
    <div className="scrim" onMouseDown={(e) => e.target === e.currentTarget && actions.openDialog(false)}>
      <form className="dialog" role="dialog" aria-modal="true" aria-labelledby="nw-h" onSubmit={submit}>
        <h2 id="nw-h">New workspace</h2>
        <p className="muted" style={{ marginTop: 4 }}>
          A new git worktree and branch. Claude works there without touching your other checkouts.
        </p>

        <label className="field">
          <span>Repository</span>
          <select
            value={repoId}
            onChange={(e) => {
              setRepoId(e.target.value)
              setBase(state.settings.repos[e.target.value]?.base ?? state.settings.defaultBase)
            }}
          >
            {repos.map((r) => (
              <option key={r.id} value={r.id}>
                {r.name}
              </option>
            ))}
          </select>
        </label>

        <label className="field">
          <span>Name</span>
          <input value={name} onChange={(e) => setName(e.target.value)} autoFocus spellCheck={false} />
          <small>
            ~/aidle/workspaces/{repoName}/{clean || '…'}
          </small>
          {clash && (
            <small style={{ color: 'var(--negative)' }}>A workspace named {clean} already exists.</small>
          )}
        </label>

        <label className="field">
          <span>Base branch</span>
          <select value={base} onChange={(e) => setBase(e.target.value)}>
            <option>main</option>
            <option>develop</option>
          </select>
        </label>

        <div className="dialog-actions">
          <button type="button" className="btn" onClick={() => actions.openDialog(false)}>
            Cancel
          </button>
          <button type="submit" className="btn btn--primary" disabled={!clean || clash}>
            Create workspace
          </button>
        </div>
      </form>
    </div>
  )
}
