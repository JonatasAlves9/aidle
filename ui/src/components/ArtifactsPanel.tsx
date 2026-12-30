// SPDX-License-Identifier: AGPL-3.0-or-later
// O que o agente produziu, em cartões: as mudanças de código e os arquivos de `.context/`.
import type { ArtifactDto } from '../api/generated/ArtifactDto'
import type { ChangeDto } from '../api/generated/ChangeDto'
import type { PullRequestDto } from '../api/generated/PullRequestDto'
import { worktree } from '../api/client'
import { plural } from '../state/format'
import { useLoad } from '../state/useWorktree'
import { DownloadButton } from './ArtifactCard'

type Kind = 'md' | 'html' | 'image' | 'file'

const kindOf = (path: string): Kind => {
  const extension = path.slice(path.lastIndexOf('.') + 1).toLowerCase()
  if (extension === 'md') return 'md'
  if (extension === 'html' || extension === 'htm') return 'html'
  return ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg'].includes(extension) ? 'image' : 'file'
}

const size = (bytes: number) => (bytes < 1024 ? `${bytes} B` : `${Math.round(bytes / 1024)} KB`)

/** Miniaturas desenhadas, uma por tipo. */
function Thumb({ kind }: { kind: Kind }) {
  return (
    <svg viewBox="0 0 160 100" width="160" height="100" aria-hidden="true">
      <rect x="20" y="8" width="120" height="84" rx="4" fill="var(--raised)" stroke="var(--border)" />
      {(kind === 'md' || kind === 'file') && (
        <g fill="var(--control)">
          <rect x="32" y="20" width="52" height="6" rx="2" fill="var(--faint)" />
          <rect x="32" y="34" width="96" height="4" rx="2" />
          <rect x="32" y="44" width="88" height="4" rx="2" />
          <rect x="32" y="54" width="92" height="4" rx="2" />
          <rect x="32" y="68" width="60" height="4" rx="2" />
        </g>
      )}
      {kind === 'html' && (
        <g>
          <rect x="20" y="8" width="120" height="14" rx="4" fill="var(--control)" />
          <rect x="30" y="30" width="50" height="50" rx="3" fill="var(--control)" />
          <rect x="88" y="30" width="42" height="10" rx="2" fill="var(--faint)" />
          <rect x="88" y="46" width="42" height="6" rx="2" fill="var(--control)" />
          <rect x="88" y="58" width="34" height="6" rx="2" fill="var(--control)" />
        </g>
      )}
      {kind === 'image' && (
        <g fill="var(--control)">
          <rect x="34" y="52" width="14" height="30" />
          <rect x="54" y="38" width="14" height="44" />
          <rect x="74" y="60" width="14" height="22" />
          <rect x="94" y="24" width="14" height="58" fill="var(--faint)" />
          <rect x="114" y="46" width="14" height="36" />
        </g>
      )}
    </svg>
  )
}

/** A própria imagem como miniatura; se não der para carregar, o desenho genérico. */
function ImageThumb({ workspaceId, path, modifiedAt }: { workspaceId: string; path: string; modifiedAt: number }) {
  // `modifiedAt` entra na versão: se o agente refizer a imagem, a miniatura acompanha.
  const { data } = useLoad(`thumb:${workspaceId}/${path}`, String(modifiedAt), () => worktree.file(workspaceId, path))
  if (data?.encoding !== 'base64') return <Thumb kind="image" />
  return <img className="artifact-img" src={`data:${data.mime};base64,${data.content}`} alt="" loading="lazy" />
}

function CodeChangesThumb() {
  const widths = [42, 66, 52, 30]
  return (
    <svg viewBox="0 0 160 100" width="160" height="100" aria-hidden="true">
      <rect x="20" y="8" width="120" height="84" rx="4" fill="var(--raised)" stroke="var(--border)" />
      {widths.map((w, i) => (
        <g key={w}>
          <rect x="24" y={20 + i * 16} width="112" height="12" fill="var(--diff-add)" />
          <rect x="30" y={24 + i * 16} width="3" height="4" fill="var(--positive)" />
          <rect x="40" y={24 + i * 16} width={w} height="4" rx="2" fill="var(--positive)" />
        </g>
      ))}
    </svg>
  )
}

function PrThumb() {
  return (
    <svg viewBox="0 0 160 100" width="160" height="100" aria-hidden="true">
      <rect x="20" y="8" width="120" height="84" rx="4" fill="var(--raised)" stroke="var(--border)" />
      <circle cx="36" cy="26" r="4" fill="none" stroke="var(--faint)" strokeWidth="2" />
      <rect x="46" y="23" width="30" height="6" rx="2" fill="var(--faint)" />
      <rect x="32" y="42" width="96" height="4" rx="2" fill="var(--control)" />
      <rect x="32" y="52" width="80" height="4" rx="2" fill="var(--control)" />
      <rect x="32" y="62" width="88" height="4" rx="2" fill="var(--control)" />
    </svg>
  )
}

export function ArtifactsPanel({
  workspaceId,
  artifacts,
  changes,
  onOpen,
  onOpenChanges,
  pr,
  onOpenPr,
}: {
  workspaceId: string
  artifacts: ArtifactDto[]
  changes: ChangeDto[]
  onOpen: (path: string, keep?: boolean) => void
  onOpenChanges: () => void
  pr: PullRequestDto | null
  onOpenPr: () => void
}) {
  const add = changes.reduce((n, f) => n + f.additions, 0)
  if (!changes.length && !artifacts.length && !pr)
    return (
      <div className="empty-block">
        No artifacts yet. Files Claude saves to <span className="mono">.context/</span> in this workspace (reports,
        screenshots, pages) show up here.
      </div>
    )
  return (
    <ul className="artifacts">
      {changes.length > 0 && (
        <li>
          <button className="artifact" onClick={onOpenChanges}>
            <span className="artifact-thumb">
              <CodeChangesThumb />
            </span>
            <span className="artifact-meta">
              <span className="mono" style={{ color: 'var(--positive)' }}>
                +{add}
              </span>
              <span className="mono faint">{plural(changes.length, 'file')}</span>
            </span>
            <span className="artifact-name">Code changes</span>
          </button>
        </li>
      )}
      {pr && (
        <li>
          <button className="artifact" onClick={onOpenPr}>
            <span className="artifact-thumb">
              <PrThumb />
            </span>
            <span className="artifact-meta">
              <span className="mono">#{pr.number}</span>
              <span className="mono faint">{pr.state}</span>
            </span>
            <span className="artifact-name" title={pr.title}>
              {pr.title}
            </span>
          </button>
        </li>
      )}
      {artifacts.map((a) => {
        const kind = kindOf(a.path)
        const name = a.path.slice('.context/'.length)
        return (
          <li key={a.path} className="artifact-item">
            <DownloadButton workspaceId={workspaceId} path={a.path} className="icon-btn artifact-dl" />
            <button className="artifact" onClick={() => onOpen(a.path)} onDoubleClick={() => onOpen(a.path, true)}>
              <span className="artifact-thumb">
                {kind === 'image' ? (
                  <ImageThumb workspaceId={workspaceId} path={a.path} modifiedAt={a.modifiedAt} />
                ) : (
                  <Thumb kind={kind} />
                )}
              </span>
              <span className="artifact-meta">
                <span className="mono faint">{a.path.slice(a.path.lastIndexOf('.') + 1).toUpperCase()}</span>
                <span className="mono faint">{size(a.size)}</span>
              </span>
              <span className="artifact-name" title={name}>
                {name}
              </span>
            </button>
          </li>
        )
      })}
    </ul>
  )
}
