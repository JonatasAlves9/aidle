// SPDX-License-Identifier: AGPL-3.0-or-later
import { readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// O daemon grava o token da API em <dados>/token. Lido a cada pedido, porque o daemon pode
// subir depois do Vite. Só para desenvolvimento: no app, o shell entrega o token à WebView.
function daemonToken(): string | undefined {
  const dir = process.env.AIDLE_DATA_DIR ?? join(homedir(), '.aidle')
  try {
    return readFileSync(join(dir, 'token'), 'utf8').trim()
  } catch {
    return undefined
  }
}

const addToken = (proxyReq: { setHeader: (name: string, value: string) => void }) => {
  const token = daemonToken()
  if (token) proxyReq.setHeader('authorization', `Bearer ${token}`)
}

// Em desenvolvimento, a UI fala com o daemon pelo proxy (mesma origem, sem CORS). `Host` e
// `Origin` seguem como vieram: o daemon recusa pedidos de outros sites (ver docs/api.md).
export default defineConfig({
  plugins: [react()],
  server: {
    proxy: {
      '/api': {
        target: `http://127.0.0.1:${process.env.AIDLE_PORT ?? '7433'}`,
        rewrite: (path) => path.replace(/^\/api/, ''),
        ws: true,
        configure: (proxy) => {
          proxy.on('proxyReq', addToken)
          proxy.on('proxyReqWs', addToken)
        },
      },
    },
  },
})
