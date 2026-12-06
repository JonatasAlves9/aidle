// Aba "PR #n" do workspace: título, estado dos checks, descrição e atividade (commits).
import { useState, type ReactNode } from 'react'
import { Check, ChevronDown, ChevronRight, CircleAlert, CircleDot, GitBranch, GitMerge, LoaderCircle, X } from 'lucide-react'
import { diffs, fileStats } from '../mock/data'
import { checksSummary, mergeSummary, prChecks } from '../state/derive'
import { useStore } from '../state/ctx'
import type { CheckRun, Workspace } from '../types'

/** Markdown mínimo: `## título`, `- item` e parágrafos. Código entre crases vira <code>. */
function inline(text: string): ReactNode[] {
  return text.split(/(`[^`]+`)/g).map((part, i) =>
    part.startsWith('`') ? <code key={i}>{part.slice(1, -1)}</code> : part,
  )
}

function Description({ text }: { text: string }) {
  const blocks: ReactNode[] = []
  let list: string[] = []
  const flush = () => {
    if (list.length)
      blocks.push(
        <ul key={`l${blocks.length}`}>
          {list.map((l, i) => (
            <li key={i}>{inline(l)}</li>
          ))}
        </ul>,
      )
    list = []
  }
  for (const line of text.split('\n')) {
    if (line.startsWith('- ')) list.push(line.slice(2))
    else {
      flush()
      if (line.startsWith('## ')) blocks.push(<h3 key={blocks.length}>{line.slice(3)}</h3>)
      else if (line.trim()) blocks.push(<p key={blocks.length}>{inline(line)}</p>)
    }
  }
  flush()
  return <>{blocks}</>
}

function RunIcon({ run }: { run: CheckRun }) {
  if (run.state === 'passing') return <Check size={14} className="icon" stroke="var(--positive)" aria-label="Passing" role="img" />
  if (run.state === 'failing')
    return <X size={14} className="icon" stroke={run.optional ? 'var(--warning)' : 'var(--negative)'} aria-label="Failing" role="img" />
  return <LoaderCircle size={14} className="icon spin" stroke="var(--warning)" aria-label="Running" role="img" />
}

export function PrView({ workspace }: { workspace: Workspace }) {
  const { actions } = useStore()
  const pr = workspace.pr
  const [more, setMore] = useState(false)
  const [runsOpen, setRunsOpen] = useState(false)
  if (!pr) return null

  const files = diffs[workspace.id] ?? []
  const add = files.reduce((s, f) => s + fileStats(f).add, 0)
  const checks = prChecks(pr)
  const tone = pr.state === 'merged' || checks === 'passing' ? 'positive' : checks === 'failing' ? 'negative' : 'warning'
  const merge = mergeSummary(pr)
  const count = (state: CheckRun['state']) => pr.runs.filter((r) => r.state === state && !(state === 'failing' && r.optional)).length
  const checksText =
    [
      count('failing') ? `${count('failing')} failing` : '',
      count('pending') ? `${count('pending')} running` : '',
      `${count('passing')} passing`,
    ]
      .filter(Boolean)
      .join(' · ')

  return (
    <div className="pr-view">
      <header className="pr-head">
        <h2 className="pr-title">
          {pr.title} <span className="faint">#{pr.number}</span>
        </h2>
        <div className="pr-badges">
          {add > 0 && <span className="stat" style={{ color: 'var(--positive)' }}>+{add}</span>}
          <span className="pill" data-tone={tone}>
            {checksSummary(pr)}
          </span>
        </div>
      </header>

      <dl className="pr-table">
        <div>
          <dt>Branch</dt>
          <dd className="mono">
            <GitBranch size={14} className="icon" aria-hidden="true" />
            {workspace.branch} → {workspace.base}
          </dd>
        </div>
        <div>
          <dt>Review</dt>
          <dd>
            {pr.reviewers.length ? pr.reviewers.map((r) => `@${r}`).join(', ') : <span className="muted">No reviewers</span>}
          </dd>
        </div>
        <div>
          <dt>Checks</dt>
          <dd>
            <button className="pr-row-btn" aria-expanded={runsOpen} onClick={() => setRunsOpen(!runsOpen)}>
              <span style={{ color: `var(--${tone})` }}>{checksText}</span>
              {runsOpen ? (
                <ChevronDown size={14} className="icon" aria-hidden="true" />
              ) : (
                <ChevronRight size={14} className="icon" aria-hidden="true" />
              )}
            </button>
            {runsOpen && (
              <ul className="pr-runs">
                {pr.runs.map((r) => (
                  <li key={r.name}>
                    <RunIcon run={r} />
                    <span>{r.name}</span>
                    {r.optional && <span className="faint">optional</span>}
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
              {pr.state === 'merged' ? (
                <GitMerge size={14} className="icon" stroke="var(--positive)" aria-hidden="true" />
              ) : merge.ready ? (
                <CircleDot size={14} className="icon" stroke="var(--positive)" aria-hidden="true" />
              ) : (
                <CircleAlert size={14} className="icon" stroke="var(--warning)" aria-hidden="true" />
              )}
              {merge.text}
              {merge.note && <span className="faint"> · {merge.note}</span>}
            </span>
            {merge.ready && (
              <button className="btn btn--sm btn--primary" onClick={() => actions.mergePr(workspace.id)}>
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
        <div className="pr-desc" data-open={more}>
          <Description text={pr.description} />
        </div>
        <button className="btn btn--sm btn--text" onClick={() => setMore(!more)}>
          {more ? 'Show less' : 'Show more'}
          <ChevronDown size={14} className="icon" aria-hidden="true" style={{ transform: more ? 'rotate(180deg)' : undefined }} />
        </button>
      </section>

      <section aria-labelledby="pr-act-h">
        <h3 id="pr-act-h" className="pr-section">
          Activity
        </h3>
        <ul className="pr-activity">
          {[...pr.commits].reverse().map((c) => (
            <li key={c.sha}>
              <span className="pr-msg">{c.message}</span>
              <span className="mono faint">{c.sha}</span>
              <span className="faint">{c.ago}</span>
            </li>
          ))}
        </ul>
      </section>
    </div>
  )
}
