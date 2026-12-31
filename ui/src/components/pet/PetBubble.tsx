// SPDX-License-Identifier: AGPL-3.0-or-later
import { RefreshCw, X } from 'lucide-react'
import type { CuriosityDto } from '../../api/generated/CuriosityDto'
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

/** A curiosidade do dia como fala do personagem. */
export function TipBubble({
  item,
  more,
  leaving,
  onNext,
  onDismiss,
}: {
  item: CuriosityDto
  more: boolean
  leaving: boolean
  onNext: () => void
  onDismiss: () => void
}) {
  const when = item.year ? `In ${item.year}` : 'On this day'
  return (
    <div className="pet-bubble pet-bubble--tip" data-leaving={leaving} role="status">
      <p className="pet-bubble-body">
        <span className="pet-bubble-title">{when}</span>
        <span className="pet-bubble-text">{item.text}</span>
      </p>
      <div className="pet-bubble-actions">
        {more && (
          <button type="button" className="icon-btn" aria-label="Another fact" title="Another fact" onClick={onNext}>
            <RefreshCw size={13} className="icon" aria-hidden="true" />
          </button>
        )}
        <button type="button" className="icon-btn" aria-label="Dismiss" title="Dismiss" onClick={onDismiss}>
          <X size={14} className="icon" aria-hidden="true" />
        </button>
      </div>
    </div>
  )
}
