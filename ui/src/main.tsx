// SPDX-License-Identifier: AGPL-3.0-or-later
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import '@fontsource/public-sans/400.css'
import '@fontsource/public-sans/500.css'
import '@fontsource/public-sans/600.css'
import '@fontsource/jetbrains-mono/400.css'
import '@fontsource/jetbrains-mono/500.css'
import './index.css'
import { connectDaemon } from './api/connection'
import App from './App.tsx'
import { PetApp } from './components/pet/PetApp'
import { restoreWidths } from './state/panelWidth'

restoreWidths()
import { dismissSplash, prepareSplash } from './splash'

prepareSplash()

/** A janela do mascote: transparente, sem splash, sem barra lateral nem título. */
const floating = window.location.hash.startsWith('#/pet')
if (floating) {
  document.documentElement.dataset.surface = 'pet'
  document.getElementById('splash')?.remove()
}

const root = createRoot(document.getElementById('root')!)

// No app desktop, a UI só começa depois que o daemon está no ar.
const start = (): Promise<void> =>
  connectDaemon().then(
    () => {
      root.render(<StrictMode>{floating ? <PetApp /> : <App />}</StrictMode>)
      dismissSplash()
    },
    (error: unknown) => {
      // O erro aparece na janela principal; o mascote só tenta de novo.
      if (floating) return void window.setTimeout(() => void start(), 5000)
      dismissSplash()
      root.render(
        <div className="boot-error">
          <div className="drag-strip" data-tauri-drag-region />
          <h1>Couldn't start the daemon</h1>
          <pre>{String(error)}</pre>
          <button className="btn btn--primary" onClick={() => void start()}>
            Try again
          </button>
        </div>,
      )
    },
  )

void start()
