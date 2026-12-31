// SPDX-License-Identifier: AGPL-3.0-or-later
// Busca nas mensagens de todas as conversas, inclusive as de workspaces já finalizados.
import { Fragment, useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Search } from 'lucide-react'
import { api } from '../api/client'
import type { SearchHitDto } from '../api/generated/SearchHitDto'
import { workspaceLabel } from '../api/workspaceLabel'
import { useStore } from '../state/ctx'
import { date } from '../state/format'

/** O daemon marca o que casou entre estes dois caracteres. */
const START = String.fromCharCode(1)
const END = String.fromCharCode(2)

function highlight(snippet: string): ReactNode[] {
  const out: ReactNode[] = []
  let at = 0
  while (at < snippet.length) {
    const from = snippet.indexOf(START, at)
    const to = from < 0 ? -1 : snippet.indexOf(END, from)
    if (to < 0) break
    out.push(<Fragment key={`t${at}`}>{snippet.slice(at, from)}</Fragment>)
    out.push(<mark key={`m${from}`}>{snippet.slice(from + 1, to)}</mark>)
    at = to + 1
  }
  out.push(<Fragment key="end">{snippet.slice(at)}</Fragment>)
  return out
}

const DEBOUNCE_MS = 180

export function SearchDialog() {
  const { state, actions } = useStore()
  const [query, setQuery] = useState('')
  /** O resultado vale para o texto em `for`; se o texto mudou, ainda se está buscando. */
  const [result, setResult] = useState<{ for: string; hits: SearchHitDto[]; failed: boolean }>({
    for: '',
    hits: [],
    failed: false,
  })
  const [active, setActive] = useState(0)
  const list = useRef<HTMLUListElement>(null)
  const text = query.trim()
  const current = result.for === text
  const hits = current ? result.hits : []
  const failed = current && result.failed
  const searching = text !== '' && !current

  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => e.key === 'Escape' && actions.openDialog(null)
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [actions])

  useEffect(() => {
    if (!text) return
    // Se o texto mudar antes da resposta, o cleanup a descarta.
    let stale = false
    const timer = setTimeout(() => {
      api.search(text).then(
        (found) => {
          if (stale) return
          setResult({ for: text, hits: found, failed: false })
          setActive(0)
        },
        () => !stale && setResult({ for: text, hits: [], failed: true }),
      )
    }, DEBOUNCE_MS)
    return () => {
      stale = true
      clearTimeout(timer)
    }
  }, [text])

  useEffect(() => {
    list.current?.children[active]?.scrollIntoView({ block: 'nearest' })
  }, [active])

  const open = (hit: SearchHitDto) => {
    const live = state.workspaces.some((w) => w.id === hit.workspaceId)
    if (hit.workspaceId === state.conductor?.workspace.id) {
      actions.go({ name: 'conductor' })
    } else if (live && !hit.archived) {
      actions.go({ name: 'workspace', id: hit.workspaceId })
      if (state.sessions[hit.sessionId]) actions.selectSession(hit.workspaceId, hit.sessionId)
    } else {
      actions.go({ name: 'finished', id: hit.workspaceId })
    }
    actions.openDialog(null)
  }

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (hits.length) setActive((i) => (i + (e.key === 'ArrowDown' ? 1 : hits.length - 1)) % hits.length)
    } else if (e.key === 'Enter' && hits[active]) {
      e.preventDefault()
      open(hits[active])
    }
  }

  return (
    <div className="scrim search-scrim" onMouseDown={(e) => e.target === e.currentTarget && actions.openDialog(null)}>
      <div className="dialog search" role="dialog" aria-modal="true" aria-label="Search conversations">
        <div className="search-box">
          <Search size={16} className="icon" aria-hidden="true" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={onKeyDown}
            placeholder="Search what you and the agents said"
            aria-label="Search conversations"
            role="combobox"
            aria-expanded={hits.length > 0}
            aria-controls="search-results"
            spellCheck={false}
            autoFocus
          />
        </div>
        {failed && <p className="search-note">The search failed. Is the daemon running?</p>}
        {!failed && text && !searching && hits.length === 0 && <p className="search-note">Nothing found for “{text}”.</p>}
        {!text && <p className="search-note">Type a few words. Accents and capitals do not matter.</p>}
        {hits.length > 0 && (
          <ul className="search-results" id="search-results" role="listbox" ref={list}>
            {hits.map((hit, i) => (
              <li key={hit.eventId} role="option" aria-selected={i === active}>
                <button
                  type="button"
                  className="search-hit"
                  data-active={i === active || undefined}
                  onMouseMove={() => setActive(i)}
                  onClick={() => open(hit)}
                >
                  <span className="search-meta">
                    <span className="search-where">
                      {hit.repositoryName} · {workspaceLabel({ name: hit.workspaceName, title: hit.workspaceTitle })}
                    </span>
                    <span>
                      {hit.fromUser ? 'You' : 'Claude'} · {date(hit.createdAt)}
                      {hit.archived && ' · finished'}
                    </span>
                  </span>
                  <span className="search-snippet">{highlight(hit.snippet)}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  )
}
