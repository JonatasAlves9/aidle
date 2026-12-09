// SPDX-License-Identifier: AGPL-3.0-or-later
// Como ler o estado de um pull request.
import type { PullRequestDto } from '../api/generated/PullRequestDto'
import { plural } from './format'

export type Tone = 'positive' | 'negative' | 'warning' | 'merged' | undefined

export type Summary = { text: string; tone: Tone; canMerge: boolean }

const count = (pr: PullRequestDto, state: string) => pr.checks.filter((c) => c.state === state).length
const pending = (n: number) => `${plural(n, 'check')} pending…`

export function checksText(pr: PullRequestDto): string {
  if (!pr.checks.length) return 'No checks'
  const parts = [
    [count(pr, 'failure'), 'failing'],
    [count(pr, 'pending'), 'running'],
    [count(pr, 'success'), 'passing'],
    [count(pr, 'skipped'), 'skipped'],
  ]
  return parts
    .filter(([n]) => n)
    .map(([n, label]) => `${n} ${label}`)
    .join(' · ')
}

/** A situação do PR numa frase, e se o GitHub deixaria fazer o merge agora. */
export function summary(pr: PullRequestDto): Summary {
  const no = (text: string, tone: Tone): Summary => ({ text, tone, canMerge: false })
  if (pr.state === 'merged') return no('Merged', 'merged')
  if (pr.state === 'closed') return no('Closed', undefined)
  if (pr.draft) return no('Draft', undefined)
  if (pr.conflicts) return no('Has conflicts', 'negative')
  if (pr.review === 'changes_requested') return no('Changes requested', 'negative')
  const failing = count(pr, 'failure')
  const running = count(pr, 'pending')
  if (pr.mergeState === 'blocked') {
    if (failing) return no(`${plural(failing, 'check')} failed`, 'negative')
    if (running) return no(pending(running), 'warning')
    return no(pr.review === 'review_required' ? 'Review required' : 'Blocked by branch rules', 'warning')
  }
  if (pr.mergeState === 'behind') return no('Behind the base branch', 'warning')
  if (pr.mergeState === 'unknown') return no('GitHub is still checking', 'warning')
  // `unstable`: algum check não obrigatório falhou ou ainda roda; o merge é permitido.
  if (running) return { text: pending(running), tone: 'warning', canMerge: true }
  if (failing) return { text: `${plural(failing, 'optional check')} failed`, tone: 'positive', canMerge: true }
  return { text: 'Ready to merge', tone: 'positive', canMerge: true }
}
