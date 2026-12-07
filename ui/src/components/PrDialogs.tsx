// Criar o PR, enviar mudanças e fazer o merge: tudo que sai da máquina pede confirmação.
import { useState } from 'react'
import { pulls } from '../api/client'
import type { MergeBody } from '../api/generated/MergeBody'
import { useStore } from '../state/ctx'
import { useSubmit } from '../state/useSubmit'
import { Actions, Modal } from './dialog'

/** `corrige-login` → `Corrige login`. */
const humanize = (name: string) => {
  const text = name.replace(/[-_]+/g, ' ').trim()
  return text.charAt(0).toUpperCase() + text.slice(1)
}

export function CreatePr({ workspaceId, draft: startDraft }: { workspaceId: string; draft: boolean }) {
  const { state, actions } = useStore()
  const workspace = state.workspaces.find((w) => w.id === workspaceId)
  const status = state.pulls[workspaceId]
  const [title, setTitle] = useState(() => humanize(workspace?.name ?? ''))
  const [body, setBody] = useState('')
  const [draft, setDraft] = useState(startDraft)
  const { busy, error, run } = useSubmit()
  if (!workspace) return null

  const submit = () =>
    run(async () => {
      actions.setPull(workspaceId, await pulls.create(workspaceId, { title, body, draft }))
      actions.openDialog(null)
      actions.showPr(workspaceId)
    })

  return (
    <Modal title="Create pull request" onSubmit={submit}>
      <label className="field">
        <span>Title</span>
        <input autoFocus value={title} onChange={(e) => setTitle(e.target.value)} />
      </label>
      <label className="field">
        <span>Description</span>
        <textarea rows={5} value={body} onChange={(e) => setBody(e.target.value)} />
      </label>
      <label className="field-check">
        <input type="checkbox" checked={draft} onChange={(e) => setDraft(e.target.checked)} />
        Open as draft
      </label>
      <p className="muted">
        {status?.uncommitted && <>Uncommitted changes are committed with this title. </>}
        <span className="mono">{workspace.branch}</span> is pushed to <span className="mono">origin</span> and the pull
        request targets <span className="mono">{workspace.baseBranch}</span>.
      </p>
      {error && <p className="form-error">{error.text}</p>}
      <Actions>
        <button type="submit" className="btn btn--primary" disabled={busy || !title.trim()}>
          {draft ? 'Create draft PR' : 'Create pull request'}
        </button>
      </Actions>
    </Modal>
  )
}

export function PushPr({ workspaceId }: { workspaceId: string }) {
  const { state, actions } = useStore()
  const workspace = state.workspaces.find((w) => w.id === workspaceId)
  const status = state.pulls[workspaceId]
  const [message, setMessage] = useState('Update')
  const { busy, error, run } = useSubmit()
  if (!workspace) return null

  const submit = () =>
    run(async () => {
      actions.setPull(workspaceId, await pulls.push(workspaceId, message))
      actions.openDialog(null)
    })

  return (
    <Modal title="Push changes" onSubmit={submit}>
      {status?.uncommitted ? (
        <label className="field">
          <span>Commit message</span>
          <input autoFocus value={message} onChange={(e) => setMessage(e.target.value)} />
        </label>
      ) : (
        <p className="muted">There is nothing to commit; the commits already made are pushed.</p>
      )}
      <p className="muted">
        <span className="mono">{workspace.branch}</span> is pushed to <span className="mono">origin</span>.
      </p>
      {error && <p className="form-error">{error.text}</p>}
      <Actions>
        <button type="submit" className="btn btn--primary" disabled={busy || !message.trim()}>
          Push
        </button>
      </Actions>
    </Modal>
  )
}

export function MergePr({ workspaceId, number, headOid }: { workspaceId: string; number: number; headOid: string }) {
  const { state, actions } = useStore()
  const [method, setMethod] = useState<MergeBody['method']>('squash')
  const { busy, error, run } = useSubmit()
  const base = state.workspaces.find((w) => w.id === workspaceId)?.baseBranch

  const submit = () =>
    run(async () => {
      actions.setPull(workspaceId, await pulls.merge(workspaceId, { method, headOid }))
      actions.openDialog(null)
    })

  return (
    <Modal title={`Merge #${number}?`} onSubmit={submit}>
      <label className="field">
        <span>Method</span>
        <select value={method} onChange={(e) => setMethod(e.target.value as MergeBody['method'])}>
          <option value="squash">Squash and merge</option>
          <option value="merge">Create a merge commit</option>
          <option value="rebase">Rebase and merge</option>
        </select>
      </label>
      <p className="muted">
        This merges into <span className="mono">{base}</span> on GitHub. The branch is not deleted.
      </p>
      {error && <p className="form-error">{error.text}</p>}
      <Actions>
        <button type="submit" className="btn btn--primary" disabled={busy}>
          Merge
        </button>
      </Actions>
    </Modal>
  )
}
