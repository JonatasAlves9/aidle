import { useMemo, useState } from 'react'
import { ChevronDown, ChevronRight, FileText, Folder, FolderOpen } from 'lucide-react'
import { worktree } from '../api/client'
import type { ArtifactDto } from '../api/generated/ArtifactDto'
import type { ChangeDto } from '../api/generated/ChangeDto'
import { plural } from '../state/format'
import { useLoad } from '../state/useWorktree'

type TreeNode = { name: string; path: string; children: TreeNode[]; file: boolean }

function buildTree(paths: string[]): TreeNode[] {
  const root: TreeNode = { name: '', path: '', children: [], file: false }
  const nodes = new Map<string, TreeNode>([['', root]])
  for (const p of paths) {
    let parent = root
    const parts = p.split('/')
    parts.forEach((name, i) => {
      const path = parts.slice(0, i + 1).join('/')
      let node = nodes.get(path)
      if (!node) {
        node = { name, path, children: [], file: i === parts.length - 1 }
        nodes.set(path, node)
        parent.children.push(node)
      }
      parent = node
    })
  }
  for (const n of nodes.values())
    n.children.sort((a, b) => Number(a.file) - Number(b.file) || a.name.localeCompare(b.name))
  return root.children
}

export function FilesPanel({
  workspaceId,
  version,
  changes,
  query,
  onOpen,
}: {
  workspaceId: string
  version: string
  changes: ChangeDto[]
  query: string
  onOpen: (path: string) => void
}) {
  const { data, error } = useLoad(workspaceId, version, () => worktree.files(workspaceId))
  // Pastas começam fechadas, menos as que têm mudanças.
  const [toggled, setToggled] = useState<Record<string, boolean>>({})
  const status = useMemo(() => new Map(changes.map((c) => [c.path, c.status])), [changes])
  const q = query.trim().toLowerCase()
  const tree = useMemo(
    () => buildTree((data ?? []).filter((p) => !q || p.toLowerCase().includes(q))),
    [data, q],
  )

  if (error) return <div className="empty-block">{error}</div>
  if (!data) return <div className="empty-block">Loading…</div>
  if (!tree.length) return <div className="empty-block">{q ? `No files match “${query}”.` : 'No files.'}</div>

  const hasChange = (dir: string) => changes.some((c) => c.path.startsWith(`${dir}/`))
  const render = (nodes: TreeNode[], depth: number) =>
    nodes.map((n) => {
      const pad = 20 + depth * 16
      if (!n.file) {
        const open = !!q || (toggled[n.path] ?? hasChange(n.path))
        return (
          <li key={n.path}>
            <button
              className="tree-row"
              style={{ paddingLeft: pad }}
              aria-expanded={open}
              onClick={() => setToggled({ ...toggled, [n.path]: !open })}
            >
              {open ? (
                <ChevronDown size={14} className="icon" aria-hidden="true" />
              ) : (
                <ChevronRight size={14} className="icon" aria-hidden="true" />
              )}
              {open ? (
                <FolderOpen size={14} className="icon" aria-hidden="true" />
              ) : (
                <Folder size={14} className="icon" aria-hidden="true" />
              )}
              <span>{n.name}</span>
            </button>
            {open && <ul>{render(n.children, depth + 1)}</ul>}
          </li>
        )
      }
      const s = status.get(n.path)
      return (
        <li key={n.path}>
          <button className="tree-row" style={{ paddingLeft: pad + 18 }} onClick={() => onOpen(n.path)}>
            <FileText size={14} className="icon" aria-hidden="true" />
            <span className="tree-name">{n.name}</span>
            {s && (
              <span className="tree-status mono" data-s={s === 'added' ? 'A' : 'M'} aria-label={s}>
                {s === 'added' ? 'A' : s === 'renamed' ? 'R' : 'M'}
              </span>
            )}
          </button>
        </li>
      )
    })

  return <ul className="tree">{render(tree, 0)}</ul>
}

const size = (bytes: number) => (bytes < 1024 ? `${bytes} B` : `${Math.round(bytes / 1024)} KB`)

export function ArtifactsPanel({
  artifacts,
  changes,
  onOpen,
  onOpenChanges,
}: {
  artifacts: ArtifactDto[]
  changes: ChangeDto[]
  onOpen: (path: string) => void
  onOpenChanges: () => void
}) {
  const add = changes.reduce((n, f) => n + f.additions, 0)
  if (!changes.length && !artifacts.length)
    return (
      <div className="empty-block">
        No artifacts yet. Files Claude saves to <span className="mono">.context/</span> in this workspace (reports,
        screenshots, pages) show up here.
      </div>
    )
  return (
    <ul className="artifact-list">
      {changes.length > 0 && (
        <li>
          <button onClick={onOpenChanges}>
            <span>Code changes</span>
            <span className="mono faint">
              {plural(changes.length, 'file')} · +{add}
            </span>
          </button>
        </li>
      )}
      {artifacts.map((a) => (
        <li key={a.path}>
          <button onClick={() => onOpen(a.path)}>
            <span>{a.path.slice('.context/'.length)}</span>
            <span className="mono faint">{size(a.size)}</span>
          </button>
        </li>
      ))}
    </ul>
  )
}
