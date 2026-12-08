// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useState } from 'react'
import { Check, CircleAlert, Copy, Plus, RotateCw, Trash2 } from 'lucide-react'
import { catalogs } from '../api/client'
import type { McpEntryDto } from '../api/generated/McpEntryDto'
import type { McpScopeDto } from '../api/generated/McpScopeDto'
import type { McpTransportDto } from '../api/generated/McpTransportDto'
import { loadCatalog, reloadCatalog, useCatalog } from '../state/catalog'
import { useStore } from '../state/ctx'
import { message, plural } from '../state/format'
import { useSubmit } from '../state/useSubmit'
import { Actions, Modal } from './dialog'

const STATUS: Record<string, string> = {
  'needs-auth': 'Needs auth',
  pending: 'Connecting',
  failed: 'Failed',
  disabled: 'Disabled',
}

function Server({ workspaceId, server }: { workspaceId: string; server: McpEntryDto }) {
  const [confirming, setConfirming] = useState(false)
  const [copied, setCopied] = useState(false)
  const { busy, error, run } = useSubmit()
  const { name, status } = server
  const scope = server.scope === 'user' || server.scope === 'local' ? server.scope : null
  const login = `claude mcp login "${name}"`
  const remove = (from: McpScopeDto) =>
    run(async () => {
      await catalogs.removeMcp(workspaceId, name, from)
      reloadCatalog(workspaceId)
    })

  return (
    <li>
      <div className="mcp-row">
        <span className="mcp-initial" aria-hidden="true">
          {name[0]?.toUpperCase()}
        </span>
        <span className="menu-label" title={name}>
          {name}
        </span>
        {status === 'connected' ? (
          <>
            <span className="faint">{plural(server.tools, 'tool')}</span>
            <Check size={14} className="icon" stroke="var(--positive)" aria-label="Connected" role="img" />
          </>
        ) : (
          <>
            <span className="faint">{STATUS[status] ?? status}</span>
            <CircleAlert
              size={14}
              className="icon"
              stroke={status === 'failed' ? 'var(--negative)' : 'var(--warning)'}
              aria-hidden="true"
            />
          </>
        )}
        {status === 'needs-auth' && (
          <button
            type="button"
            className="mcp-action"
            aria-label={`Copy the sign-in command for ${name}`}
            title={`Copy "${login}" to run in a terminal`}
            onClick={() => void navigator.clipboard.writeText(login).then(() => setCopied(true))}
          >
            <Copy size={14} className="icon" aria-hidden="true" />
          </button>
        )}
        {scope && !confirming && (
          <button
            type="button"
            className="mcp-action"
            aria-label={`Remove ${name}`}
            title="Remove"
            onClick={() => setConfirming(true)}
          >
            <Trash2 size={14} className="icon" aria-hidden="true" />
          </button>
        )}
      </div>
      {copied && <p className="menu-note">Copied. Run it in a terminal, then refresh.</p>}
      {scope && confirming && (
        <div className="mcp-confirm">
          <span>Remove from {scope === 'user' ? 'all your projects' : 'this repository'}?</span>
          <button type="button" className="btn btn--sm" disabled={busy} onClick={() => remove(scope)}>
            {busy ? 'Removing…' : 'Remove'}
          </button>
          <button type="button" className="btn btn--sm btn--text" onClick={() => setConfirming(false)}>
            Keep
          </button>
        </div>
      )}
      {error && <p className="form-error mcp-error">{error.text}</p>}
    </li>
  )
}

/** O conteúdo do menu de MCPs. Montado a cada abertura. */
export function McpMenu({ workspaceId, close }: { workspaceId: string; close: () => void }) {
  const { actions } = useStore()
  const { data, error, loading } = useCatalog(workspaceId)
  useEffect(() => loadCatalog(workspaceId), [workspaceId])
  const servers = data?.mcpServers

  return (
    <div className="menu-list mcp-list">
      <h3>MCPs</h3>
      {!servers && loading && <p className="menu-empty">Asking Claude Code…</p>}
      {error && <p className="form-error mcp-error">{message(error)}</p>}
      {servers?.length === 0 && <p className="menu-empty">Claude Code has no MCP servers here.</p>}
      {!!servers?.length && (
        <ul>
          {servers.map((m) => (
            <Server key={`${m.scope}:${m.name}`} workspaceId={workspaceId} server={m} />
          ))}
        </ul>
      )}
      <hr />
      <button
        type="button"
        className="menu-row"
        onClick={() => {
          actions.openDialog({ type: 'add-mcp', workspaceId })
          close()
        }}
      >
        <Plus size={16} className="icon" aria-hidden="true" />
        <span className="menu-label">Add MCP server</span>
      </button>
      <button type="button" className="menu-row" disabled={loading} onClick={() => loadCatalog(workspaceId, true)}>
        <RotateCw size={16} className="icon" aria-hidden="true" />
        <span className="menu-label">{loading ? 'Refreshing…' : 'Refresh'}</span>
      </button>
    </div>
  )
}

/** Separa uma linha de comando como o shell faria com aspas simples e duplas. */
const words = (line: string) =>
  (line.match(/(?:[^\s"']+|"[^"]*"|'[^']*')+/g) ?? []).map((w) => w.replace(/"([^"]*)"|'([^']*)'/g, '$1$2'))

/** Uma entrada por linha, `Nome: valor` (cabeçalho) ou `NOME=valor` (ambiente). */
function pairs(text: string, separator: string): Record<string, string> | null {
  const out: Record<string, string> = {}
  for (const line of text.split('\n').filter((l) => l.trim())) {
    const at = line.indexOf(separator)
    if (at < 1) return null
    out[line.slice(0, at).trim()] = line.slice(at + 1).trim()
  }
  return out
}

const NAME = /^[A-Za-z0-9_][A-Za-z0-9_-]*$/

export function AddMcpServer({ workspaceId }: { workspaceId: string }) {
  const { actions } = useStore()
  const [name, setName] = useState('')
  const [transport, setTransport] = useState<McpTransportDto>('http')
  const [target, setTarget] = useState('')
  const [extra, setExtra] = useState('')
  const [scope, setScope] = useState<McpScopeDto>('local')
  const { busy, error, run } = useSubmit()

  const local = transport === 'stdio'
  const values = pairs(extra, local ? '=' : ':')
  const invalidName = !!name && !NAME.test(name)
  const valid = NAME.test(name) && !!target.trim() && !!values

  const submit = () => {
    if (!valid || busy) return
    const [command, ...args] = words(target)
    run(async () => {
      await catalogs.addMcp(workspaceId, {
        name,
        scope,
        transport,
        values: values!,
        ...(local ? { command, args } : { url: target.trim() }),
      })
      reloadCatalog(workspaceId)
      actions.openDialog(null)
    })
  }

  return (
    <Modal title="Add MCP server" className="mcp-dialog" onSubmit={submit}>
      <label className="field">
        <span>Name</span>
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="sentry" autoFocus spellCheck={false} />
        {invalidName && <small>Use letters, numbers, - and _.</small>}
      </label>
      <label className="field">
        <span>Type</span>
        <select value={transport} onChange={(e) => setTransport(e.target.value as McpTransportDto)}>
          <option value="http">Remote (HTTP)</option>
          <option value="sse">Remote (SSE)</option>
          <option value="stdio">Local command (stdio)</option>
        </select>
      </label>
      <label className="field">
        <span>{local ? 'Command' : 'URL'}</span>
        <input
          value={target}
          onChange={(e) => setTarget(e.target.value)}
          placeholder={local ? 'npx -y @modelcontextprotocol/server-filesystem .' : 'https://mcp.sentry.dev/mcp'}
          spellCheck={false}
        />
      </label>
      <label className="field">
        <span>{local ? 'Environment variables' : 'Headers'} (optional)</span>
        <textarea
          value={extra}
          rows={3}
          onChange={(e) => setExtra(e.target.value)}
          placeholder={local ? 'API_KEY=…' : 'Authorization: Bearer …'}
          spellCheck={false}
        />
        <small>
          {values ? 'One per line. Saved as plain text in your Claude Code config.' : `Write each line as ${local ? 'NAME=value' : 'Name: value'}.`}
        </small>
      </label>
      <fieldset className="field">
        <legend>Available in</legend>
        {(
          [
            { value: 'local', label: 'This repository' },
            { value: 'user', label: 'All my projects' },
          ] as const
        ).map((o) => (
          <label key={o.value} className="choice">
            <input type="radio" name="scope" checked={scope === o.value} onChange={() => setScope(o.value)} />
            <span>{o.label}</span>
          </label>
        ))}
      </fieldset>
      {error && <p className="form-error">{error.text}</p>}
      <Actions>
        <button type="submit" className="btn btn--primary" disabled={!valid || busy}>
          {busy ? 'Adding…' : 'Add server'}
        </button>
      </Actions>
    </Modal>
  )
}
