import { useRef, useState } from 'react';
import { importFile, importFromUrl } from '../lib/api';
import { Hero } from '../components/Ui';
import { useToast } from '../components/Toast';
import { go } from '../lib/router';

export function Import({ onDone }: { onDone: () => void }) {
  const notify = useToast();
  const pick = useRef<HTMLInputElement>(null);
  const [over, setOver] = useState(false);
  const [pct, setPct] = useState<number | null>(null);
  const [url, setUrl] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');

  const finish = (name: string) => {
    notify(`${name} imported`);
    onDone();
    go('/machines');
  };
  const upload = async (f?: File | null) => {
    if (!f) return;
    setErr('');
    setPct(0);
    try {
      const vm = await importFile(f, setPct);
      finish(vm.name);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
      setPct(null);
    }
  };
  const fetchUrl = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr('');
    try {
      finish((await importFromUrl(url.trim())).name);
    } catch (x) {
      setErr(x instanceof Error ? x.message : String(x));
    } finally {
      setBusy(false);
    }
  };

  return (
    <main className="page">
      <Hero eyebrow="Import" title="Bring a disk" accent="into the vault." lede="qcow2, raw, VMDK, VHD, VDI and ISO. The disk stays on your storage; GuestKit reads it, it never boots it." />
      {err && <div className="err" role="alert" style={{ marginBottom: 16 }}>{err}</div>}
      <div className="card">
        <div
          className={`drop ${over ? 'over' : ''}`}
          role="button"
          tabIndex={0}
          onClick={() => pick.current?.click()}
          onKeyDown={(e) => (e.key === 'Enter' || e.key === ' ') && pick.current?.click()}
          onDragOver={(e) => (e.preventDefault(), setOver(true))}
          onDragLeave={() => setOver(false)}
          onDrop={(e) => (e.preventDefault(), setOver(false), upload(e.dataTransfer.files[0]))}
        >
          <b style={{ fontSize: 20, color: 'var(--fg)' }}>Drop a disk image here</b>
          <p>or click to choose a file</p>
          <input ref={pick} type="file" hidden onChange={(e) => upload(e.target.files?.[0])} />
        </div>
        {pct != null && <div className="bar" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}><i style={{ width: `${pct}%` }} /></div>}
      </div>
      <section className="section">
        <h2>From a URL</h2>
        <form className="card" onSubmit={fetchUrl}>
          <div className="field">
            <label htmlFor="url">Image URL</label>
            <input id="url" className="input" type="url" required placeholder="https://example.com/disk.qcow2" value={url} onChange={(e) => setUrl(e.target.value)} />
          </div>
          <button className="btn primary" disabled={busy || !url}>{busy ? 'Fetching…' : 'Import from URL'}</button>
        </form>
      </section>
    </main>
  );
}
