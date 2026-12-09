// SPDX-License-Identifier: AGPL-3.0-or-later
// Abre o worktree num editor: o botão usa o padrão; a seta mostra os outros instalados, e o
// escolhido passa a ser o padrão.
import { Check, ChevronDown, SquareArrowOutUpRight } from 'lucide-react'
import { useStore } from '../state/ctx'
import { defaultEditor, useEditors } from '../state/editors'
import { Popover } from './Popover'

export function OpenInEditor({ workspaceId }: { workspaceId: string }) {
  const { state, actions } = useStore()
  const editors = useEditors(state.connection)
  const current = defaultEditor(editors, state.settings.editor)
  if (!current) return null

  return (
    <div className="open-in">
      <button
        className="open-in-main"
        title={`Open this workspace in ${current.name}`}
        onClick={() => actions.openInEditor(workspaceId, current.id)}
      >
        <SquareArrowOutUpRight size={14} className="icon" aria-hidden="true" />
        <span>{current.name}</span>
      </button>
      <Popover
        label="Open in another app"
        className="open-in-caret"
        trigger={<ChevronDown size={14} className="icon" aria-hidden="true" />}
      >
        {(close) => (
          <div className="menu-list">
            {editors.map((e) => (
              <button
                key={e.id}
                type="button"
                className="menu-row"
                aria-pressed={e.id === current.id}
                onClick={() => {
                  actions.setSettings({ editor: e.id })
                  actions.openInEditor(workspaceId, e.id)
                  close()
                }}
              >
                <span className="menu-label">{e.name}</span>
                {e.id === current.id && <Check size={14} className="icon" aria-hidden="true" />}
              </button>
            ))}
          </div>
        )}
      </Popover>
    </div>
  )
}
