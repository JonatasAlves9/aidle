// SPDX-License-Identifier: AGPL-3.0-or-later
import { useState } from 'react'
import { X } from 'lucide-react'
import { routines } from '../api/client'
import type { RoutineDto } from '../api/generated/RoutineDto'
import { useStore } from '../state/ctx'
import { MODELS } from '../state/format'
import { DAYS } from '../state/routines'
import { useSubmit } from '../state/useSubmit'
import { Actions, Modal } from './dialog'

const MODES = [
  {
    value: 'confirm',
    label: 'Prepare and wait for me',
    hint: 'The agent only reads, proposes what to do and waits for your reply.',
  },
  {
    value: 'auto',
    label: 'Do it on its own',
    hint: 'File edits are accepted. Other commands still ask until you always allow them.',
  },
] as const

export function RoutineDialog({ routine }: { routine?: RoutineDto }) {
  const { state, actions } = useStore()
  const [name, setName] = useState(routine?.name ?? '')
  const [prompt, setPrompt] = useState(routine?.prompt ?? '')
  const [repositoryId, setRepositoryId] = useState(routine?.repositoryId ?? '')
  const [time, setTime] = useState(routine?.time ?? '08:00')
  const [days, setDays] = useState<number[]>(routine?.days ?? [0, 1, 2, 3, 4])
  const [mode, setMode] = useState<RoutineDto['mode']>(routine?.mode ?? 'confirm')
  const [model, setModel] = useState(routine?.model ?? '')
  const [rules, setRules] = useState(routine?.allowedRules ?? [])
  const { busy, error, run } = useSubmit()

  const valid = name.trim() && prompt.trim() && time && days.length
  const submit = () => {
    if (!valid) return
    const body = {
      name,
      prompt,
      repositoryId: repositoryId || undefined,
      time,
      days,
      mode,
      model: model || undefined,
      enabled: routine?.enabled ?? true,
      // só manda as regras se o usuário tirou alguma: outras podem ter chegado enquanto editava
      allowedRules: routine && rules.length !== routine.allowedRules.length ? rules : undefined,
    }
    run(async () => {
      await (routine ? routines.update(routine.id, body) : routines.create(body))
      actions.openDialog(null)
      actions.go({ name: 'routines' })
    })
  }

  return (
    <Modal title={routine ? 'Edit routine' : 'New routine'} className="routine-dialog" onSubmit={submit}>
      <label className="field">
        <span>Name</span>
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="PRs to review" autoFocus />
      </label>

      <label className="field">
        <span>Prompt</span>
        <textarea
          value={prompt}
          rows={5}
          onChange={(e) => setPrompt(e.target.value)}
          placeholder="Check for pull requests waiting for my review, summarize each one and ask which to review."
        />
        <small>Don't paste API keys here. Point to an environment variable or a file instead.</small>
      </label>

      <div className="field">
        <span>When</span>
        <div className="routine-when">
          <input type="time" aria-label="Time" value={time} onChange={(e) => setTime(e.target.value)} />
          {DAYS.map((label, day) => (
            <button
              key={label}
              type="button"
              className="day"
              aria-pressed={days.includes(day)}
              onClick={() => setDays(days.includes(day) ? days.filter((d) => d !== day) : [...days, day].sort())}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      <label className="field">
        <span>Repository</span>
        <select value={repositoryId} onChange={(e) => setRepositoryId(e.target.value)}>
          <option value="">None</option>
          {state.repositories
            .filter((r) => r.name !== 'Routines' || r.id === repositoryId)
            .map((r) => (
              <option key={r.id} value={r.id}>
                {r.name}
              </option>
            ))}
        </select>
      </label>

      <fieldset className="field">
        <span>When it runs</span>
        {MODES.map((m) => (
          <label key={m.value} className="choice">
            <input type="radio" name="mode" checked={mode === m.value} onChange={() => setMode(m.value)} />
            <span>
              {m.label}
              <small>{m.hint}</small>
            </span>
          </label>
        ))}
      </fieldset>

      <label className="field">
        <span>Model</span>
        <select value={model} onChange={(e) => setModel(e.target.value)}>
          {MODELS.map((m) => (
            <option key={m.value} value={m.value}>
              {m.label}
            </option>
          ))}
        </select>
      </label>

      {rules.length > 0 && (
        <div className="field">
          <span>Always allowed</span>
          <ul className="rules">
            {rules.map((rule) => (
              <li key={rule}>
                <code>{rule}</code>
                <button
                  type="button"
                  className="icon-btn"
                  aria-label={`Stop allowing ${rule}`}
                  onClick={() => setRules(rules.filter((r) => r !== rule))}
                >
                  <X size={14} className="icon" aria-hidden="true" />
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}

      {error && <p className="form-error">{error.text}</p>}
      <Actions>
        <button type="submit" className="btn btn--primary" disabled={!valid || busy}>
          {busy ? 'Saving…' : routine ? 'Save' : 'Create routine'}
        </button>
      </Actions>
    </Modal>
  )
}
