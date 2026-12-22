// SPDX-License-Identifier: AGPL-3.0-or-later
// Aprovação do `aidle.json`, antes de qualquer script dele rodar.

/** O arquivo inteiro, nunca truncado: quem aprova precisa ler tudo. */
export function ApproveConfig({ file, label, onApprove }: { file: string; label: string; onApprove: () => void }) {
  return (
    <div className="repo-config">
      <p>
        This branch has an <code>aidle.json</code> that you have not approved. Its scripts run commands on your computer, so
        read it first.
      </p>
      <pre>{file}</pre>
      <button className="btn btn--primary btn--sm" onClick={onApprove}>
        {label}
      </button>
    </div>
  )
}
