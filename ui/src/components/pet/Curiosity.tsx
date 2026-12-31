// SPDX-License-Identifier: AGPL-3.0-or-later
// O fato do dia, numa caixa acima da conversa do mascote.
import { RefreshCw, X } from 'lucide-react'
import type { CuriosityDto } from '../../api/generated/CuriosityDto'

export function Curiosity({
  item,
  more,
  onNext,
  onClose,
}: {
  item: CuriosityDto
  more: boolean
  onNext: () => void
  onClose: () => void
}) {
  return (
    <aside className="pet-tip" aria-label="Fact of the day">
      <p>
        <strong>{item.year ? `${item.kind === 'birth' ? 'Born in' : 'In'} ${item.year}` : 'On this day'}</strong>{' '}
        {item.text}
      </p>
      <div className="pet-tip-bar">
        <span className="faint">Wikipedia</span>
        {more && (
          <button type="button" className="icon-btn" aria-label="Another fact" title="Another fact" onClick={onNext}>
            <RefreshCw size={13} className="icon" aria-hidden="true" />
          </button>
        )}
        <button type="button" className="icon-btn" aria-label="Hide the fact" title="Hide" onClick={onClose}>
          <X size={13} className="icon" aria-hidden="true" />
        </button>
      </div>
    </aside>
  )
}
