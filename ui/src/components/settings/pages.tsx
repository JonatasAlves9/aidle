import { useEffect, useRef, useState } from 'react'
import { Check, Copy, ExternalLink, Plus, Trash2, Volume2 } from 'lucide-react'
import { repos } from '../../mock/data'
import { useStore } from '../../state/ctx'
import { money } from '../../state/derive'
import { MODELS } from '../../state/format'
import { resetSettings } from '../../state/settings'
import type { PermissionMode } from '../../types'
import { Row, Segmented, Select, TextArea, TextField, Toggle } from './parts'

const MODEL_OPTIONS = MODELS.map((m) => ({ value: m, label: m }))
const MODE_OPTIONS: { value: PermissionMode; label: string }[] = [
  { value: 'ask', label: 'Ask' },
  { value: 'plan', label: 'Plan' },
  { value: 'accept-edits', label: 'Accept edits' },
]

function useSettings() {
  const { state, actions } = useStore()
  return { s: state.settings, set: actions.setSettings, state, actions }
}

// ── General ──────────────────────────────────────────────────────────────────────────
function beep(kind: 'chime' | 'ping') {
  try {
    const ctx = new AudioContext()
    const notes = kind === 'chime' ? [660, 880] : [1040]
    notes.forEach((hz, i) => {
      const osc = ctx.createOscillator()
      const gain = ctx.createGain()
      osc.frequency.value = hz
      gain.gain.setValueAtTime(0.0001, ctx.currentTime + i * 0.16)
      gain.gain.exponentialRampToValueAtTime(0.15, ctx.currentTime + i * 0.16 + 0.02)
      gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + i * 0.16 + 0.3)
      osc.connect(gain).connect(ctx.destination)
      osc.start(ctx.currentTime + i * 0.16)
      osc.stop(ctx.currentTime + i * 0.16 + 0.32)
    })
    window.setTimeout(() => void ctx.close(), 900)
  } catch {
    /* sem áudio: ignora */
  }
}

export function General() {
  const { s, set } = useSettings()
  return (
    <>
      <Row title="Send messages with" desc="Choose which key combination sends messages" hint="Use ⇧↵ for new lines">
        <Select
          label="Send key"
          value={s.sendKey}
          onChange={(v) => set({ sendKey: v })}
          options={[
            { value: 'enter', label: 'Enter' },
            { value: 'mod-enter', label: '⌘ Enter / Ctrl Enter' },
          ]}
        />
      </Row>
      <Row title="Follow-up behavior" desc="Queue messages to send after the agent finishes, or steer the agent mid-turn." hint="Use ⌘↵ to queue">
        <Select
          label="Follow-up behavior"
          value={s.followUp}
          onChange={(v) => set({ followUp: v })}
          options={[
            { value: 'steer', label: 'Steer' },
            { value: 'queue', label: 'Queue' },
          ]}
        />
      </Row>
      <Row title="Agent notifications" desc="Get notified when an agent finishes working or needs you.">
        <Toggle label="Agent notifications" checked={s.notifications} onChange={(v) => set({ notifications: v })} />
      </Row>
      <Row title="Completion sound" desc="Choose what plays when an agent finishes working in a chat.">
        <div className="srow-inline">
          <Select
            label="Completion sound"
            value={s.sound}
            onChange={(v) => set({ sound: v })}
            options={[
              { value: 'none', label: 'None' },
              { value: 'chime', label: 'Chime' },
              { value: 'ping', label: 'Ping' },
            ]}
          />
          <button className="btn btn--sm btn--text" disabled={s.sound === 'none'} onClick={() => s.sound !== 'none' && beep(s.sound)}>
            <Volume2 size={14} className="icon" aria-hidden="true" />
            Test
          </button>
        </div>
      </Row>
      <Row title="Arrange workspaces manually" desc="Drag workspaces in the sidebar instead of grouping them by status.">
        <Toggle label="Arrange workspaces manually" checked={s.manualOrder} onChange={(v) => set({ manualOrder: v })} />
      </Row>
      <Row title="Auto-convert long text" desc="Convert pasted text over 5000 characters into text attachments.">
        <Toggle label="Auto-convert long text" checked={s.longText} onChange={(v) => set({ longText: v })} />
      </Row>
      <Row title="Keep the computer awake while agents run" desc="Prevents sleep during long runs." hint="Desktop app only">
        <Toggle label="Keep awake" checked={s.caffeinate} onChange={(v) => set({ caffeinate: v })} />
      </Row>
    </>
  )
}

// ── Account ──────────────────────────────────────────────────────────────────────────
const DEVICE_CODE = 'WDJB-MJHT'

function GitHubRow() {
  const { s, set } = useSettings()
  const [phase, setPhase] = useState<'idle' | 'code' | 'waiting'>('idle')
  const [copied, setCopied] = useState(false)
  const timer = useRef<number | undefined>(undefined)
  useEffect(() => () => window.clearTimeout(timer.current), [])

  const start = () => {
    setPhase('code')
    setCopied(false)
  }
  const authorized = () => {
    setPhase('waiting')
    timer.current = window.setTimeout(() => {
      set({ github: { connected: true, login: 'JonatasAlves9' } })
      setPhase('idle')
    }, 1800)
  }

  if (s.github.connected)
    return (
      <Row title="GitHub" desc={<>Connected as <strong>@{s.github.login}</strong> through the GitHub CLI. Used to create pull requests and read checks.</>}>
        <button className="btn" onClick={() => set({ github: { connected: false, login: '' } })}>
          Sign out
        </button>
      </Row>
    )

  return (
    <>
      <Row title="GitHub" desc="Not connected. Sign in to create pull requests and see checks. Aidle runs gh auth login for you, so you don't need a terminal.">
        {phase === 'idle' && (
          <button className="btn btn--primary" onClick={start}>
            Sign in with GitHub
          </button>
        )}
      </Row>
      {phase !== 'idle' && (
        <div className="device" role="group" aria-label="GitHub device sign-in">
          <ol>
            <li>
              Copy your one-time code
              <div className="device-code">
                <code>{DEVICE_CODE}</code>
                <button
                  className="btn btn--sm"
                  onClick={() => {
                    void navigator.clipboard?.writeText(DEVICE_CODE)
                    setCopied(true)
                  }}
                >
                  {copied ? <Check size={14} className="icon" aria-hidden="true" /> : <Copy size={14} className="icon" aria-hidden="true" />}
                  {copied ? 'Copied' : 'Copy'}
                </button>
              </div>
            </li>
            <li>
              Open GitHub and paste it
              <div>
                <a className="btn btn--sm" href="https://github.com/login/device" target="_blank" rel="noreferrer">
                  <ExternalLink size={14} className="icon" aria-hidden="true" />
                  github.com/login/device
                </a>
              </div>
            </li>
            <li>
              Authorize, then come back here
              <div>
                <button className="btn btn--sm btn--primary" disabled={phase === 'waiting'} onClick={authorized}>
                  {phase === 'waiting' ? 'Checking…' : "I've authorized"}
                </button>
                <button className="btn btn--sm btn--text" onClick={() => setPhase('idle')}>
                  Cancel
                </button>
              </div>
            </li>
          </ol>
          <p className="hint">Prototype: the code is fake and nothing is sent to GitHub. The real flow waits for GitHub on its own.</p>
        </div>
      )}
    </>
  )
}

export function Account() {
  const { s, set } = useSettings()
  return (
    <>
      <GitHubRow />
      <Row title="Claude Code" desc="The agent Aidle drives. It uses your own Claude Code login and settings.">
        <span className="status" data-tone="positive">Found</span>
      </Row>
      <Row title="Claude Code path" desc="Leave as is unless claude is not on your PATH." stacked>
        <TextField label="Claude Code path" mono value={s.claudePath} onChange={(v) => set({ claudePath: v })} />
      </Row>
      <Row title="Local daemon" desc="The background service that runs agents, terminals and git.">
        <span className="status" data-tone="positive">Connected · 127.0.0.1:7433</span>
      </Row>
    </>
  )
}

// ── Usage ────────────────────────────────────────────────────────────────────────────
export function Usage() {
  const { state } = useSettings()
  const sessions = Object.values(state.sessions)
  const total = Math.round(sessions.reduce((n, x) => n + x.costUsd, 0) * 100) / 100
  const byModel = new Map<string, number>()
  for (const x of sessions) byModel.set(x.model, (byModel.get(x.model) ?? 0) + x.costUsd)
  const byWorkspace = state.workspaces
    .map((w) => ({ w, usd: w.sessionIds.reduce((n, id) => n + (state.sessions[id]?.costUsd ?? 0), 0), count: w.sessionIds.length }))
    .filter((x) => x.usd > 0)
    .sort((a, b) => b.usd - a.usd)
  return (
    <>
      <Row title="Today" desc="Cost of every session in this prototype, in USD.">
        <span className="stat big">{money(total)}</span>
      </Row>
      <Row title="By model" stacked>
        <table className="stable">
          <tbody>
            {[...byModel].sort((a, b) => b[1] - a[1]).map(([m, usd]) => (
              <tr key={m}>
                <td>{m}</td>
                <td className="num">{money(Math.round(usd * 100) / 100)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Row>
      <Row title="By workspace" stacked>
        <table className="stable">
          <thead>
            <tr>
              <th>Workspace</th>
              <th className="num">Sessions</th>
              <th className="num">Cost</th>
            </tr>
          </thead>
          <tbody>
            {byWorkspace.map(({ w, usd, count }) => (
              <tr key={w.id}>
                <td>{w.name}</td>
                <td className="num">{count}</td>
                <td className="num">{money(Math.round(usd * 100) / 100)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Row>
    </>
  )
}

// ── Appearance ───────────────────────────────────────────────────────────────────────
export function Appearance() {
  const { s, set, state, actions } = useSettings()
  return (
    <>
      <Row title="Theme" desc="Aidle is dark by default.">
        <Segmented
          label="Theme"
          value={state.theme}
          onChange={actions.setTheme}
          options={[
            { value: 'dark', label: 'Dark' },
            { value: 'light', label: 'Light' },
          ]}
        />
      </Row>
      <Row title="Reduce motion" desc="Turn off transitions and spinners.">
        <Toggle label="Reduce motion" checked={s.reduceMotion} onChange={(v) => set({ reduceMotion: v })} />
      </Row>
    </>
  )
}

// ── Keyboard shortcuts ───────────────────────────────────────────────────────────────
export function Shortcuts() {
  const { s } = useSettings()
  const rows: [string, string[], string?][] = [
    ['Send message', s.sendKey === 'enter' ? ['↵'] : ['⌘', '↵']],
    ['New line in message', ['⇧', '↵']],
    ['Close dialog or menu', ['Esc']],
    ['Open settings', ['⌘', ','], 'Desktop app'],
    ['New workspace', ['⌘', 'N'], 'Desktop app'],
    ['Focus the message box', ['⌘', 'L'], 'Desktop app'],
    ['Queue a follow-up', ['⌘', '↵'], 'Desktop app'],
  ]
  return (
    <>
      <p className="spage-note">Rebinding arrives with the desktop app. Browsers reserve some of these keys.</p>
      {rows.map(([name, keys, note]) => (
        <Row key={name} title={name} hint={note}>
          <span className="keys">
            {keys.map((k) => (
              <kbd key={k}>{k}</kbd>
            ))}
          </span>
        </Row>
      ))}
    </>
  )
}

// ── Default models ───────────────────────────────────────────────────────────────────
export function Models() {
  const { s, set } = useSettings()
  return (
    <>
      <Row title="New sessions" desc="Model used when you start a session.">
        <Select label="Default model" value={s.defaultModel} options={MODEL_OPTIONS} onChange={(v) => set({ defaultModel: v })} />
      </Row>
      <Row title="Permission mode" desc="How a new session handles tool permissions.">
        <Segmented label="Permission mode" value={s.defaultMode} options={MODE_OPTIONS} onChange={(v) => set({ defaultMode: v })} />
      </Row>
      <Row title="Pull request descriptions" desc="Model that writes PR titles and descriptions.">
        <Select label="PR model" value={s.prModel} options={MODEL_OPTIONS} onChange={(v) => set({ prModel: v })} />
      </Row>
      <Row title="Review" desc="Model used by the Review button.">
        <Select label="Review model" value={s.reviewModel} options={MODEL_OPTIONS} onChange={(v) => set({ reviewModel: v })} />
      </Row>
    </>
  )
}

// ── Artifacts ────────────────────────────────────────────────────────────────────────
export function Artifacts() {
  const { s, set } = useSettings()
  return (
    <>
      <Row title="Artifacts folder" desc="Files the agent saves here show up in the Artifacts tab of the workspace.">
        <code>.context/</code>
      </Row>
      <Row title="Open new artifacts automatically" desc="Switch the right panel to Artifacts when the agent saves a file.">
        <Toggle label="Open new artifacts automatically" checked={s.artifactsAutoOpen} onChange={(v) => set({ artifactsAutoOpen: v })} />
      </Row>
      <Row title="Keep artifacts out of git" desc="Add .context/ to the worktree's local exclude list, so it never lands in a commit.">
        <Toggle label="Keep artifacts out of git" checked={s.artifactsIgnore} onChange={(v) => set({ artifactsIgnore: v })} />
      </Row>
    </>
  )
}

// ── Git ──────────────────────────────────────────────────────────────────────────────
export function Git() {
  const { s, set, actions } = useSettings()
  return (
    <>
      <Row title="Branch prefix" desc="Added to the name of every new workspace branch." hint={`Example: ${s.branchPrefix}nairobi`}>
        <TextField label="Branch prefix" mono width={180} value={s.branchPrefix} onChange={(v) => set({ branchPrefix: v.replace(/\s+/g, '') })} />
      </Row>
      <Row title="Default base branch" desc="What new workspaces branch from. Each repository can override it.">
        <Select label="Default base branch" value={s.defaultBase} options={['main', 'develop']} onChange={(v) => set({ defaultBase: v })} />
      </Row>
      <Row title="Create pull requests as drafts" desc="Open new PRs as drafts, ready for you to review first.">
        <Toggle label="Create pull requests as drafts" checked={s.draftPr} onChange={(v) => set({ draftPr: v })} />
      </Row>
      <Row title="Delete the branch after merge" desc="Remove the remote branch and the worktree's local branch once the PR merges.">
        <Toggle label="Delete the branch after merge" checked={s.deleteBranch} onChange={(v) => set({ deleteBranch: v })} />
      </Row>
      <Row title="GitHub connection" desc={s.github.connected ? `Connected as @${s.github.login}.` : 'Not connected.'}>
        <button className="btn" onClick={() => actions.go({ name: 'settings', section: 'account' })}>
          Open account
        </button>
      </Row>
    </>
  )
}

// ── Agents ───────────────────────────────────────────────────────────────────────────
export function Agents() {
  const { s, set } = useSettings()
  return (
    <>
      <Row title="Claude Code" desc="The only agent for now. More agents arrive later.">
        <span className="status" data-tone="positive">Found</span>
      </Row>
      <Row title="Permission prompts" desc="Aidle asks you in the app, before a tool runs. Nothing is approved silently.">
        <span className="status">Always on</span>
      </Row>
      <Row title="Agents running at once" desc="Extra requests wait their turn.">
        <Select
          label="Agents running at once"
          value={s.maxParallel}
          options={[
            { value: 'unlimited', label: 'Unlimited' },
            { value: '2', label: '2' },
            { value: '4', label: '4' },
            { value: '8', label: '8' },
          ]}
          onChange={(v) => set({ maxParallel: v })}
        />
      </Row>
    </>
  )
}

// ── Environment ──────────────────────────────────────────────────────────────────────
export function Environment() {
  const { s, set } = useSettings()
  const update = (i: number, patch: Partial<{ key: string; value: string }>) =>
    set({ env: s.env.map((e, j) => (j === i ? { ...e, ...patch } : e)) })
  return (
    <>
      <Row title="Environment variables" desc="Passed to every agent and terminal, in every workspace. Kept on this computer." stacked>
        <div className="envlist">
          {s.env.map((e, i) => (
            <div key={i} className="envrow">
              <TextField label="Name" mono placeholder="NAME" value={e.key} onChange={(v) => update(i, { key: v.toUpperCase() })} />
              <TextField label="Value" mono placeholder="value" value={e.value} onChange={(v) => update(i, { value: v })} />
              <button className="icon-btn" aria-label={`Remove ${e.key || 'variable'}`} onClick={() => set({ env: s.env.filter((_, j) => j !== i) })}>
                <Trash2 size={16} className="icon" aria-hidden="true" />
              </button>
            </div>
          ))}
          {!s.env.length && <p className="muted">No variables yet.</p>}
          <div>
            <button className="btn btn--sm" onClick={() => set({ env: [...s.env, { key: '', value: '' }] })}>
              <Plus size={14} className="icon" aria-hidden="true" />
              Add variable
            </button>
          </div>
        </div>
      </Row>
    </>
  )
}

// ── MCP ──────────────────────────────────────────────────────────────────────────────
export function Mcp() {
  const { s, set } = useSettings()
  const [name, setName] = useState('')
  const [command, setCommand] = useState('')
  const add = () => {
    if (!name.trim() || !command.trim()) return
    set({ mcp: [...s.mcp, { id: `${name.trim()}-${s.mcp.length}`, name: name.trim(), command: command.trim(), enabled: true }] })
    setName('')
    setCommand('')
  }
  return (
    <>
      {s.mcp.map((m) => (
        <Row key={m.id} title={m.name} desc={<span className={m.builtin ? undefined : 'mono'}>{m.command}</span>}>
          <div className="srow-inline">
            {!m.builtin && (
              <button className="icon-btn" aria-label={`Remove ${m.name}`} onClick={() => set({ mcp: s.mcp.filter((x) => x.id !== m.id) })}>
                <Trash2 size={16} className="icon" aria-hidden="true" />
              </button>
            )}
            <Toggle
              label={`Enable ${m.name}`}
              checked={m.enabled}
              disabled={m.builtin}
              onChange={(v) => set({ mcp: s.mcp.map((x) => (x.id === m.id ? { ...x, enabled: v } : x)) })}
            />
          </div>
        </Row>
      ))}
      <Row title="Add a server" desc="Agents in every workspace can use its tools." stacked>
        <div className="envrow">
          <TextField label="Server name" placeholder="name" value={name} onChange={setName} />
          <TextField label="Command" mono placeholder="npx -y @modelcontextprotocol/server-filesystem ." value={command} onChange={setCommand} />
          <button className="btn" disabled={!name.trim() || !command.trim()} onClick={add}>
            Add
          </button>
        </div>
      </Row>
    </>
  )
}

// ── Repositório ──────────────────────────────────────────────────────────────────────
export function Repository({ id }: { id: string }) {
  const { s, set } = useSettings()
  const repo = repos.find((r) => r.id === id)
  const cfg = s.repos[id]
  if (!repo || !cfg) return <p className="muted">Unknown repository.</p>
  const patch = (p: Partial<typeof cfg>) => set({ repos: { ...s.repos, [id]: { ...cfg, ...p } } })
  return (
    <>
      <Row title="Location" desc="Where the main checkout lives. Workspaces are created next to Aidle's own folder, not here.">
        <code>~/code/{repo.name}</code>
      </Row>
      <Row title="Base branch" desc="What new workspaces in this repository branch from.">
        <Select label="Base branch" value={cfg.base} options={['main', 'develop']} onChange={(v) => patch({ base: v })} />
      </Row>
      <Row title="Setup script" desc="Runs once in every new workspace, before the agent starts." stacked>
        <TextArea label="Setup script" value={cfg.setup} onChange={(v) => patch({ setup: v })} />
      </Row>
      <Row title="Run script" desc="Starts your app in the workspace. The Run tab uses it." stacked>
        <TextArea label="Run script" value={cfg.run} onChange={(v) => patch({ run: v })} />
      </Row>
      <Row title="Files to copy" desc="Git-ignored files copied from the main checkout into new workspaces, one pattern per line." stacked>
        <TextArea label="Files to copy" value={cfg.copy} onChange={(v) => patch({ copy: v })} rows={2} />
      </Row>
    </>
  )
}

// ── Advanced ─────────────────────────────────────────────────────────────────────────
export function Advanced() {
  const { s, set } = useSettings()
  return (
    <>
      <Row title="Daemon address" desc="Only this computer can reach it. Remote access arrives later, with TLS.">
        <code>127.0.0.1:7433</code>
      </Row>
      <Row title="Data folder" desc="Database, logs and the worktrees Aidle creates.">
        <code>~/.aidle</code>
      </Row>
      <Row title="Log level" desc="More detail helps when reporting a problem.">
        <Select
          label="Log level"
          value={s.logLevel}
          options={[
            { value: 'warn', label: 'Warnings' },
            { value: 'info', label: 'Info' },
            { value: 'debug', label: 'Debug' },
          ]}
          onChange={(v) => set({ logLevel: v })}
        />
      </Row>
      <Row title="Version" desc="Aidle prototype">
        <code>0.0.1</code>
      </Row>
      <Row title="Reset prototype" desc="Clear saved settings and theme, then reload with the original sample data.">
        <button
          className="btn"
          onClick={() => {
            resetSettings()
            window.location.assign('#/')
            window.location.reload()
          }}
        >
          Reset
        </button>
      </Row>
    </>
  )
}
