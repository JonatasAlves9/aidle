// SPDX-License-Identifier: AGPL-3.0-or-later
// Topo do painel direito: criar o pull request, ou uma faixa na cor da situação do que já existe.
// Depois do merge, o próximo passo é seguir numa branch nova (Continue) ou finalizar.
import { useEffect, useRef, useState } from 'react'
import { ArrowUp, ArrowUpRight, ChevronDown, CircleCheckBig, FastForward, GitMerge, GitPullRequest, GitPullRequestArrow } from 'lucide-react'
import { useStore } from '../state/ctx'
import { sessionsOf } from '../state/derive'
import type { PrAsk } from '../state/prRequest'
import { summary } from '../state/pr'
import type { PullRequestDto } from '../api/generated/PullRequestDto'
import type { Workspace } from '../types'

/** Um pedido ao agente de cada vez: com um turno em andamento, os botões esperam. */
function useAsk(workspaceId: string) {
  const { state, actions } = useStore()
  const [sending, setSending] = useState(false)
  const working = sessionsOf(workspaceId, state.sessions).some(
    (s) => s.state === 'running' || s.state === 'waiting_for_user',
  )
  const ask = (what: PrAsk) => {
    setSending(true)
    void actions.askPr(workspaceId, what).finally(() => setSending(false))
  }
  return { ask, wait: working || sending ? 'Wait for Claude to finish' : null }
}

function CreateButton({ workspace, blocked }: { workspace: Workspace; blocked: string | null }) {
  const { actions } = useStore()
  const { ask, wait } = useAsk(workspace.id)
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

  const disabled = !!blocked || !!wait
  const pick = (run: () => void) => () => {
    setOpen(false)
    run()
  }

  return (
    <div className="split" ref={ref}>
      <button
        className="btn split-main"
        disabled={disabled}
        title={wait ?? 'Claude commits, pushes and opens the pull request'}
        onClick={() => ask('create')}
      >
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
        <div className="menu" role="menu" data-tauri-drag-region="false">
          <button role="menuitem" disabled={disabled} onClick={pick(() => ask('draft'))}>
            Create draft PR
          </button>
          <button role="menuitem" disabled={!!blocked} onClick={pick(() => actions.draftPr(workspace.id))}>
            Add instructions first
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

type BannerProps = { workspace: Workspace; pr: PullRequestDto; uncommitted: boolean; unpushed: boolean }

function Banner({ workspace, pr, uncommitted, unpushed }: BannerProps) {
  const { actions } = useStore()
  const [continuing, setContinuing] = useState(false)
  const { ask, wait } = useAsk(workspace.id)
  const s = summary(pr)
  // O que ainda não foi para o GitHub é o primeiro passo, antes de checks e merge.
  const unsent = pr.state === 'open' && (uncommitted || unpushed)
  const text = !unsent ? s.text : uncommitted ? 'Uncommitted changes' : 'Unpushed commits'

  return (
    <div className="pr-banner" data-tone={unsent ? 'warning' : s.tone}>
      <div className="pr-ref">
        <button title="Open the pull request" onClick={() => actions.showPr(workspace.id)}>
          #{pr.number}
        </button>
        <a href={pr.url} target="_blank" rel="noreferrer" aria-label="Open on GitHub" title="Open on GitHub">
          <ArrowUpRight size={16} className="icon" aria-hidden="true" />
        </a>
      </div>
      <span className="pr-banner-text" title={text}>
        {text}
      </span>
      {unsent && (
        <button
          className="pr-action pr-action--solid"
          disabled={!!wait}
          title={wait ?? 'Claude commits what is left and pushes'}
          onClick={() => ask('push')}
        >
          <ArrowUp size={16} className="icon" aria-hidden="true" />
          {uncommitted ? 'Commit and push' : 'Push'}
        </button>
      )}
      {pr.state === 'open' && !unsent && pr.conflicts && (
        <button
          className="pr-action pr-action--solid"
          disabled={!!wait}
          title={wait ?? `Claude merges ${workspace.baseBranch} into this branch, resolves the conflicts and pushes`}
          onClick={() => ask('resolve')}
        >
          <GitMerge size={16} className="icon" aria-hidden="true" />
          Resolve conflicts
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

  if (pr)
    return (
      <Banner key={pr.number} workspace={workspace} pr={pr} uncommitted={uncommitted} unpushed={unpushed > 0} />
    )

  // Sem nada para publicar não há botão.
  if (!uncommitted && !ahead) return null
  return (
    <div className="rp-top">
      {unavailable && <span className="pr-why">{unavailable}</span>}
      <CreateButton workspace={workspace} blocked={unavailable} />
    </div>
  )
}
