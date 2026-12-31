// SPDX-License-Identifier: AGPL-3.0-or-later
import { workspaceLabel } from '../../api/workspaceLabel'
import { useEffect, useState, type ReactNode } from 'react'
import { Plus, Trash2, Volume2 } from 'lucide-react'
import { api } from '../../api/client'
import { desktop } from '../../api/connection'
import { useStore } from '../../state/ctx'
import { notify, play } from '../../state/alerts'
import { ACCENTS, glassAvailable } from '../../state/appearance'
import { sessionsOf, totalCost } from '../../state/derive'
import { defaultEditor, useEditors } from '../../state/editors'
import { EFFORTS, message, MODELS, MODES, modelLabel, money } from '../../state/format'
import type { Sound } from '../../state/settings'
import { describe } from '../../state/shortcut'
import { useBranches } from '../../state/useBranches'
import type { Repository as Repo } from '../../types'
import { Row, Segmented, Select, TextArea, Toggle } from './parts'

function useSettings() {
  const { state, actions } = useStore()
  return { s: state.settings, set: actions.setSettings, state, actions }
}

const SOUNDS: { value: Sound; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'chime', label: 'Chime' },
  { value: 'ping', label: 'Ping' },
  { value: 'knock', label: 'Knock' },
]

function TestButton({ disabled, onClick }: { disabled: boolean; onClick: () => void }) {
  return (
    <button className="btn btn--sm btn--text" disabled={disabled} onClick={onClick}>
      <Volume2 size={14} className="icon" aria-hidden="true" />
      Test
    </button>
  )
}

function SoundRow({ title, desc, value, onChange }: { title: string; desc: string; value: Sound; onChange: (v: Sound) => void }) {
  return (
    <Row title={title} desc={desc}>
      <div className="srow-inline">
        <Select label={title} value={value} options={SOUNDS} onChange={onChange} />
        <TestButton disabled={value === 'none'} onClick={() => play(value)} />
      </div>
    </Row>
  )
}

/** A mesma preferência aparece em General e na tela do mascote. */
export function NotificationRow({ children }: { children?: ReactNode }) {
  const { s, set } = useSettings()
  return (
    <Row title="Agent notifications" desc="Get notified when an agent finishes working or needs you.">
      <div className="srow-inline">
        <Select
          label="Agent notifications"
          value={s.notificationMode}
          onChange={(v) => set({ notificationMode: v })}
          options={[
            { value: 'all', label: 'All' },
            { value: 'needs-you', label: 'Only needs you' },
            { value: 'off', label: 'Off' },
          ]}
        />
        {children}
      </div>
    </Row>
  )
}

export function General() {
  const { s, set, state } = useSettings()
  const editors = useEditors(state.connection)
  return (
    <>
      <Row title="Preview tabs" desc="A click opens a file in a temporary tab that the next file reuses. Double-click to keep it.">
        <Toggle label="Preview tabs" checked={s.previewTabs} onChange={(v) => set({ previewTabs: v })} />
      </Row>
      {editors.length > 0 && (
        <Row title="Default editor" desc="Where the button at the top of a workspace opens it.">
          <Select
            label="Default editor"
            value={defaultEditor(editors, s.editor).id}
            options={editors.map((e) => ({ value: e.id, label: e.name }))}
            onChange={(v) => set({ editor: v })}
          />
        </Row>
      )}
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
      <NotificationRow>
        <button
          className="btn btn--sm btn--text"
          disabled={s.notificationMode === 'off'}
          onClick={() => notify('Aidle', 'Notifications are working.')}
        >
          Test
        </button>
      </NotificationRow>
      <SoundRow
        title="Completion sound"
        desc="Plays when an agent finishes working."
        value={s.doneSound}
        onChange={(v) => set({ doneSound: v })}
      />
      <SoundRow
        title="Needs-you sound"
        desc="Plays when an agent asks for permission or an answer, or stops with an error."
        value={s.attentionSound}
        onChange={(v) => set({ attentionSound: v })}
      />
    </>
  )
}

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
      <Row title="Accent color" desc="Highlights the selected tab, the active item and the focus ring.">
        <div className="swatches" role="group" aria-label="Accent color">
          {ACCENTS.map((a) => (
            <button
              key={a.value}
              className="swatch"
              style={a.value ? { background: a.value } : undefined}
              data-default={!a.value}
              aria-pressed={s.accent === a.value}
              aria-label={a.label}
              title={a.label}
              onClick={() => set({ accent: a.value })}
            />
          ))}
          <label className="swatch swatch--custom" data-active={!!s.accent && !ACCENTS.some((a) => a.value === s.accent)} title="Custom color">
            <span className="sr-only">Custom accent color</span>
            <input type="color" value={s.accent || '#4cb8d4'} onChange={(e) => set({ accent: e.target.value })} />
          </label>
        </div>
      </Row>
      {glassAvailable && (
        <>
          <Row title="Glass sidebars" desc="Lets the desktop show through the sidebars (Liquid Glass on macOS 26, blur on older versions).">
            <Toggle label="Glass sidebars" checked={s.glass} onChange={(v) => set({ glass: v })} />
          </Row>
          {s.glass && (
            <Row title="Glass opacity" desc="Lower is more transparent.">
              <input
                className="slider"
                type="range"
                min={0.2}
                max={1}
                step={0.05}
                value={s.glassTint}
                aria-label="Glass opacity"
                onChange={(e) => set({ glassTint: Number(e.target.value) })}
              />
            </Row>
          )}
        </>
      )}
      <Row title="Reduce motion" desc="Turn off transitions and spinners.">
        <Toggle label="Reduce motion" checked={s.reduceMotion} onChange={(v) => set({ reduceMotion: v })} />
      </Row>
    </>
  )
}

export function Shortcuts() {
  const { s } = useSettings()
  const rows: [string, string[]][] = [
    ['Send message', s.sendKey === 'enter' ? ['↵'] : ['⌘', '↵']],
    ['New line in message', ['⇧', '↵']],
    ['Close dialog', ['Esc']],
    ['Open settings', ['⌘', ',']],
    ['Show or hide the sidebar', ['⌘', 'B']],
    ['Show or hide the right panel', ['⌥', '⌘', 'B']],
    ['Back', ['⌘', '[']],
    ['Forward', ['⌘', ']']],
    ...(desktop && s.petShortcut
      ? ([['Open the mascot’s mini chat (from any app)', [describe(s.petShortcut)]]] as [string, string[]][])
      : []),
  ]
  return (
    <>
      {rows.map(([name, keys]) => (
        <Row key={name} title={name}>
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

export function Models() {
  const { s, set } = useSettings()
  return (
    <>
      <Row title="New sessions" desc="Model used when you start a session. Default follows your Claude Code settings.">
        <Select label="Default model" value={s.defaultModel} options={MODELS} onChange={(v) => set({ defaultModel: v })} />
      </Row>
      <Row title="Effort" desc="How hard Claude thinks in a new session. Higher costs more.">
        <Select label="Default effort" value={s.defaultEffort} options={EFFORTS} onChange={(v) => set({ defaultEffort: v })} />
      </Row>
      <Row title="Permission mode" desc="How a new session handles tool permissions.">
        <Segmented label="Permission mode" value={s.defaultMode} options={[...MODES]} onChange={(v) => set({ defaultMode: v })} />
      </Row>
    </>
  )
}

export function Usage() {
  const { state } = useSettings()
  const sessions = Object.values(state.sessions)
  const byModel = new Map<string, number>()
  for (const x of sessions) byModel.set(modelLabel(x.model), (byModel.get(modelLabel(x.model)) ?? 0) + x.costUsd)
  const byWorkspace = state.workspaces
    .map((w) => {
      const own = sessionsOf(w.id, state.sessions)
      return { w, usd: totalCost(own), count: own.length }
    })
    .filter((x) => x.usd > 0)
    .sort((a, b) => b.usd - a.usd)
  return (
    <>
      <Row title="Total" desc="Sessions of workspaces that are not archived, in USD, as reported by Claude Code.">
        <span className="stat big">{money(totalCost(sessions))}</span>
      </Row>
      <Row title="By model" stacked>
        <table className="stable">
          <tbody>
            {[...byModel]
              .sort((a, b) => b[1] - a[1])
              .map(([m, usd]) => (
                <tr key={m}>
                  <td>{m}</td>
                  <td className="num">{money(usd)}</td>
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
                <td>{workspaceLabel(w)}</td>
                <td className="num">{count}</td>
                <td className="num">{money(usd)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Row>
    </>
  )
}

function RepositoryForm({ repo }: { repo: Repo }) {
  const { actions } = useStore()
  const initial = {
    base: repo.defaultBranch,
    setup: repo.setupScript ?? '',
    run: repo.runScript ?? '',
    archive: repo.archiveScript ?? '',
    copy: repo.copyFiles.join('\n'),
    memory: repo.memory,
    scripts: repo.namedScripts.map((s) => ({ ...s })),
  }
  const [form, setForm] = useState(initial)
  const branches = useBranches(repo.id, form.base)
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState<{ text: string; failed?: boolean } | null>(null)
  const dirty = JSON.stringify(form) !== JSON.stringify(initial)
  const patch = (p: Partial<typeof form>) => {
    setForm({ ...form, ...p })
    setResult(null)
  }
  const run = (action: () => Promise<void>, done: string) => {
    setBusy(true)
    action().then(
      () => {
        setBusy(false)
        setResult({ text: done })
      },
      (e) => {
        setBusy(false)
        setResult({ text: message(e), failed: true })
      },
    )
  }
  const save = () =>
    run(
      () =>
        actions.updateRepository(repo.id, {
          defaultBranch: form.base,
          setupScript: form.setup.trim() ? form.setup : null,
          runScript: form.run.trim() ? form.run : null,
          archiveScript: form.archive.trim() ? form.archive : null,
          copyFiles: form.copy.split('\n').map((l) => l.trim()).filter(Boolean),
          memory: form.memory,
          // linhas deixadas em branco não viram script
          namedScripts: form.scripts.filter((s) => s.name.trim() || s.command.trim()),
        }),
      'Saved.',
    )

  return (
    <>
      <Row title="Location" desc="Your checkout. Workspaces are created in Aidle's own folder, not here.">
        <code>{repo.path}</code>
      </Row>
      <Row title="Base branch" desc="What new workspaces in this repository branch from.">
        <Select label="Base branch" value={form.base} options={branches} onChange={(v) => patch({ base: v })} />
      </Row>
      <p className="muted">
        An <code>aidle.json</code> committed to the repository overrides the scripts and files below, once you approve it.
      </p>
      <Row title="Setup script" desc="Runs once in every new workspace, before the agent starts." stacked>
        <TextArea label="Setup script" value={form.setup} onChange={(v) => patch({ setup: v })} />
      </Row>
      <Row title="Run script" desc="Starts your app from the Run tab. $PORT is the first port reserved for the workspace." stacked>
        <TextArea label="Run script" value={form.run} onChange={(v) => patch({ run: v })} rows={2} />
      </Row>
      <Row title="Archive script" desc="Runs before a workspace is removed." stacked>
        <TextArea label="Archive script" value={form.archive} onChange={(v) => patch({ archive: v })} rows={2} />
      </Row>
      <Row title="Files to copy" desc="Git-ignored files copied from your checkout into new workspaces, one pattern per line." stacked>
        <TextArea label="Files to copy" value={form.copy} onChange={(v) => patch({ copy: v })} rows={3} />
      </Row>
      <Row
        title="Scripts"
        desc="Commands you start by name from the Scripts button below the chat, each in its own tab: reinstall the app, run the linter, open a tunnel. They run in the workspace folder, with the same $PORT and variables as the other scripts."
        stacked
      >
        <div className="named-scripts">
          {form.scripts.map((script, i) => (
            <div className="named-script" key={i}>
              <div className="named-script-head">
                <input
                  value={script.name}
                  onChange={(e) => patch({ scripts: form.scripts.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)) })}
                  placeholder="Name, e.g. Install app"
                  aria-label={`Name of script ${i + 1}`}
                  maxLength={40}
                  spellCheck={false}
                />
                <button
                  className="icon-btn"
                  aria-label={`Remove ${script.name || `script ${i + 1}`}`}
                  title="Remove"
                  onClick={() => patch({ scripts: form.scripts.filter((_, j) => j !== i) })}
                >
                  <Trash2 size={14} className="icon" aria-hidden="true" />
                </button>
              </div>
              <TextArea
                label={`Command of ${script.name || `script ${i + 1}`}`}
                value={script.command}
                onChange={(v) => patch({ scripts: form.scripts.map((x, j) => (j === i ? { ...x, command: v } : x)) })}
                rows={3}
              />
            </div>
          ))}
          <button className="btn btn--sm" onClick={() => patch({ scripts: [...form.scripts, { name: '', command: '' }] })}>
            <Plus size={14} className="icon" aria-hidden="true" />
            Add script
          </button>
        </div>
      </Row>
      <Row
        title="Memory"
        desc="New conversations start with a few notes from earlier ones in this repository, found by keyword. You see what was added. Off by default: unrelated notes can mislead the agent."
      >
        <Toggle label="Memory" checked={form.memory} onChange={(v) => patch({ memory: v })} />
      </Row>
      <div className="form-bar">
        <button className="btn btn--primary" disabled={!dirty || busy} onClick={save}>
          Save
        </button>
        {result && <span className={result.failed ? 'form-error' : 'muted'}>{result.text}</span>}
      </div>
      <Row title="Remove from Aidle" desc="Archive its workspaces first. Your files stay, and finished work stays in Finished.">
        <button className="btn" disabled={busy} onClick={() => run(() => actions.removeRepository(repo.id), '')}>
          Remove repository
        </button>
      </Row>
    </>
  )
}

export function Repository({ id }: { id: string }) {
  const { state } = useStore()
  const repo = state.repositories.find((r) => r.id === id)
  if (!repo) return <p className="muted">{state.loaded ? 'Unknown repository.' : 'Connecting to the daemon…'}</p>
  return <RepositoryForm key={repo.id} repo={repo} />
}

export function About() {
  const { state } = useStore()
  const [version, setVersion] = useState('…')
  const online = state.connection === 'online'
  useEffect(() => {
    api.health().then(
      (h) => setVersion(h.version),
      () => setVersion('unknown'),
    )
  }, [online])
  return (
    <>
      <Row title="Local daemon" desc="The background service that runs agents and git. Only this computer can reach it.">
        <span className="status" data-tone={online ? 'positive' : 'negative'}>
          {online ? 'Connected' : 'Not connected'}
        </span>
      </Row>
      <Row title="Daemon version">
        <code>{version}</code>
      </Row>
      <Row title="Claude Code" desc="The agent Aidle drives. It uses your own Claude Code login and settings.">
        <span className="status">Set AIDLE_CLAUDE if it is not on your PATH</span>
      </Row>
    </>
  )
}
