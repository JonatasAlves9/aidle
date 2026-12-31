// SPDX-License-Identifier: AGPL-3.0-or-later
import { X } from 'lucide-react'
import type { Notice } from '../../state/bubble'

export function PetBubble({ notice, onOpen, onDismiss }: { notice: Notice; onOpen: () => void; onDismiss: () => void }) {
  const { alert, count, more } = notice
  const grouped = count > 1
  return (
    <div className="pet-bubble" data-kind={alert.kind} role={alert.kind === 'attention' ? 'alert' : 'status'}>
      <button type="button" className="pet-bubble-body" onClick={onOpen}>
        <span className="pet-bubble-title">{grouped ? `${count} tasks finished` : alert.title}</span>
        {!grouped && <span className="pet-bubble-text">{alert.body}</span>}
        {more > 0 && <span className="pet-bubble-more">+{more} more waiting</span>}
      </button>
      <button type="button" className="icon-btn" aria-label="Dismiss" onClick={onDismiss}>
        <X size={14} className="icon" aria-hidden="true" />
      </button>
    </div>
  )
}
