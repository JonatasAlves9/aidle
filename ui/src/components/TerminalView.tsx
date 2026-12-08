// SPDX-License-Identifier: AGPL-3.0-or-later
// Um terminal do daemon desenhado com o xterm.js.
import { useEffect, useRef } from 'react'
import { FitAddon } from '@xterm/addon-fit'
import { WebglAddon } from '@xterm/addon-webgl'
import { Terminal } from '@xterm/xterm'
import '@xterm/xterm/css/xterm.css'
import { terminals } from '../api/client'
import { useStore } from '../state/ctx'

// As Nerd Fonts vêm primeiro: prompts com ícones só aparecem direito com elas instaladas.
const FONT =
  "'Hack Nerd Font Mono', 'JetBrainsMono Nerd Font Mono', 'MesloLGS NF', 'JetBrains Mono', Menlo, Consolas, monospace"

function theme() {
  const css = getComputedStyle(document.documentElement)
  const color = (name: string) => css.getPropertyValue(name).trim()
  return {
    background: color('--surface'),
    foreground: color('--text'),
    cursor: color('--text'),
    selectionBackground: color('--control'),
  }
}

export function TerminalView({ terminalId, onExit }: { terminalId: string; onExit: () => void }) {
  const { state } = useStore()
  const host = useRef<HTMLDivElement>(null)
  const term = useRef<Terminal | null>(null)
  const exited = useRef(onExit)
  useEffect(() => {
    exited.current = onExit
  })

  useEffect(() => {
    const element = host.current
    if (!element) return
    const xterm = new Terminal({ fontFamily: FONT, fontSize: 12.5, cursorBlink: true, scrollback: 5000, theme: theme() })
    term.current = xterm
    const fit = new FitAddon()
    xterm.loadAddon(fit)
    xterm.open(element)
    try {
      // Desenha os glifos de powerline e de caixas sem depender da fonte.
      const webgl = new WebglAddon()
      webgl.onContextLoss(() => webgl.dispose())
      xterm.loadAddon(webgl)
    } catch {
      /* sem WebGL: o renderizador padrão serve */
    }

    let socket: WebSocket
    let retry: number | undefined
    let attempts = 0
    let finished = false
    let disposed = false
    /** O que fazer com o que se digita; muda a cada conexão. */
    let type: (data: string) => void = () => {}
    const send = (message: object) => {
      if (socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message))
    }
    const connect = () => {
      // O primeiro quadro é a saída guardada. Ela pode conter perguntas ao terminal já
      // respondidas, e responder de novo digitaria lixo no shell.
      let replay = true
      let replaying = false
      socket = new WebSocket(terminals.socket(terminalId))
      socket.binaryType = 'arraybuffer'
      socket.onopen = () => {
        attempts = 0
        xterm.reset()
        send({ type: 'resize', cols: xterm.cols, rows: xterm.rows })
      }
      socket.onmessage = (e) => {
        if (typeof e.data === 'string') {
          finished = true
          const { code } = JSON.parse(e.data) as { code: number | null }
          xterm.write(`\r\n\x1b[2m[process exited${code === null ? '' : ` with code ${code}`}]\x1b[0m\r\n`)
          exited.current()
          return
        }
        const data = new Uint8Array(e.data as ArrayBuffer)
        if (replay) {
          replay = false
          replaying = true
          xterm.write(data, () => {
            replaying = false
          })
        } else xterm.write(data)
      }
      socket.onclose = () => {
        if (disposed || finished) return
        if (++attempts > 3) xterm.write('\r\n\x1b[2m[disconnected]\x1b[0m\r\n')
        else retry = window.setTimeout(connect, 1000)
      }
      type = (data) => {
        if (!replaying) send({ type: 'input', data })
      }
    }
    connect()
    const input = xterm.onData((data) => type(data))
    const resized = xterm.onResize(({ cols, rows }) => send({ type: 'resize', cols, rows }))
    // Também dispara quando a aba escondida volta a aparecer.
    const observer = new ResizeObserver(() => {
      if (element.offsetWidth && element.offsetHeight) fit.fit()
    })
    observer.observe(element)

    return () => {
      disposed = true
      window.clearTimeout(retry)
      observer.disconnect()
      input.dispose()
      resized.dispose()
      socket.close()
      xterm.dispose()
      term.current = null
    }
  }, [terminalId])

  useEffect(() => {
    if (term.current) term.current.options.theme = theme()
  }, [state.theme])

  return <div className="terminal-host" ref={host} />
}
