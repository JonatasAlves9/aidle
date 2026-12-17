// SPDX-License-Identifier: AGPL-3.0-or-later
// Criar o PR e enviar mudanças são pedidos ao agente: uma mensagem curta com as instruções em
// anexo. O daemon descobre o PR pela branch quando o turno termina.
import type { Workspace } from '../types'

export type PrAsk = 'create' | 'draft' | 'push' | 'resolve'

const TEXT: Record<PrAsk, string> = {
  create: 'Create a PR',
  draft: 'Create a draft PR',
  push: 'Commit and push',
  resolve: 'Resolve the merge conflicts',
}

function instructions(ask: PrAsk, workspace: Workspace): string {
  const base = workspace.baseBranch.replace(/^origin\//, '')
  const rules = [
    'Anything the user wrote in the message takes precedence over these steps.',
    'Never force push. If a step fails, stop and say what happened.',
  ]
  const commit =
    'Run `git status`. If there are uncommitted changes, review them with `git diff` and commit them, following the commit conventions of this repository.'

  if (ask === 'resolve') {
    const steps = [
      commit,
      `Run \`git fetch origin\` and then \`git merge origin/${base}\`.`,
      'For each conflicted file (`git diff --name-only --diff-filter=U`), read both sides and combine them so that the intent of this branch and of the base branch are both kept. Never just pick one side to make the conflict go away.',
      'Run the repository\'s build or tests if there are any quick ones, to check the result still works.',
      'Finish the merge with `git add` and `git commit`, then push with `git push origin HEAD`.',
      'Reply with one line per file saying how you resolved it.',
    ]
    return [
      'The pull request has merge conflicts with its base branch and the user wants them resolved.',
      '',
      `The current branch is ${workspace.branch} and the target branch is origin/${base}.`,
      '',
      ...steps.map((s, i) => `${i + 1}. ${s}`),
      '',
      ...rules,
      'If a conflict is ambiguous and you cannot tell what is right, run `git merge --abort` and ask the user.',
      '',
    ].join('\n')
  }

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
  const name = ask === 'push' ? 'Push-instructions.md' : ask === 'resolve' ? 'Conflicts-instructions.md' : 'PR-instructions.md'
  return { text: TEXT[ask], file: new File([instructions(ask, workspace)], name, { type: 'text/markdown' }) }
}
