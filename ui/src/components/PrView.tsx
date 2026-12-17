// SPDX-License-Identifier: AGPL-3.0-or-later
// Aba "PR #n": estado, checks, merge, descrição e commits.
import { useState } from 'react'
import {
  Check,
  ChevronDown,
  ChevronRight,
  CircleAlert,
  CircleDot,
  CircleSlash,
  ExternalLink,
  GitBranch,
  GitMerge,
  LoaderCircle,
  X,
} from 'lucide-react'
import type { CheckDto } from '../api/generated/CheckDto'
import { useStore } from '../state/ctx'
import { checksText, summary } from '../state/pr'
import type { Workspace } from '../types'
import { Markdown } from './Markdown'

function CheckIcon({ state }: { state: CheckDto['state'] }) {
  const props = { size: 14, className: 'icon', role: 'img' as const, 'aria-label': state }
  if (state === 'success') return <Check {...props} stroke="var(--positive)" />
  if (state === 'failure') return <X {...props} stroke="var(--negative)" />
  if (state === 'skipped') return <CircleSlash {...props} stroke="var(--faint)" />
  return <LoaderCircle {...props} className="icon spin" stroke="var(--warning)" />
}

export function PrView({ workspace }: { workspace: Workspace }) {
  const { state, actions } = useStore()
  const [runs, setRuns] = useState(false)
  const status = state.pulls[workspace.id]
  const pr = status?.pr
  if (!pr)
    return (
      <div className="file-scroll">
        <p className="file-note">{status?.unavailable ?? 'Loading the pull request…'}</p>
      </div>
    )

  const s = summary(pr)
  const Icon = pr.state === 'merged' ? GitMerge : s.canMerge ? CircleDot : CircleAlert

  return (
    <div className="file-scroll">
      <div className="pr-view">
        <header className="pr-head">
          <h2 className="pr-title">
            {pr.title} <span className="faint">#{pr.number}</span>
          </h2>
          <a className="btn btn--sm" href={pr.url} target="_blank" rel="noreferrer">
            <ExternalLink size={14} className="icon" aria-hidden="true" />
            GitHub
          </a>
        </header>

        <dl className="pr-table">
          <div>
            <dt>Branch</dt>
            <dd className="mono">
              <GitBranch size={14} className="icon" aria-hidden="true" />
              {workspace.branch} → {workspace.baseBranch}
            </dd>
          </div>
          <div>
            <dt>Review</dt>
            <dd>
              {pr.review === 'approved' && <span>Approved</span>}
              {pr.reviewers.length > 0 ? (
                <span>Waiting for {pr.reviewers.join(', ')}</span>
              ) : (
                pr.review !== 'approved' && <span className="muted">No reviewers</span>
              )}
            </dd>
          </div>
          <div>
            <dt>Checks</dt>
            <dd>
              <button
                className="pr-row-btn"
                aria-expanded={runs}
                disabled={!pr.checks.length}
                onClick={() => setRuns(!runs)}
              >
                <span>{checksText(pr)}</span>
                {runs ? (
                  <ChevronDown size={14} className="icon" aria-hidden="true" />
                ) : (
                  <ChevronRight size={14} className="icon" aria-hidden="true" />
                )}
              </button>
              {runs && (
                <ul className="pr-runs">
                  {pr.checks.map((c, i) => (
                    <li key={i}>
                      <CheckIcon state={c.state} />
                      {c.url ? (
                        <a href={c.url} target="_blank" rel="noreferrer">
                          {c.name}
                        </a>
                      ) : (
                        <span>{c.name}</span>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </dd>
          </div>
          <div>
            <dt>Merge</dt>
            <dd>
              <span className="pr-merge">
                <Icon size={14} className="icon" stroke={`var(--${s.tone ?? 'faint'})`} aria-hidden="true" />
                {s.text}
              </span>
              {s.canMerge && (
                <button
                  className="btn btn--sm btn--primary"
                  onClick={() =>
                    actions.openDialog({
                      type: 'merge-pr',
                      workspaceId: workspace.id,
                      number: pr.number,
                      headOid: pr.headOid,
                    })
                  }
                >
                  Merge
                </button>
              )}
            </dd>
          </div>
        </dl>

        <section aria-labelledby="pr-desc-h">
          <h3 id="pr-desc-h" className="pr-section">
            Description
          </h3>
          {pr.body.trim() ? (
            <div className="md">
              <Markdown text={pr.body} />
            </div>
          ) : (
            <p className="muted">No description.</p>
          )}
        </section>

        <section aria-labelledby="pr-act-h">
          <h3 id="pr-act-h" className="pr-section">
            Commits
          </h3>
          <ul className="pr-activity">
            {[...pr.commits].reverse().map((c) => (
              <li key={c.oid}>
                <span className="pr-msg">{c.title}</span>
                <span className="mono faint">{c.oid.slice(0, 7)}</span>
              </li>
            ))}
          </ul>
        </section>
      </div>
    </div>
  )
}
