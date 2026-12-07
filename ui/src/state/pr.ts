// Como ler o estado de um pull request.
import type { PullRequestDto } from '../api/generated/PullRequestDto'

export type Tone = 'positive' | 'negative' | 'warning' | undefined

export type Summary = { text: string; tone: Tone; canMerge: boolean }

const count = (pr: PullRequestDto, state: string) => pr.checks.filter((c) => c.state === state).length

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
  if (pr.state === 'merged') return no('Merged', 'positive')
  if (pr.state === 'closed') return no('Closed', undefined)
  if (pr.draft) return no('Draft', undefined)
  if (pr.conflicts) return no('Has conflicts', 'negative')
  if (pr.review === 'changes_requested') return no('Changes requested', 'negative')
  const failing = count(pr, 'failure') > 0
  const running = count(pr, 'pending') > 0
  if (pr.mergeState === 'blocked') {
    if (failing) return no('Checks failing', 'negative')
    if (running) return no('Checks running', 'warning')
    return no(pr.review === 'review_required' ? 'Review required' : 'Blocked by branch rules', 'warning')
  }
  if (pr.mergeState === 'behind') return no('Behind the base branch', 'warning')
  if (pr.mergeState === 'unknown') return no('GitHub is still checking', 'warning')
  // `unstable`: algum check não obrigatório falhou ou ainda roda; o merge é permitido.
  if (failing) return { text: 'Optional checks failing', tone: 'warning', canMerge: true }
  if (running) return { text: 'Checks running', tone: 'warning', canMerge: true }
  return { text: 'Ready to merge', tone: 'positive', canMerge: true }
}
