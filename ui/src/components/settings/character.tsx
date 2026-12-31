// SPDX-License-Identifier: AGPL-3.0-or-later
import { useRef, useState } from 'react'
import { Download, Trash2, Upload } from 'lucide-react'
import { characters as daemon } from '../../api/client'
import type { CharacterSummaryDto } from '../../api/generated/CharacterSummaryDto'
import { CHARACTER_STATES, type CharacterStateName } from '../../state/characterState'
import { message } from '../../state/format'
import { useCharacters } from '../../state/useCharacters'
import { useCharacterState } from '../../state/useCharacterState'
import { useStore } from '../../state/ctx'
import { CharacterSprite } from '../CharacterSprite'
import { Row } from './parts'

type Result = { text: string; failed?: boolean }

/** O `id` que vai no endereço. Sem um utilizável, o daemon é quem diz o que há de errado. */
async function importId(file: File): Promise<string> {
  try {
    const id: unknown = (JSON.parse(await file.text()) as { id?: unknown }).id
    if (typeof id === 'string' && /^[a-z0-9-]+$/.test(id) && id !== 'active') return id
  } catch {
    /* não é JSON: o validador explica */
  }
  return 'import'
}

export function Character() {
  const { state } = useStore()
  const { data, error } = useCharacters()
  const live = useCharacterState()
  // `null`: acompanha o que o mascote mostraria agora.
  const [preview, setPreview] = useState<CharacterStateName | null>(null)
  const [replay, setReplay] = useState(0)
  const [result, setResult] = useState<Result | null>(null)
  /** Importação que substituiria um personagem, à espera de confirmação. */
  const [replacing, setReplacing] = useState<{ file: File; id: string; name: string } | null>(null)
  const [deleting, setDeleting] = useState<string | null>(null)
  const picker = useRef<HTMLInputElement>(null)

  if (!data) return <p className="muted">{error ?? (state.loaded ? 'Loading characters…' : 'Connecting to the daemon…')}</p>

  const active = data.list.find((c) => c.active)
  const doc = active && data.docs[active.id]
  const shown = preview ?? live
  const missing = doc && !doc.states[shown]

  const run = (action: () => Promise<string>) => {
    setResult(null)
    setReplacing(null)
    setDeleting(null)
    action().then(
      (text) => setResult(text ? { text } : null),
      (e) => setResult({ text: message(e), failed: true }),
    )
  }
  const upload = (file: File, id: string) =>
    run(async () => {
      await daemon.put(id, file)
      return `Imported ${file.name}.`
    })
  const choose = async (file: File | undefined) => {
    if (!file) return
    setResult(null)
    setReplacing(null)
    const id = await importId(file)
    const existing = data.list.find((c) => c.id === id && !c.builtin)
    if (existing) setReplacing({ file, id, name: existing.name })
    else upload(file, id)
  }

  const card = (c: CharacterSummaryDto) => (
    <li key={c.id} className="character-card">
      <div className="character-thumb">
        <CharacterSprite character={data.docs[c.id]} scale={3} label={c.name} />
      </div>
      <div className="character-name">
        <strong>{c.name}</strong>
        <span className="muted">{c.builtin ? 'Built-in' : c.id}</span>
      </div>
      <div className="character-actions">
        <button
          className="btn btn--sm"
          disabled={c.active}
          onClick={() => run(async () => (await daemon.setActive(c.id), ''))}
        >
          {c.active ? 'In use' : 'Use'}
        </button>
        <button
          className="icon-btn"
          aria-label={`Export ${c.name}`}
          title="Export to Downloads"
          onClick={() => run(async () => `Saved to ${(await daemon.export(c.id)).savedTo}`)}
        >
          <Download size={14} className="icon" aria-hidden="true" />
        </button>
        {!c.builtin &&
          (deleting === c.id ? (
            <button className="btn btn--sm" autoFocus onBlur={() => setDeleting(null)} onClick={() => run(async () => (await daemon.remove(c.id), ''))}>
              Delete?
            </button>
          ) : (
            <button className="icon-btn" aria-label={`Delete ${c.name}`} title="Delete" onClick={() => setDeleting(c.id)}>
              <Trash2 size={14} className="icon" aria-hidden="true" />
            </button>
          ))}
      </div>
    </li>
  )

  return (
    <>
      {doc && (
        <Row title={doc.name} desc="The character in use. Pick a state to preview it; Live follows what your agents are doing." stacked>
          <div className="character-preview">
            <div className="character-stage">
              <CharacterSprite key={`${doc.id}-${shown}-${replay}`} character={doc} state={shown} scale={8} />
            </div>
            <div className="modes character-states" role="group" aria-label="Preview state">
              <button className="mode" aria-pressed={preview === null} onClick={() => setPreview(null)}>
                live
              </button>
              {CHARACTER_STATES.map((s) => (
                <button
                  key={s}
                  className="mode"
                  data-missing={!doc.states[s]}
                  aria-pressed={preview === s}
                  onClick={() => {
                    setPreview(s)
                    setReplay(replay + 1)
                  }}
                >
                  {s}
                </button>
              ))}
            </div>
            <p className="muted character-note" aria-live="polite">
              {preview === null && `Now: ${live}. `}
              {missing && `${doc.name} has no “${shown}” animation, so idle is shown instead.`}
            </p>
          </div>
        </Row>
      )}
      <Row title="All characters" desc="Imported characters are stored by the daemon on this computer." stacked>
        <ul className="character-gallery">{data.list.map(card)}</ul>
      </Row>
      <Row title="Import" desc="A .json file in the aidle.character/1 format, up to 64 KB.">
        <input
          ref={picker}
          type="file"
          accept=".json,application/json"
          hidden
          onChange={(e) => {
            void choose(e.target.files?.[0])
            e.target.value = ''
          }}
        />
        <button className="btn" onClick={() => picker.current?.click()}>
          <Upload size={14} className="icon" aria-hidden="true" />
          Import
        </button>
      </Row>
      <div className="form-bar" aria-live="polite">
        {replacing && (
          <>
            <span>Replace “{replacing.name}” with the imported file?</span>
            <button className="btn btn--sm btn--primary" onClick={() => upload(replacing.file, replacing.id)}>
              Replace
            </button>
            <button className="btn btn--sm btn--text" onClick={() => setReplacing(null)}>
              Cancel
            </button>
          </>
        )}
        {result && <span className={result.failed ? 'form-error' : 'muted'}>{result.text}</span>}
        {error && <span className="form-error">{error}</span>}
      </div>
    </>
  )
}
