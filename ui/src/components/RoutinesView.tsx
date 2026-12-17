// SPDX-License-Identifier: AGPL-3.0-or-later
// Rotinas: a lista, o que cada uma fez por último e o histórico das execuções.
import { useEffect, useState } from 'react'
import { Plus } from 'lucide-react'
import { routines } from '../api/client'
import type { RoutineDto } from '../api/generated/RoutineDto'
import type { RoutineRunDto } from '../api/generated/RoutineRunDto'
import { useStore } from '../state/ctx'
import { message } from '../state/format'
import { runStatus, schedule, when } from '../state/routines'
import { Toggle } from './settings/parts'

function Run({ run }: { run: RoutineRunDto }) {
  const { actions } = useStore()
  const { label, tone } = runStatus[run.status]
  const open = run.workspaceId && !run.archived
  return (
    <li>
      <span className="mono">{when(run.startedAt)}</span>
      <span className="pill" data-tone={tone}>
        {label}
      </span>
      {run.late && <span className="muted">ran late</span>}
      {run.error && <span className="muted">{run.error}</span>}
      {run.reply && <p className="muted routine-reply">{run.reply}</p>}
      {open && (
        <button className="btn btn--sm btn--text" onClick={() => actions.go({ name: 'workspace', id: run.workspaceId! })}>
          Open {run.workspaceName}
        </button>
      )}
    </li>
  )
}

function Routine({ routine, version, onError }: { routine: RoutineDto; version: string; onError: (e: unknown) => void }) {
  const { state, actions } = useStore()
  const [history, setHistory] = useState<RoutineRunDto[] | null>(null)
  const [shown, setShown] = useState(false)
  const [busy, setBusy] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const repo = state.repositories.find((r) => r.id === routine.repositoryId)

  useEffect(() => {
    if (shown) void routines.runs(routine.id).then(setHistory, onError)
  }, [shown, routine.id, version, onError])

  const act = (action: () => Promise<unknown>) => {
    setBusy(true)
    void action()
      .catch(onError)
      .finally(() => setBusy(false))
  }
  const toggle = (enabled: boolean) =>
    act(() =>
      routines.update(routine.id, {
        name: routine.name,
        prompt: routine.prompt,
        repositoryId: routine.repositoryId ?? undefined,
        time: routine.time,
        days: routine.days,
        mode: routine.mode,
        model: routine.model ?? undefined,
        enabled,
      }),
    )

  return (
    <article className="card routine">
      <div className="routine-head">
        <Toggle checked={routine.enabled} onChange={toggle} label={`Schedule ${routine.name}`} disabled={busy} />
        <div>
          <h2>{routine.name}</h2>
          <p className="muted">
            {schedule(routine)} · {repo?.name ?? 'No repository'} ·{' '}
            {routine.mode === 'confirm' ? 'waits for you' : 'runs on its own'}
          </p>
        </div>
        <div className="need-actions">
          <button className="btn btn--sm" disabled={busy} onClick={() => act(() => routines.run(routine.id))}>
            Run now
          </button>
          <button className="btn btn--sm btn--text" onClick={() => actions.openDialog({ type: 'routine', routine })}>
            Edit
          </button>
          <button
            className="btn btn--sm btn--text"
            disabled={busy}
            onBlur={() => setConfirming(false)}
            onClick={() => (confirming ? act(() => routines.remove(routine.id)) : setConfirming(true))}
          >
            {confirming ? 'Confirm delete' : 'Delete'}
          </button>
        </div>
      </div>

      <p className="routine-prompt muted">{routine.prompt}</p>

      <p className="muted">{routine.nextRunAt ? `Next run: ${when(routine.nextRunAt)}` : 'Paused'}</p>

      {routine.lastRun && !shown && (
        <ul className="routine-runs">
          <Run run={routine.lastRun} />
        </ul>
      )}
      {shown && history && (
        <ul className="routine-runs">
          {history.map((run) => (
            <Run key={run.id} run={run} />
          ))}
        </ul>
      )}
      {routine.lastRun && (
        <button className="btn btn--sm btn--text" onClick={() => setShown(!shown)}>
          {shown ? 'Hide history' : 'Show history'}
        </button>
      )}
    </article>
  )
}

export function RoutinesView() {
  const { state, actions } = useStore()
  const [list, setList] = useState<RoutineDto[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [onError] = useState(() => (e: unknown) => setError(message(e)))
  // O que muda a situação de uma execução: a rotina ou o estado de uma conversa dela.
  const version = `${state.routinesRev}:${Object.values(state.sessions)
    .filter((s) => s.routine)
    .map((s) => `${s.id}=${s.state}`)
    .join()}`

  useEffect(() => {
    void routines.list().then(setList, onError)
  }, [version, onError])

  const create = () => actions.openDialog({ type: 'routine' })

  return (
    <div className="canvas">
      <div className="title-row">
        <div>
          <h1 className="title">Routines</h1>
          <p className="subline">
            Prompts that run on a schedule, while this computer is on. A missed run happens once when it wakes up.
          </p>
        </div>
        <button className="btn btn--primary" onClick={create}>
          <Plus size={16} className="icon" aria-hidden="true" />
          New routine
        </button>
      </div>
      {error && <p className="form-error">{error}</p>}
      {list?.length === 0 && <p className="empty-line">No routines yet.</p>}
      <div className="routines">
        {list?.map((r) => (
          <Routine key={r.id} routine={r} version={version} onError={onError} />
        ))}
      </div>
    </div>
  )
}
