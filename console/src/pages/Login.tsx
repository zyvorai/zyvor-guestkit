import { useEffect, useState } from 'react';
import { authConfig, localLogin, type AuthConfig } from '../lib/api';
import { Logo } from '../components/Logo';

export function Login({ onDone, notice }: { onDone: () => void; notice?: string }) {
  const [cfg, setCfg] = useState<AuthConfig | null>(null);
  const [err, setErr] = useState(notice || '');
  const [busy, setBusy] = useState(false);
  useEffect(() => void authConfig().then(setCfg), []);

  const local = async () => {
    setBusy(true);
    setErr('');
    try {
      await localLogin();
      onDone();
    } catch (x) {
      setErr(x instanceof Error ? x.message : 'Sign-in failed');
    } finally {
      setBusy(false);
    }
  };

  // The API has no username and password: it offers a local operator sign-in and optional SSO.
  const noWay = cfg && !cfg.allow_local_bypass && !cfg.oidc && !cfg.saml;
  return (
    <main className="login">
      <div className="card">
        <Logo className="mark" />
        <h1>GuestKit</h1>
        <p>Inspect, repair and migrate guest disks.</p>
        {err && <div className="err" role="alert" style={{ marginBottom: 14, textAlign: 'left' }}>{err}</div>}
        {!cfg && <p style={{ margin: 0 }}>Loading…</p>}
        {cfg?.allow_local_bypass && (
          <button className="btn primary" disabled={busy} onClick={local}>
            {busy ? 'Signing in…' : cfg.auth_enabled ? 'Continue as local operator' : 'Open console'}
          </button>
        )}
        {cfg?.oidc && <a className="btn" style={{ marginTop: 10 }} href="/api/v1/auth/oidc/login">{cfg.oidcLabel}</a>}
        {cfg?.saml && <a className="btn" style={{ marginTop: 10 }} href="/api/v1/auth/saml/login">{cfg.samlLabel}</a>}
        {noWay && (
          <p role="status" style={{ margin: 0, textAlign: 'left' }}>
            Sign-in is not set up yet. An administrator has to enable the local operator sign-in or single sign-on in the zyvor-api identity settings.
          </p>
        )}
      </div>
    </main>
  );
}
