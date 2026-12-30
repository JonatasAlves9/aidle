// SPDX-License-Identifier: AGPL-3.0-or-later
// Grupos da sidebar (seções do usuário e status): recolher, receber um workspace arrastado,
// criar, renomear e excluir.
import { workspaceLabel } from '../api/workspaceLabel'
import { useState, type CSSProperties, type DragEvent, type FormEvent, type ReactNode } from 'react'
import { ChevronDown, ChevronRight, Folder, FolderOpen, Pencil, Trash2 } from 'lucide-react'
import { useStore } from '../state/ctx'
import { message } from '../state/format'
import { DRAG_TYPE } from '../state/groups'
import type { Section, Workspace } from '../types'

/** Cor estável por seção: o mesmo id sempre cai na mesma cor. */
const FOLDER_COLORS = ['#4cb8d4', '#e5a23c', '#b48bf7', '#5fc39c', '#e5566f', '#6e9bf5', '#e58ac1', '#a3c24a']
function folderColor(key: string): string {
  let h = 0
  for (const c of key) h = (h * 31 + c.charCodeAt(0)) >>> 0
  return FOLDER_COLORS[h % FOLDER_COLORS.length]
}

/** Campo de nome: Enter envia, Esc ou sair vazio cancela. Mostra o erro do daemon. */
export function NameForm({
  label,
  initial = '',
  onSave,
  onCancel,
}: {
  label: string
  initial?: string
  onSave: (name: string) => Promise<void>
  onCancel: () => void
}) {
  const [name, setName] = useState(initial)
  const [error, setError] = useState<string | null>(null)
  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (name.trim()) onSave(name.trim()).catch((x) => setError(message(x)))
  }
  return (
    <form className="section-form" onSubmit={submit}>
      <input
        aria-label={label}
        placeholder={label}
        maxLength={60}
        autoFocus
        value={name}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={(e) => e.key === 'Escape' && onCancel()}
        onBlur={() => (!name.trim() || name.trim() === initial) && onCancel()}
      />
      {error && <p className="form-error">{error}</p>}
    </form>
  )
}

/** Um grupo recolhível. Recebe um workspace arrastado, mesmo recolhido. */
export function Group({
  title,
  count,
  open,
  onToggle,
  onDropWorkspace,
  actions,
  color,
  attention,
  children,
}: {
  title: string
  count: number
  open: boolean
  onToggle: () => void
  onDropWorkspace: (workspaceId: string) => void
  actions?: ReactNode
  /** Com cor, o grupo é uma pasta: ícone de pasta e realce nessa cor. */
  color?: string
  /** Grupo de destaque: quem precisa de você. */
  attention?: boolean
  children: ReactNode
}) {
  const [over, setOver] = useState(false)
  const accepts = (e: DragEvent) => e.dataTransfer.types.includes(DRAG_TYPE)
  const Chevron = open ? ChevronDown : ChevronRight
  const FolderIcon = open ? FolderOpen : Folder
  return (
    <section
      className="side-group"
      data-over={over}
      data-folder={color ? true : undefined}
      data-attention={attention ? true : undefined}
      style={color ? ({ '--folder': color } as CSSProperties) : undefined}
      onDragOver={(e) => {
        if (!accepts(e)) return
        e.preventDefault()
        setOver(true)
      }}
      // sair para um filho também dispara: só vale quando o ponteiro deixa o grupo
      onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && setOver(false)}
      onDrop={(e) => {
        if (!accepts(e)) return
        e.preventDefault()
        setOver(false)
        onDropWorkspace(e.dataTransfer.getData(DRAG_TYPE))
      }}
    >
      <div className="group-label">
        <button className="group-toggle" aria-expanded={open} title={title} onClick={onToggle}>
          <Chevron size={12} className="icon" aria-hidden="true" />
          {color && <FolderIcon size={14} className="icon folder-icon" aria-hidden="true" />}
          <span>{title}</span>
        </button>
        {actions}
        <span className="mono">{count}</span>
      </div>
      {open && children}
    </section>
  )
}

export function SectionGroup({
  section,
  items,
  open,
  onToggle,
  onDropWorkspace,
  row,
}: {
  section: Section
  items: Workspace[]
  open: boolean
  onToggle: () => void
  onDropWorkspace: (workspaceId: string) => void
  row: (w: Workspace) => ReactNode
}) {
  const { actions } = useStore()
  const [editing, setEditing] = useState(false)
  if (editing)
    return (
      <section>
        <NameForm
          label="Folder name"
          initial={section.name}
          onSave={(name) => actions.renameSection(section.id, name).then(() => setEditing(false))}
          onCancel={() => setEditing(false)}
        />
        {open && items.map(row)}
      </section>
    )
  return (
    <Group
      title={section.name}
      count={items.length}
      open={open}
      onToggle={onToggle}
      onDropWorkspace={onDropWorkspace}
      color={folderColor(section.id)}
      actions={
        <span className="section-actions">
          <button className="icon-btn" aria-label={`Rename ${section.name}`} title="Rename" onClick={() => setEditing(true)}>
            <Pencil size={12} className="icon" aria-hidden="true" />
          </button>
          {/* Sem confirmação: nada se perde, os workspaces voltam aos grupos de status. */}
          <button
            className="icon-btn"
            aria-label={`Delete ${section.name}`}
            title="Delete folder (keeps its workspaces)"
            onClick={() => actions.deleteSection(section.id)}
          >
            <Trash2 size={12} className="icon" aria-hidden="true" />
          </button>
        </span>
      }
    >
      {items.map(row)}
      {!items.length && <p className="group-empty">Drag a workspace here</p>}
    </Group>
  )
}

/** Mover sem arrastar (e pelo teclado): um `select` nativo por cima do ícone. */
export function MoveMenu({ workspace, onNewSection }: { workspace: Workspace; onNewSection: () => void }) {
  const { state, actions } = useStore()
  const current = state.sections.find((s) => s.id === workspace.sectionId)?.id ?? ''
  return (
    <span className="ws-move" title="Move to a folder">
      <Folder size={12} className="icon" aria-hidden="true" />
      <select
        aria-label={`Move ${workspaceLabel(workspace)} to a folder`}
        value={current}
        onChange={(e) =>
          e.target.value === 'new' ? onNewSection() : actions.setSection(workspace.id, e.target.value || null)
        }
      >
        <option value="">No folder</option>
        {state.sections.map((s) => (
          <option key={s.id} value={s.id}>
            {s.name}
          </option>
        ))}
        <option value="new">New folder…</option>
      </select>
    </span>
  )
}
