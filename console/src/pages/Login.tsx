import { useEffect, useState } from 'react';
import { authConfig, localLogin, type AuthConfig } from '../lib/api';
import { Logo } from '../components/Logo';

export function Login({ onDone, notice }: { onDone: () => void; notice?: string }) {
  const [cfg, setCfg] = useState<AuthConfig | null>(null);
  const [user, setUser] = useState('');
  const [pass, setPass] = useState('');
  const [err, setErr] = useState(notice || '');
  const [busy, setBusy] = useState(false);
  useEffect(() => void authConfig().then(setCfg), []);

  const submit = async (e: React.FormEvent, bypass = false) => {
    e.preventDefault();
    setBusy(true);
    setErr('');
    try {
      await (bypass ? localLogin() : localLogin(user, pass));
      onDone();
    } catch (x) {
      setErr(x instanceof Error ? x.message : 'Sign-in failed');
    } finally {
      setBusy(false);
    }
  };

  return (
    <main className="login">
      <div className="card">
        <Logo className="mark" />
        <h1>GuestKit</h1>
        <p>Inspect, repair and migrate guest disks.</p>
        {err && <div className="err" role="alert" style={{ marginBottom: 14, textAlign: 'left' }}>{err}</div>}
        {cfg?.allow_local_bypass && !cfg.auth_enabled ? (
          <button className="btn primary" disabled={busy} onClick={(e) => submit(e, true)}>
            {busy ? 'Opening…' : 'Open console'}
          </button>
        ) : (
          <form onSubmit={submit}>
            <div className="field">
              <label htmlFor="u">Username</label>
              <input id="u" className="input" autoComplete="username" value={user} onChange={(e) => setUser(e.target.value)} autoFocus />
            </div>
            <div className="field">
              <label htmlFor="p">Password</label>
              <input id="p" className="input" type="password" autoComplete="current-password" value={pass} onChange={(e) => setPass(e.target.value)} />
            </div>
            <button className="btn primary" disabled={busy || !user || !pass}>{busy ? 'Signing in…' : 'Sign in'}</button>
            {(cfg?.oidc || cfg?.saml) && (
              <p style={{ margin: '16px 0 0', textAlign: 'center' }}>
                Single sign-on: {cfg.oidc && <a href="/api/v1/auth/oidc/login">OIDC</a>} {cfg.saml && <a href="/api/v1/auth/saml/login">SAML</a>}
              </p>
            )}
          </form>
        )}
      </div>
    </main>
  );
}
