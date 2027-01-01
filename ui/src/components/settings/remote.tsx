// SPDX-License-Identifier: AGPL-3.0-or-later
// Usar o Aidle pelo celular: ligar o acesso, parear por QR e revogar aparelhos.
import { useCallback, useEffect, useState } from 'react'
import QRCode from 'qrcode'
import { api, type RemotePairing, type RemoteSettings, type RemoteStatus } from '../../api/client'
import { Row, Toggle } from './parts'

function Qr({ text }: { text: string }) {
  const [src, setSrc] = useState('')
  useEffect(() => {
    void QRCode.toDataURL(text, { margin: 2, width: 240, errorCorrectionLevel: 'M' }).then(setSrc)
  }, [text])
  // Fundo branco fixo: o leitor precisa do contraste, qualquer que seja o tema.
  return src ? <img className="qr" src={src} width={240} height={240} alt="Pairing code for your phone" /> : null
}

const ago = (iso: string | null) => (iso ? new Date(iso).toLocaleString() : 'Never')

export function PhoneAccess() {
  const [status, setStatus] = useState<RemoteStatus>()
  const [pairing, setPairing] = useState<RemotePairing>()
  const [error, setError] = useState<string>()

  const refresh = useCallback(() => api.remote().then(setStatus, (e: Error) => setError(e.message)), [])
  useEffect(() => {
    void refresh()
    const timer = window.setInterval(() => void refresh(), 5000)
    return () => window.clearInterval(timer)
  }, [refresh])

  const change = async (patch: Partial<RemoteSettings>) => {
    if (!status) return
    setError(undefined)
    setPairing(undefined)
    try {
      setStatus(await api.setRemote({ ...status.settings, ...patch }))
    } catch (e) {
      setError((e as Error).message)
    }
  }

  const pair = async () => {
    setError(undefined)
    try {
      setPairing(await api.remotePairing())
    } catch (e) {
      setError((e as Error).message)
    }
  }

  // o código vale 5 minutos
  useEffect(() => {
    if (!pairing) return
    const timer = window.setTimeout(() => setPairing(undefined), pairing.expires_in_secs * 1000)
    return () => window.clearTimeout(timer)
  }, [pairing])

  if (!status) return <p className="muted">{error ?? 'Loading…'}</p>
  const { settings, tailscale } = status

  return (
    <>
      {error && (
        <p className="status" data-tone="negative" role="alert">
          {error}
        </p>
      )}
      <Row
        title="Same Wi-Fi"
        desc="Reach this computer from a phone on the same network."
        hint={status.lan_url ? <code>{status.lan_url}</code> : 'Traffic on the local network is not encrypted.'}
      >
        <Toggle label="Same Wi-Fi" checked={settings.lan} onChange={(lan) => void change({ lan })} />
      </Row>
      <Row
        title="Tailscale"
        desc="Reach it from anywhere, through your private Tailscale network, over HTTPS."
        hint={
          !tailscale.installed ? (
            'Tailscale is not installed on this computer.'
          ) : tailscale.error ? (
            tailscale.error
          ) : tailscale.url ? (
            <code>{tailscale.url}</code>
          ) : (
            'Needs Tailscale installed and signed in on this computer and on your phone.'
          )
        }
      >
        <Toggle
          label="Tailscale"
          checked={settings.tailscale}
          disabled={!tailscale.installed}
          onChange={(value) => void change({ tailscale: value })}
        />
      </Row>
      <Row
        title="Pair a phone"
        desc="Open the Aidle app on your phone and scan this code. It works once and expires in 5 minutes."
        stacked
      >
        {!status.running ? (
          <span className="muted">Turn on Same Wi-Fi or Tailscale first.</span>
        ) : pairing ? (
          <div className="pair-box">
            <Qr text={pairing.payload} />
            <p>
              Or type the code: <code>{pairing.code}</code>
            </p>
            {pairing.urls.map((u) => (
              <p key={u} className="muted">
                <code>{u}</code>
              </p>
            ))}
          </div>
        ) : (
          <button className="btn" onClick={() => void pair()}>
            Show the code
          </button>
        )}
      </Row>
      <Row title="Paired phones" desc="Each phone has its own key. Remove one and it loses access at once." stacked>
        {status.devices.length === 0 ? (
          <span className="muted">None yet.</span>
        ) : (
          <ul className="device-list">
            {status.devices.map((d) => (
              <li key={d.id}>
                <div>
                  <strong>{d.name}</strong>
                  <span className="muted">Last used: {ago(d.last_seen)}</span>
                </div>
                <button className="btn btn--sm" onClick={() => void api.revokeDevice(d.id).then(refresh)}>
                  Remove
                </button>
              </li>
            ))}
          </ul>
        )}
      </Row>
    </>
  )
}
