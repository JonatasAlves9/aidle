// Topo do painel direito: criar o pull request, ou uma faixa na cor da situação do que já existe.
// Depois do merge, o próximo passo é seguir numa branch nova (Continue) ou finalizar.
import { useEffect, useRef, useState } from 'react'
import { ArrowUp, ArrowUpRight, ChevronDown, CircleCheckBig, FastForward, GitPullRequest, GitPullRequestArrow } from 'lucide-react'
import { useStore } from '../state/ctx'
import { summary } from '../state/pr'
import type { PullRequestDto } from '../api/generated/PullRequestDto'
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

function Banner({ workspace, pr, pending }: { workspace: Workspace; pr: PullRequestDto; pending: boolean }) {
  const { actions } = useStore()
  const [continuing, setContinuing] = useState(false)
  const s = summary(pr)
  const unsent = pr.state === 'open' && pending

  return (
    <div className="pr-banner" data-tone={s.tone}>
      <div className="pr-ref">
        <button title="Open the pull request" onClick={() => actions.showPr(workspace.id)}>
          #{pr.number}
        </button>
        <a href={pr.url} target="_blank" rel="noreferrer" aria-label="Open on GitHub" title="Open on GitHub">
          <ArrowUpRight size={16} className="icon" aria-hidden="true" />
        </a>
      </div>
      <span className="pr-banner-text" title={s.text}>
        {s.text}
      </span>
      {unsent && (
        <button
          className="pr-action pr-action--solid"
          onClick={() => actions.openDialog({ type: 'push-pr', workspaceId: workspace.id })}
        >
          <ArrowUp size={16} className="icon" aria-hidden="true" />
          Push changes
        </button>
      )}
      {/* Com algo ainda não enviado, o merge fica para depois do push. */}
      {!unsent && s.canMerge && s.tone === 'positive' && (
        <button
          className="pr-action pr-action--solid"
          onClick={() =>
            actions.openDialog({
              type: 'merge-pr',
              workspaceId: workspace.id,
              number: pr.number,
              headOid: pr.headOid,
            })
          }
        >
          <GitPullRequestArrow size={16} className="icon" aria-hidden="true" />
          Merge
        </button>
      )}
      {pr.state === 'merged' && (
        <>
          <button
            className="pr-action pr-action--dashed"
            title={`Keep working here, on a new branch from ${workspace.baseBranch}`}
            disabled={continuing}
            onClick={() => {
              setContinuing(true)
              void actions.continueWorkspace(workspace.id).finally(() => setContinuing(false))
            }}
          >
            <FastForward size={16} className="icon" aria-hidden="true" />
            {continuing ? 'Continuing…' : 'Continue'}
          </button>
          <button
            className="pr-action pr-action--solid"
            title="Remove the worktree and keep its metrics in Finished; the branch is kept"
            onClick={() => actions.openDialog({ type: 'archive', workspaceId: workspace.id })}
          >
            <CircleCheckBig size={16} className="icon" aria-hidden="true" />
            Finish
          </button>
        </>
      )}
    </div>
  )
}

export function PrBar({ workspace }: { workspace: Workspace }) {
  const { state } = useStore()
  const status = state.pulls[workspace.id]
  if (!status) return null
  const { pr, unavailable, uncommitted, unpushed, ahead } = status

  if (pr) return <Banner key={pr.number} workspace={workspace} pr={pr} pending={uncommitted || unpushed > 0} />

  // Sem nada para publicar não há botão.
  if (!uncommitted && !ahead) return null
  return (
    <div className="rp-top">
      {unavailable && <span className="pr-why">{unavailable}</span>}
      <CreateButton workspace={workspace} blocked={unavailable} />
    </div>
  )
}
