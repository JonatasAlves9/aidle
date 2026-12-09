// SPDX-License-Identifier: AGPL-3.0-or-later
// Alça para redimensionar um painel arrastando (ou com as setas). A largura vira uma variável CSS
// na raiz e fica guardada; duplo clique volta ao padrão.
import { useEffect, useState, type KeyboardEvent, type PointerEvent } from 'react'

import { apply, clamp, key, type Panel } from '../state/panelWidth'

export function Resizer({ panel, label }: { panel: Panel; label: string }) {
  const [dragging, setDragging] = useState(false)
  const [width, setWidth] = useState<number | null>(null)

  useEffect(() => {
    if (!dragging) return
    document.body.classList.add('is-resizing')
    return () => document.body.classList.remove('is-resizing')
  }, [dragging])

  const set = (v: number | null, save = true) => {
    const next = v === null ? null : clamp(panel, v)
    apply(panel, next)
    setWidth(next)
    if (!save) return
    if (next === null) localStorage.removeItem(key(panel))
    else localStorage.setItem(key(panel), String(next))
  }

  const current = (el: HTMLElement) => {
    const host = el.parentElement as HTMLElement
    return host.getBoundingClientRect().width
  }

  const onMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!dragging) return
    set(panel.from === 'left' ? e.clientX : window.innerWidth - e.clientX, false)
  }
  const end = (e: PointerEvent<HTMLDivElement>) => {
    if (!dragging) return
    setDragging(false)
    e.currentTarget.releasePointerCapture(e.pointerId)
    set(current(e.currentTarget))
  }
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 48 : 16
    const grow = panel.from === 'left' ? 'ArrowRight' : 'ArrowLeft'
    const shrink = panel.from === 'left' ? 'ArrowLeft' : 'ArrowRight'
    if (e.key !== grow && e.key !== shrink) return
    e.preventDefault()
    set(current(e.currentTarget) + (e.key === grow ? step : -step))
  }

  return (
    <div
      className="resizer"
      data-edge={panel.from}
      data-dragging={dragging}
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuemin={panel.min}
      aria-valuemax={panel.max}
      aria-valuenow={width ?? undefined}
      tabIndex={0}
      title="Drag to resize · double-click to reset"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId)
        setDragging(true)
      }}
      onPointerMove={onMove}
      onPointerUp={end}
      onPointerCancel={end}
      onDoubleClick={() => set(null)}
      onKeyDown={onKey}
    />
  )
}
