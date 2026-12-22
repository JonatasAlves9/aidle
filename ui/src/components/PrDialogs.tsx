// SPDX-License-Identifier: AGPL-3.0-or-later
// O merge pede confirmação. Criar o PR e enviar mudanças são pedidos ao agente (state/prRequest.ts).
import { useState } from 'react'
import { pulls } from '../api/client'
import type { MergeBody } from '../api/generated/MergeBody'
import { useStore } from '../state/ctx'
import { useSubmit } from '../state/useSubmit'
import { Actions, Modal } from './dialog'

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
