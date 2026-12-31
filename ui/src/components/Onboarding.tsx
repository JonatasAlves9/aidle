// SPDX-License-Identifier: AGPL-3.0-or-later
// A tela de primeiro uso: o que falta na máquina, com os comandos para copiar.
import { useEffect, useState, type ReactNode } from 'react'
import { Check, Copy, ExternalLink, LoaderCircle } from 'lucide-react'
import type { RequirementsDto } from '../api/generated/RequirementsDto'
import { BrandMark } from './parts'

const DOCS = {
  claudeSetup: 'https://code.claude.com/docs/en/setup',
  claudeAuth: 'https://code.claude.com/docs/en/authentication',
  git: 'https://git-scm.com/downloads',
  gh: 'https://cli.github.com',
}

function Command({ text }: { text: string }) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), 2000)
    return () => window.clearTimeout(timer)
  }, [copied])
  const Icon = copied ? Check : Copy
  return (
    <div className="onb-command">
      <code>{text}</code>
      <button
        type="button"
        className="btn btn--sm"
        aria-label={`Copy: ${text}`}
        onClick={() => void navigator.clipboard.writeText(text).then(() => setCopied(true))}
      >
        <Icon size={14} className="icon" aria-hidden="true" />
        {copied ? 'Copied' : 'Copy'}
      </button>
    </div>
  )
}

function Doc({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a className="onb-link" href={href} target="_blank" rel="noreferrer noopener">
      {children}
      <ExternalLink size={12} className="icon" aria-hidden="true" />
    </a>
  )
}

type Status = 'done' | 'todo' | 'blocked' | 'optional'

const STATUS: Record<Status, { label: string; tone?: string }> = {
  done: { label: 'Done', tone: 'positive' },
  todo: { label: 'To do', tone: 'warning' },
  blocked: { label: 'After step 1' },
  optional: { label: 'Optional' },
}

function Step({ n, title, status, children }: { n: number; title: string; status: Status; children: ReactNode }) {
  const { label, tone } = STATUS[status]
  return (
    <li className="card onb-step" data-status={status}>
      <span className="onb-number" aria-hidden="true">
        {status === 'done' ? <Check size={14} className="icon" /> : n}
      </span>
      <div className="onb-body">
        <div className="onb-step-head">
          <h2>{title}</h2>
          <span className="pill" data-tone={tone}>
            {label}
          </span>
        </div>
        {/* o que já está pronto não precisa de instruções */}
        {status !== 'done' && children}
      </div>
    </li>
  )
}

export function Onboarding({
  requirements: req,
  checking,
  error,
  onCheck,
  onSkip,
}: {
  requirements: RequirementsDto
  checking: boolean
  error: string | null
  onCheck: () => void
  onSkip: () => void
}) {
  const windows = req.platform === 'windows'
  const mac = req.platform === 'macos'
  // Instalado fora do PATH: o nome sozinho daria "command not found" no terminal.
  const claude = !req.claudePath ? 'claude' : windows ? `& "${req.claudePath}"` : `"${req.claudePath}"`
  const signedIn = req.claudeInstalled && req.claudeLoggedIn !== false

  return (
    <main className="onboarding">
      <div className="drag-strip" data-tauri-drag-region />
      <div className="onb-column">
        <header className="onb-head">
          <BrandMark size={56} />
          <h1 className="title">Let's get Aidle ready</h1>
          <p className="subline">
            Aidle drives Claude Code on this computer, using your own account. Finish the steps below in{' '}
            {windows ? 'PowerShell' : 'a terminal'}, then check again.
          </p>
        </header>

        <ol className="onb-steps">
          <Step n={1} title="Install Claude Code" status={req.claudeInstalled ? 'done' : 'todo'}>
            <p>The official installer:</p>
            <Command
              text={windows ? 'irm https://claude.ai/install.ps1 | iex' : 'curl -fsSL https://claude.ai/install.sh | bash'}
            />
            <p className="muted">{windows ? 'Or with WinGet:' : 'Or with Homebrew:'}</p>
            <Command text={windows ? 'winget install Anthropic.ClaudeCode' : 'brew install --cask claude-code'} />
            <Doc href={DOCS.claudeSetup}>Installation guide</Doc>
          </Step>

          <Step n={2} title="Sign in" status={!req.claudeInstalled ? 'blocked' : signedIn ? 'done' : 'todo'}>
            <p>
              This opens your browser. You need a Claude Pro, Max, Team or Enterprise plan, or a Console account; the
              free plan does not include Claude Code.
            </p>
            <Command text={`${claude} auth login`} />
            <Doc href={DOCS.claudeAuth}>API keys, Bedrock, Vertex and other ways to sign in</Doc>
          </Step>

          <Step n={3} title="Install Git" status={req.gitInstalled ? 'done' : 'todo'}>
            <p>Each agent works in its own git worktree.</p>
            {mac ? (
              <Command text="xcode-select --install" />
            ) : windows ? (
              <>
                <Command text="winget install --id Git.Git -e" />
                <p className="muted">Restart your computer after installing, so Aidle can see it.</p>
              </>
            ) : (
              <p className="muted">Use your distribution's package manager.</p>
            )}
            <Doc href={DOCS.git}>Git downloads</Doc>
          </Step>

          <Step n={4} title="GitHub CLI" status={req.ghInstalled ? 'done' : 'optional'}>
            <p>Only needed to create and merge pull requests. Install it, then sign in:</p>
            {mac && <Command text="brew install gh" />}
            {windows && <Command text="winget install --id GitHub.cli" />}
            <Command text="gh auth login" />
            <Doc href={DOCS.gh}>GitHub CLI</Doc>
          </Step>
        </ol>

        <div className="onb-actions">
          <button type="button" className="btn btn--primary" disabled={checking} onClick={onCheck}>
            {checking && <LoaderCircle size={14} className="icon spin" aria-hidden="true" />}
            {checking ? 'Checking…' : 'Check again'}
          </button>
          <button type="button" className="btn btn--text" onClick={onSkip}>
            Open Aidle anyway
          </button>
        </div>
        <p className="onb-result muted" role="status">
          {checking ? '' : (error ?? 'Some required steps are still missing.')}
        </p>
      </div>
    </main>
  )
}
