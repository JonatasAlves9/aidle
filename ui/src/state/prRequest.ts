// SPDX-License-Identifier: AGPL-3.0-or-later
// Criar o PR e enviar mudanças são pedidos ao agente: uma mensagem curta com as instruções em
// anexo. O daemon descobre o PR pela branch quando o turno termina.
import type { Workspace } from '../types'

export type PrAsk = 'create' | 'draft' | 'push'

const TEXT: Record<PrAsk, string> = { create: 'Create a PR', draft: 'Create a draft PR', push: 'Commit and push' }

function instructions(ask: PrAsk, workspace: Workspace): string {
  const base = workspace.baseBranch.replace(/^origin\//, '')
  const rules = [
    'Anything the user wrote in the message takes precedence over these steps.',
    'Never force push. If a step fails, stop and say what happened.',
  ]
  const commit =
    'Run `git status`. If there are uncommitted changes, review them with `git diff` and commit them, following the commit conventions of this repository.'

  const steps =
    ask === 'push'
      ? [commit, 'Push with `git push -u origin HEAD`.', 'Reply with one line saying what was pushed.']
      : [
          commit,
          'Push with `git push -u origin HEAD`.',
          `Review everything the branch changes with \`git diff origin/${base}...HEAD\`.`,
          `Open the pull request with \`gh pr create --base ${base}${ask === 'draft' ? ' --draft' : ''}\`. Keep the title under 80 characters and the description under five sentences, covering all the changes in that diff. Follow the repository's pull request template if it has one.`,
          'Reply with the pull request URL.',
        ]

  return [
    ask === 'push' ? 'The user wants the new changes on the pull request.' : 'The user wants a pull request.',
    '',
    `The current branch is ${workspace.branch} and the target branch is origin/${base}.`,
    '',
    ...steps.map((s, i) => `${i + 1}. ${s}`),
    '',
    ...rules,
    '',
  ].join('\n')
}

export function prRequest(ask: PrAsk, workspace: Workspace): { text: string; file: File } {
  const name = ask === 'push' ? 'Push-instructions.md' : 'PR-instructions.md'
  return { text: TEXT[ask], file: new File([instructions(ask, workspace)], name, { type: 'text/markdown' }) }
}
