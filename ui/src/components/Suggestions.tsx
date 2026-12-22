// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useRef } from 'react'
import { optionId, type Suggestion } from '../state/suggest'

/** A lista acima do campo. O foco continua no texto: quem navega é o teclado do campo. */
export function Suggestions({
  items,
  active,
  status,
  onHover,
  onPick,
}: {
  items: Suggestion[]
  active: number
  /** Carregando, erro ou nada encontrado. */
  status: string | null
  onHover: (index: number) => void
  onPick: (item: Suggestion) => void
}) {
  const list = useRef<HTMLDivElement>(null)
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
  }, [active, items])
  const current = items[active]

  return (
    // clicar aqui não pode tirar o foco do campo
    <div className="suggest" onMouseDown={(e) => e.preventDefault()}>
      <div className="suggest-list" id="suggestions" role="listbox" aria-label="Suggestions" ref={list}>
        {items.map((item, i) => (
          <div key={item.insert} role="presentation">
            {item.group !== items[i - 1]?.group && <h3 role="presentation">{item.group}</h3>}
            <div
              id={optionId(i)}
              role="option"
              aria-selected={i === active}
              className="suggest-row"
              onMouseMove={() => i !== active && onHover(i)}
              onClick={() => onPick(item)}
            >
              <span className="suggest-name">{item.label}</span>
              {item.hint && <span className="suggest-hint">{item.hint}</span>}
              <span className="suggest-detail">{item.detail}</span>
            </div>
          </div>
        ))}
      </div>
      {status && <p className="menu-empty">{status}</p>}
      {current && current.group !== 'Files' && current.detail && <p className="suggest-about">{current.detail}</p>}
    </div>
  )
}
