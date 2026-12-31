// SPDX-License-Identifier: AGPL-3.0-or-later
// Os cartões das ferramentas de personagem do MCP. O personagem vem ao vivo do daemon, pelo id;
// só a prévia de um documento ainda não salvo usa o que está na chamada da ferramenta.
import { useMemo, useState, type ReactNode } from 'react'
import { Check, Download } from 'lucide-react'
import { characters as daemon } from '../api/client'
import type { CharacterDocument } from '../api/generated/CharacterDocument'
import { CHARACTER_STATES, type CharacterStateName } from '../state/characterState'
import { message } from '../state/format'
import { useCharacters } from '../state/useCharacters'
import { CharacterSprite } from './CharacterSprite'
import './characterCards.css'

/** `talking` é do chat do conductor: não faz parte do desenho que se pede. */
const SHOWN = CHARACTER_STATES.filter((s) => s !== 'talking')

const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v)

/** O documento que veio na chamada (objeto ou texto), se der para desenhar; senão `null`. */
function drawable(input: unknown): CharacterDocument | null {
  let doc = input
  if (typeof doc === 'string') {
    try {
      doc = JSON.parse(doc)
    } catch {
      return null
    }
  }
  if (!isObject(doc) || typeof doc.name !== 'string' || !isObject(doc.palette) || !isObject(doc.states)) return null
  const { size, states } = doc
  if (!Array.isArray(size) || size.length !== 2 || !size.every((n) => Number.isInteger(n) && n >= 1 && n <= 32)) return null
  const animated = Object.values(states).every(
    (a) =>
      isObject(a) &&
      typeof a.fps === 'number' &&
      a.fps > 0 &&
      Array.isArray(a.frames) &&
      a.frames.length > 0 &&
      a.frames.every((f) => Array.isArray(f) && f.every((row) => typeof row === 'string')),
  )
  return animated && states.idle ? (doc as unknown as CharacterDocument) : null
}

type Result = { text: string; failed?: boolean }

function Card({ character, detail, saved }: { character: CharacterDocument; detail: string; saved?: { active: boolean } }) {
  const [shown, setShown] = useState<CharacterStateName>('idle')
  const [replay, setReplay] = useState(0)
  const [result, setResult] = useState<Result | null>(null)
  const run = (action: () => Promise<string>) => {
    setResult(null)
    action().then(
      (text) => setResult(text ? { text } : null),
      (e) => setResult({ text: message(e), failed: true }),
    )
  }
  const missing = !character.states[shown]

  return (
    <div className="task-card char-card">
      <div className="char-stage">
        <CharacterSprite
          key={`${shown}-${replay}`}
          character={character}
          state={shown}
          scale={Math.floor(96 / Math.max(...character.size))}
        />
      </div>
      <div className="char-body">
        <span className="task-head">
          <span className="task-name">{character.name}</span>
          <span className="faint char-detail">{detail}</span>
        </span>
        <div className="modes char-states" role="group" aria-label={`Animation of ${character.name}`}>
          {SHOWN.map((s) => (
            <button
              key={s}
              type="button"
              className="mode"
              data-missing={!character.states[s]}
              title={character.states[s] ? undefined : 'Not drawn: idle is shown'}
              aria-pressed={shown === s}
              onClick={() => {
                setShown(s)
                // recomeça as animações que não repetem
                setReplay((n) => n + 1)
              }}
            >
              {s}
            </button>
          ))}
        </div>
        {missing && <span className="task-meta">No “{shown}” animation, so idle is shown.</span>}
        {saved && (
          <span className="char-actions">
            <button
              type="button"
              className="btn btn--sm btn--primary"
              disabled={saved.active}
              onClick={() => run(async () => (await daemon.setActive(character.id), ''))}
            >
              {saved.active && <Check size={14} className="icon" aria-hidden="true" />}
              {saved.active ? 'In use' : 'Use this'}
            </button>
            <button
              type="button"
              className="btn btn--sm"
              onClick={() => run(async () => `Saved to ${(await daemon.export(character.id)).savedTo}`)}
            >
              <Download size={14} className="icon" aria-hidden="true" />
              Export
            </button>
          </span>
        )}
        <span className={result?.failed ? 'form-error' : 'task-meta'} aria-live="polite">
          {result?.text}
        </span>
      </div>
    </div>
  )
}

function Quiet({ text, id }: { text: string; id?: string }) {
  return (
    <div className="task-card" data-removed="true">
      <span className="faint">{text}</span>
      {id && <span className="faint mono">{id}</span>}
    </div>
  )
}

/** Um personagem guardado no daemon, ao vivo. */
export function StoredCharacter({ id }: { id: string }) {
  const { data, error } = useCharacters()
  if (!data) return <Quiet text={error ?? 'Loading character…'} id={id} />
  const summary = data.list.find((c) => c.id === id)
  const doc = data.docs[id]
  if (!summary || !doc) return <Quiet text="Character not available" id={id} />
  return <Card character={doc} detail={summary.builtin ? 'Built-in' : summary.id} saved={{ active: summary.active }} />
}

/** A prévia de um documento que ainda não foi salvo; `fallback` se não der para desenhar. */
export function DraftCharacter({ input, fallback }: { input: unknown; fallback: ReactNode }) {
  const doc = useMemo(() => drawable(input), [input])
  return doc ? <Card character={doc} detail="Preview, not saved by this step" /> : fallback
}

/** A lista inteira, pequena: os ids vêm do resultado, o resto é ao vivo. */
export function CharacterList({ ids }: { ids: string[] }) {
  const { data, error } = useCharacters()
  const [failed, setFailed] = useState<string | null>(null)
  if (!data) return <Quiet text={error ?? 'Loading characters…'} />
  const found = data.list.filter((c) => ids.includes(c.id) && data.docs[c.id])
  if (!found.length) return <Quiet text="Characters not available" />

  return (
    <div className="task-list">
      <ul className="char-list">
        {found.map((c) => (
          <li key={c.id} className="task-card char-item">
            <CharacterSprite character={data.docs[c.id]} scale={2} label={c.name} />
            <span className="task-name">{c.name}</span>
            <button
              type="button"
              className="btn btn--sm"
              disabled={c.active}
              onClick={() => {
                setFailed(null)
                daemon.setActive(c.id).catch((e) => setFailed(message(e)))
              }}
            >
              {c.active ? 'In use' : 'Use this'}
            </button>
          </li>
        ))}
      </ul>
      {failed && <span className="form-error">{failed}</span>}
    </div>
  )
}
