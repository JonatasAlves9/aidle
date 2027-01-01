// SPDX-License-Identifier: AGPL-3.0-or-later
// A primeira tela do app do celular: ligar este aparelho ao computador onde o Aidle roda.
import { useState } from 'react'
import { LoaderCircle, QrCode } from 'lucide-react'
import { pairWith, parsePayload } from '../api/connection'
import { BrandMark } from './parts'

/** A câmera lê o QR da tela "Phone access" do desktop. */
async function scanQr(): Promise<string> {
  const { Format, checkPermissions, requestPermissions, scan } = await import('@tauri-apps/plugin-barcode-scanner')
  let state = await checkPermissions()
  if (state !== 'granted') state = await requestPermissions()
  if (state !== 'granted') throw new Error('Allow the camera to scan the code, or type the details below.')
  const result = await scan({ windowed: false, formats: [Format.QRCode] })
  return result.content
}

const deviceName = () => (/iPhone|iPad/.test(navigator.userAgent) ? 'iPhone' : 'Android phone')

export function Pairing({ onPaired, reason }: { onPaired: () => void; reason?: string }) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState(reason)
  const [address, setAddress] = useState('')
  const [code, setCode] = useState('')

  const run = async (job: () => Promise<void>) => {
    setBusy(true)
    setError(undefined)
    try {
      await job()
      onPaired()
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      setBusy(false)
    }
  }

  const scan = () =>
    run(async () => {
      const payload = parsePayload(await scanQr())
      if (!payload) throw new Error("That isn't an Aidle code. Open Settings → Phone access on your computer.")
      await pairWith(payload, deviceName())
    })

  const typed = () =>
    run(async () => {
      const url = address.trim().replace(/\/+$/, '')
      const full = /^https?:\/\//.test(url) ? url : `http://${url}`
      await pairWith({ urls: [full], code }, deviceName())
    })

  return (
    <main className="pairing">
      <BrandMark size={40} />
      <h1>Connect to your computer</h1>
      <p className="muted">
        On your computer, open Aidle → Settings → <strong>Phone access</strong>, turn it on and scan the code.
      </p>
      <button className="btn btn--primary pairing-scan" disabled={busy} onClick={() => void scan()}>
        {busy ? <LoaderCircle size={18} className="icon spin" aria-hidden="true" /> : <QrCode size={18} className="icon" aria-hidden="true" />}
        Scan the code
      </button>
      {error && (
        <p className="pairing-error" role="alert">
          {error}
        </p>
      )}
      <details className="pairing-manual">
        <summary>Type it instead</summary>
        <label>
          Address
          <input
            value={address}
            onChange={(e) => setAddress(e.target.value)}
            placeholder="192.168.0.10:7434"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            inputMode="url"
          />
        </label>
        <label>
          Code
          <input
            value={code}
            onChange={(e) => setCode(e.target.value.toUpperCase())}
            placeholder="ABCD2345"
            autoCapitalize="characters"
            autoCorrect="off"
            spellCheck={false}
          />
        </label>
        <button className="btn" disabled={busy || !address.trim() || code.trim().length < 8} onClick={() => void typed()}>
          Connect
        </button>
      </details>
    </main>
  )
}
