// SPDX-License-Identifier: AGPL-3.0-or-later
// Antes de empacotar: compila a UI e o daemon e põe o daemon onde o Tauri procura os
// executáveis que vão junto (`binaries/<nome>-<target>`).
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const desktop = join(dirname(fileURLToPath(import.meta.url)), '..')
const root = join(desktop, '..')
const run = (command, args, cwd) =>
  execFileSync(command, args, { cwd, stdio: 'inherit', shell: process.platform === 'win32' })

const triple =
  process.env.TAURI_ENV_TARGET_TRIPLE ?? /host: (\S+)/.exec(execFileSync('rustc', ['-vV'], { encoding: 'utf8' }))[1]
const exe = triple.includes('windows') ? '.exe' : ''

run('pnpm', ['install', '--frozen-lockfile'], join(root, 'ui'))
run('pnpm', ['build'], join(root, 'ui'))
run('cargo', ['build', '--release', '-p', 'aidle-daemon', '--target', triple], root)

const binaries = join(desktop, 'src-tauri', 'binaries')
mkdirSync(binaries, { recursive: true })
copyFileSync(
  join(root, 'target', triple, 'release', `aidle-daemon${exe}`),
  join(binaries, `aidle-daemon-${triple}${exe}`),
)
