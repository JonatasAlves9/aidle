// Topo do painel direito: criar o pull request, ou o que há com o que já existe. Depois do merge,
// o próximo passo natural é arquivar o workspace.
import { useEffect, useRef, useState } from 'react'
import { Archive, ArrowUp, ChevronDown, GitPullRequest } from 'lucide-react'
import { useStore } from '../state/ctx'
import { summary } from '../state/pr'
import type { Workspace } from '../types'

function CreateButton({ workspace, blocked }: { workspace: Workspace; blocked: string | null }) {
  const { actions } = useStore()
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!open) return
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false)
    }
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    window.addEventListener('mousedown', close)
    window.addEventListener('keydown', esc)
    return () => {
      window.removeEventListener('mousedown', close)
      window.removeEventListener('keydown', esc)
    }
  }, [open])

  const create = (draft: boolean) => {
    setOpen(false)
    actions.openDialog({ type: 'create-pr', workspaceId: workspace.id, draft })
  }

  return (
    <div className="split" ref={ref}>
      <button className="btn split-main" disabled={!!blocked} onClick={() => create(false)}>
        <GitPullRequest size={16} className="icon" aria-hidden="true" />
        Create PR
      </button>
      <button
        className="btn split-caret"
        aria-label="More pull request options"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <ChevronDown size={16} className="icon" aria-hidden="true" />
      </button>
      {open && (
        <div className="menu" role="menu">
          <button role="menuitem" disabled={!!blocked} onClick={() => create(true)}>
            Create draft PR
          </button>
          <button
            role="menuitem"
            onClick={() => {
              void navigator.clipboard?.writeText(workspace.branch)
              setOpen(false)
            }}
          >
            Copy branch name
          </button>
        </div>
      )}
    </div>
  )
}

export function PrBar({ workspace }: { workspace: Workspace }) {
  const { state, actions } = useStore()
  const status = state.pulls[workspace.id]
  if (!status) return null
  const { pr, unavailable, uncommitted, unpushed, ahead } = status
  const pending = uncommitted || unpushed > 0

  if (pr) {
    const s = summary(pr)
    return (
      <div className="rp-top">
        <div className="pr-bar">
          <button className="btn btn--sm" title="Open the pull request" onClick={() => actions.showPr(workspace.id)}>
            <GitPullRequest size={14} className="icon" aria-hidden="true" />#{pr.number}
          </button>
          <span className="pr-status" data-tone={s.tone}>
            {s.text}
          </span>
        </div>
        {pr.state === 'open' && pending && (
          <button
            className="btn btn--sm btn--primary"
            onClick={() => actions.openDialog({ type: 'push-pr', workspaceId: workspace.id })}
          >
            <ArrowUp size={14} className="icon" aria-hidden="true" />
            Push changes
          </button>
        )}
        {pr.state === 'merged' && (
          <button
            className="btn btn--sm btn--primary"
            title="Remove the worktree and its sessions; the branch is kept"
            onClick={() => actions.openDialog({ type: 'archive', workspaceId: workspace.id })}
          >
            <Archive size={14} className="icon" aria-hidden="true" />
            Archive
          </button>
        )}
      </div>
    )
  }

  // Sem nada para publicar não há botão.
  if (!uncommitted && !ahead) return null
  return (
    <div className="rp-top">
      {unavailable && <span className="pr-why">{unavailable}</span>}
      <CreateButton workspace={workspace} blocked={unavailable} />
    </div>
  )
}
