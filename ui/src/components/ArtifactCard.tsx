// SPDX-License-Identifier: AGPL-3.0-or-later
// Um arquivo que o agente guardou em `.context/`: cartão no chat e botão de baixar.
import { useEffect, useState } from 'react'
import { Check, Download, LoaderCircle } from 'lucide-react'
import { worktree } from '../api/client'
import { useStore } from '../state/ctx'
import { message } from '../state/format'
import { useLoad } from '../state/useWorktree'
import { FileIcon } from './FileIcon'

const IMAGE = /\.(png|jpe?g|gif|webp|svg)$/i

const home = (path: string) => path.replace(/^(\/Users|\/home)\/[^/]+/, '~')

type Phase = { kind: 'idle' } | { kind: 'saving' } | { kind: 'saved'; to: string } | { kind: 'failed'; why: string }

function useDownload(workspaceId: string, path: string) {
  const [phase, setPhase] = useState<Phase>({ kind: 'idle' })
  // O aviso de "salvo" some sozinho; baixar de novo gera outra cópia.
  useEffect(() => {
    if (phase.kind !== 'saved') return
    const t = setTimeout(() => setPhase({ kind: 'idle' }), 6000)
    return () => clearTimeout(t)
  }, [phase])
  const run = () => {
    setPhase({ kind: 'saving' })
    worktree.exportArtifact(workspaceId, path).then(
      (r) => setPhase({ kind: 'saved', to: home(r.savedTo) }),
      (e) => setPhase({ kind: 'failed', why: message(e) }),
    )
  }
  return { phase, run }
}

const label = (phase: Phase) =>
  phase.kind === 'saved' ? `Saved to ${phase.to}` : phase.kind === 'failed' ? phase.why : 'Download to your Downloads folder'

/** Só o ícone, para barras e cartões pequenos. */
export function DownloadButton({ workspaceId, path, className }: { workspaceId: string; path: string; className?: string }) {
  const { phase, run } = useDownload(workspaceId, path)
  return (
    <button
      className={className ?? 'icon-btn'}
      aria-label={`Download ${path.split('/').pop()}`}
      title={label(phase)}
      disabled={phase.kind === 'saving'}
      onClick={run}
    >
      {phase.kind === 'saving' ? (
        <LoaderCircle size={14} className="icon spin" aria-hidden="true" />
      ) : phase.kind === 'saved' ? (
        <Check size={14} className="icon" stroke="var(--positive)" aria-hidden="true" />
      ) : (
        <Download size={14} className="icon" aria-hidden="true" />
      )}
    </button>
  )
}

/** Cartão no chat: miniatura (ou ícone), nome, e Open / Download. */
export function ArtifactCard({ workspaceId, path, size }: { workspaceId: string; path: string; size?: number }) {
  const { actions } = useStore()
  const { phase, run } = useDownload(workspaceId, path)
  const image = IMAGE.test(path)
  const { data, error } = useLoad(`card:${workspaceId}/${path}`, '', () =>
    image ? worktree.file(workspaceId, path) : Promise.resolve(undefined),
  )
  const name = path.slice('.context/'.length)
  const thumb = data?.encoding === 'base64' ? `data:${data.mime};base64,${data.content}` : undefined
  // Arquivo que sumiu (ou nunca existiu): sem cartão para nada.
  if (error) return null
  return (
    <div className="chat-artifact" role="group" aria-label={`File ${name}`}>
      <button className="chat-artifact-main" onClick={() => actions.openFile(workspaceId, path)} title="Open">
        <span className="chat-artifact-thumb">
          {thumb ? <img src={thumb} alt="" /> : <FileIcon path={path} size={22} />}
        </span>
        <span className="chat-artifact-text">
          <span className="chat-artifact-name">{name}</span>
          <span className="chat-artifact-sub mono">
            {phase.kind === 'saved'
              ? `Saved to ${phase.to}`
              : phase.kind === 'failed'
                ? phase.why
                : size !== undefined
                  ? `${size < 1024 ? `${size} B` : size < 1048576 ? `${Math.round(size / 1024)} KB` : `${(size / 1048576).toFixed(1)} MB`}`
                  : 'Click to open'}
          </span>
        </span>
      </button>
      <button className="btn btn--sm" disabled={phase.kind === 'saving'} onClick={run}>
        <Download size={14} className="icon" aria-hidden="true" />
        {phase.kind === 'saved' ? 'Saved' : 'Download'}
      </button>
    </div>
  )
}
