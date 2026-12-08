// SPDX-License-Identifier: AGPL-3.0-or-later
import { useMemo, useState } from 'react'
import { ChevronDown, ChevronRight, Folder, FolderOpen } from 'lucide-react'
import { worktree } from '../api/client'
import type { ChangeDto } from '../api/generated/ChangeDto'
import { useLoad } from '../state/useWorktree'
import { FileIcon } from './FileIcon'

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
  onOpen: (path: string, keep?: boolean) => void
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
                <FolderOpen size={14} className="icon file-icon" data-hue="folder" aria-hidden="true" />
              ) : (
                <Folder size={14} className="icon file-icon" data-hue="folder" aria-hidden="true" />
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
          <button
            className="tree-row"
            style={{ paddingLeft: pad + 18 }}
            data-change={s}
            onClick={() => onOpen(n.path)}
            onDoubleClick={() => onOpen(n.path, true)}
          >
            <FileIcon path={n.path} />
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

