// SPDX-License-Identifier: AGPL-3.0-or-later
// Casca dos diálogos, usada por todos eles.
import { useEffect, type FormEvent, type ReactNode } from 'react'
import { useStore } from '../state/ctx'

export function Modal({
  title,
  className,
  onSubmit,
  children,
}: {
  title: string
  className?: string
  onSubmit: () => void
  children: ReactNode
}) {
  const { actions } = useStore()
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && actions.openDialog(null)
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [actions])
  const submit = (e: FormEvent) => {
    e.preventDefault()
    onSubmit()
  }
  return (
    <div className="scrim" onMouseDown={(e) => e.target === e.currentTarget && actions.openDialog(null)}>
      <form className={className ? `dialog ${className}` : 'dialog'} role="dialog" aria-modal="true" aria-label={title} onSubmit={submit}>
        <h2>{title}</h2>
        {children}
      </form>
    </div>
  )
}

export function Actions({ children }: { children: ReactNode }) {
  const { actions } = useStore()
  return (
    <div className="dialog-actions">
      <button type="button" className="btn" onClick={() => actions.openDialog(null)}>
        Cancel
      </button>
      {children}
    </div>
  )
}
