import { useCallback, useEffect, useState } from 'react';
import { AuthRequired, authConfig, listVms, token, type Vm } from './lib/api';
import { useRoute, go } from './lib/router';
import { PAGES } from './lib/nav';
import { Nav } from './components/Nav';
import { Palette } from './components/Palette';
import { ToastProvider } from './components/Toast';
import { Login } from './pages/Login';
import { Overview } from './pages/Overview';
import { Machines } from './pages/Machines';
import { Machine } from './pages/Machine';
import { Import } from './pages/Import';
import { Compare } from './pages/Compare';
import { KubeVms, VmTools } from './pages/Cluster';
import { Hero } from './components/Ui';

export function App() {
  const [signedIn, setSignedIn] = useState<boolean | null>(null);
  const [notice, setNotice] = useState('');
  const [vms, setVms] = useState<Vm[] | null>(null);
  const [error, setError] = useState('');
  const [palette, setPalette] = useState(false);
  const [seg, id] = useRoute();
  const page = seg || 'overview';

  const load = useCallback(() => {
    setError('');
    listVms().then(setVms).catch((e) => {
      if (e instanceof AuthRequired) (setNotice(e.message), setSignedIn(false));
      else setError(e.message);
    });
  }, []);

  useEffect(() => {
    authConfig().then((c) => setSignedIn(!c.auth_enabled || !!token.get()));
  }, []);
  useEffect(() => {
    if (signedIn) load();
  }, [signedIn, load]);
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') (e.preventDefault(), setPalette((p) => !p));
    };
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  }, []);
  useEffect(() => {
    document.title = page === 'overview' ? 'GuestKit' : `${page[0].toUpperCase()}${page.slice(1)} · GuestKit`;
  }, [page]);

  const signOut = () => (token.clear(), setVms(null), setSignedIn(false), go('/'));
  const flipTheme = () => {
    const el = document.documentElement;
    const dark = el.dataset.theme === 'dark' || (!el.dataset.theme && matchMedia('(prefers-color-scheme: dark)').matches);
    el.dataset.theme = dark ? 'light' : 'dark';
    localStorage.setItem('guestkit.theme', el.dataset.theme);
  };

  if (signedIn === null) return null;
  if (!signedIn) return <Login notice={notice} onDone={() => (setNotice(''), setSignedIn(true))} />;

  return (
    <ToastProvider>
      <Nav page={page} signedIn onPalette={() => setPalette(true)} onSignOut={signOut} />
      <Palette open={palette} onClose={() => setPalette(false)} vms={vms || []} onTheme={flipTheme} onSignOut={signOut} />
      {page === 'overview' && <Overview />}
      {page === 'machines' && !id && <Machines vms={vms} error={error} reload={load} />}
      {page === 'machines' && id && <Machine vm={vms?.find((v) => v.id === id)} onChanged={load} />}
      {page === 'import' && <Import onDone={load} />}
      {page === 'compare' && <Compare vms={vms} />}
      {page === 'kubevirt' && <KubeVms />}
      {page === 'vmtools' && <VmTools />}
      {!PAGES.includes(page) && (
        <main className="page">
          <Hero eyebrow="Not found" title="There is no page" accent="by that name." lede="Use the menu above, or press ⌘K to search.">
            <button className="btn primary" onClick={() => go('/')}>Go to Overview</button>
          </Hero>
        </main>
      )}
    </ToastProvider>
  );
}
