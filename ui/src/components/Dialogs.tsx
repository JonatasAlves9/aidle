// SPDX-License-Identifier: AGPL-3.0-or-later
import { workspaceLabel } from '../api/workspaceLabel'
import { useState } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { FolderOpen } from 'lucide-react'
import { desktop } from '../api/connection'
import { useStore } from '../state/ctx'
import { NEW_SESSION, plural } from '../state/format'
import { useBranches } from '../state/useBranches'
import { useSubmit } from '../state/useSubmit'
import { Actions, Modal } from './dialog'
import { AddMcpServer } from './Mcp'
import { MergePr } from './PrDialogs'
import { RoutineDialog } from './RoutineDialog'
import { SearchDialog } from './Search'

function AddRepository() {
  const { actions } = useStore()
  const [path, setPath] = useState('')
  const { busy, error, run } = useSubmit()
  const value = path.trim()
  const add = (folder: string) => run(() => actions.addRepository(folder))
  // Só no app: o seletor de pastas do sistema. Escolher já adiciona.
  const choose = async () => {
    const folder = await open({ directory: true, title: 'Add repository' })
    if (!folder) return
    setPath(folder)
    void add(folder)
  }
  return (
    <Modal title="Add repository" onSubmit={() => value && add(value)}>
      <p className="muted" style={{ marginTop: 4 }}>
        A git repository on this computer. Aidle creates worktrees from it and never changes your checkout.
      </p>
      {desktop && (
        <button type="button" className="btn folder-pick" autoFocus disabled={busy} onClick={() => void choose()}>
          <FolderOpen size={16} className="icon" aria-hidden="true" />
          Choose folder…
        </button>
      )}
      <label className="field">
        <span>{desktop ? 'Or type a path' : 'Path'}</span>
        <input
          value={path}
          onChange={(e) => setPath(e.target.value)}
          placeholder="/Users/you/code/project"
          autoFocus={!desktop}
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
  // o repositório vazio das rotinas não é a escolha esperada aqui
  const [repoId, setRepoId] = useState((repositories.find((r) => r.name !== 'Routines') ?? repositories[0])?.id ?? '')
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
  const complete = workspace.pullRequest?.state === 'merged' || workspace.status === 'done'
  const verb = complete ? 'Finish' : 'Archive'
  const doing = complete ? 'Finishing…' : 'Archiving…'
  return (
    <Modal title={`${verb} ${workspaceLabel(workspace)}?`} onSubmit={() => run(() => actions.archiveWorkspace(workspaceId, dirty))}>
      <p className="muted" style={{ marginTop: 4 }}>
        Removes the worktree and the conversations from Aidle. Session names, tokens and cost stay in Finished. The
        branch <code>{workspace.branch}</code> is kept, with its commits.
      </p>
      <p className="muted mono" style={{ marginTop: 8, wordBreak: 'break-all' }}>
        {workspace.path}
      </p>
      {error && <p className="form-error">{error.text}</p>}
      {dirty && <p className="form-error">Going ahead deletes those uncommitted changes for good.</p>}
      <Actions>
        {!complete && (
          <button
            type="button"
            className="btn"
            title="Archive and mark as done, even without a merged pull request"
            disabled={busy}
            onClick={() => run(() => actions.archiveWorkspace(workspaceId, dirty, true))}
          >
            {dirty ? 'Discard changes and finish' : 'Archive as done'}
          </button>
        )}
        <button type="submit" className="btn btn--primary" disabled={busy}>
          {busy ? doing : dirty ? `Discard changes and ${verb.toLowerCase()}` : verb}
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
  if (dialog.type === 'add-mcp') return <AddMcpServer workspaceId={dialog.workspaceId} />
  if (dialog.type === 'search') return <SearchDialog />
  if (dialog.type === 'repository') return <AddRepository />
  if (dialog.type === 'routine') return <RoutineDialog routine={dialog.routine} />
  if (dialog.type === 'archive') return <Archive workspaceId={dialog.workspaceId} />
  if (dialog.type === 'merge-pr')
    return <MergePr workspaceId={dialog.workspaceId} number={dialog.number} headOid={dialog.headOid} />
  if (dialog.type === 'delete-session')
    return <DeleteSession sessionId={dialog.sessionId} messages={dialog.messages} />
  // Sem repositório não há o que criar: começa por registrar um.
  return state.repositories.length ? <NewWorkspace /> : <AddRepository />
}
