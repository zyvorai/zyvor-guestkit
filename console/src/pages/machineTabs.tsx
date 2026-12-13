import { useEffect, useState } from 'react';
import { ChevronRight, File, Folder } from 'lucide-react';
import { explorePath, runJob } from '../lib/api';
import { exploreView, type DoctorView, type Entry, type Finding, type InspectView, type Item, type PassportView, type PlanView, type RepairView } from '../lib/views';
import { bytes } from '../lib/format';
import { Chip } from '../components/Ui';

const sevTone = { high: 'bad', medium: 'warn', low: undefined, info: undefined } as const;
const muted = { color: 'var(--fg-2)' } as const;

export const Hint = ({ children }: { children: React.ReactNode }) => <p style={muted}>{children}</p>;

export function Ring({ score, label }: { score: number | null; label: string }) {
  const tone = score == null ? 'var(--fg-3)' : score >= 90 ? 'var(--ok)' : score >= 70 ? 'var(--warn)' : 'var(--bad)';
  return (
    <div className="ring" style={{ ['--p' as string]: score ?? 0, ['--c' as string]: tone, position: 'relative' }} role="img" aria-label={`${label} ${score ?? 'unknown'} of 100`}>
      <div>
        <span>
          <b>{score ?? '—'}</b>
          <small>of 100</small>
        </span>
      </div>
    </div>
  );
}

export function Findings({ items }: { items: Finding[] }) {
  if (!items.length) return <Hint>No findings.</Hint>;
  return (
    <>
      {items.map((f, i) => (
        <div className="finding" key={i}>
          <div className="t">
            <Chip tone={sevTone[f.severity]}>{f.severity}</Chip>
            {f.title}
          </div>
          {f.detail && <p>{f.detail}</p>}
          {f.fix && (
            <div className="fix">
              <b>Fix:</b> {f.fix}
            </div>
          )}
        </div>
      ))}
    </>
  );
}

export function Steps({ items, empty }: { items: Item[]; empty: string }) {
  if (!items.length) return <Hint>{empty}</Hint>;
  return (
    <ol className="steps">
      {items.map((x, i) => (
        <li key={i}>
          <b>{x.title}</b>
          {x.detail && <p>{x.detail}</p>}
        </li>
      ))}
    </ol>
  );
}

export function InspectTab({ v }: { v: InspectView | null }) {
  if (!v) return <Hint>Run <b>Inspect</b> to read the operating system, packages, services and users from the disk.</Hint>;
  const big = { fontSize: 22 } as const;
  return (
    <div className="grid">
      <div><div className="eyebrow">Operating system</div><b style={big}>{v.os}</b><p style={muted}>Kernel {v.kernel}</p></div>
      <div><div className="eyebrow">Packages</div><b style={big}>{v.packages.count}</b><p style={muted}>{v.packages.manager || 'manager unknown'}</p></div>
      <div><div className="eyebrow">Services</div><b style={big}>{v.services}</b></div>
      <div><div className="eyebrow">Users</div><b style={big}>{v.users.length}</b><p style={muted}>{v.users.slice(0, 6).join(', ')}</p></div>
      {v.facts.map(([k, x]) => (
        <div key={k}><div className="eyebrow">{k}</div><b>{x}</b></div>
      ))}
    </div>
  );
}

export function DoctorTab({ v, target }: { v: DoctorView | null; target: string }) {
  if (!v) return <Hint>Run <b>Doctor</b> to score how well this disk will boot on {target}.</Hint>;
  return (
    <>
      <div className="row" style={{ gap: 28, marginBottom: 12 }}>
        <Ring score={v.score} label="Boot score" />
        <div><div className="eyebrow">Verdict</div><b style={{ fontSize: 24, letterSpacing: '-0.02em' }}>{v.decision || 'No verdict'}</b></div>
      </div>
      <Findings items={v.findings} />
    </>
  );
}

export function PlanTab({ v, target }: { v: PlanView | null; target: string }) {
  if (!v) return <Hint>Run <b>Migration plan</b> to list what has to change before this disk boots on {target}.</Hint>;
  return (
    <>
      <div className="row" style={{ gap: 28, marginBottom: 12 }}>
        {v.score != null && <Ring score={v.score} label="Migration readiness" />}
        <div><div className="eyebrow">Target</div><b style={{ fontSize: 24, letterSpacing: '-0.02em' }}>{v.target || target}</b></div>
      </div>
      <h3 className="sub">Required changes</h3>
      <Steps items={v.changes} empty="No changes are required." />
      {v.operations.length > 0 && (<><h3 className="sub">Operations</h3><Steps items={v.operations} empty="" /></>)}
    </>
  );
}

export function RepairTab({ v, busy, onPreview, onApply }: { v: RepairView | null; busy: boolean; onPreview: () => void; onApply: () => void }) {
  return (
    <>
      <div className="row" style={{ marginBottom: 16 }}>
        <button className="btn primary" disabled={busy} onClick={onPreview}>Preview repair</button>
        <button className="btn danger" disabled={busy || !v || !v.dryRun || v.operations.length === 0} onClick={onApply}>Apply repair…</button>
      </div>
      {!v ? <Hint>Preview shows the boot repairs that would be made. Nothing is changed until you apply.</Hint> : (
        <>
          <Chip tone={v.dryRun ? undefined : 'ok'}>{v.dryRun ? 'Preview only, nothing changed' : 'Applied'}</Chip>
          {v.summary && <p style={{ ...muted, marginTop: 12 }}>{v.summary}</p>}
          <div style={{ marginTop: 12 }}><Steps items={v.operations} empty="Nothing to repair." /></div>
        </>
      )}
    </>
  );
}

export function PassportTab({ v, target }: { v: PassportView | null; target: string }) {
  if (!v) return <Hint>Run <b>Passport</b> for a portable summary of this disk's readiness for {target}.</Hint>;
  return (
    <>
      {v.verdict && <div style={{ marginBottom: 16 }}><div className="eyebrow">Verdict</div><b style={{ fontSize: 24, letterSpacing: '-0.02em' }}>{v.verdict}</b></div>}
      <div className="grid">
        {v.facts.filter(([k]) => !['verdict', 'status', 'decision'].includes(k)).map(([k, x]) => (
          <div key={k}><div className="eyebrow" style={{ textTransform: 'capitalize' }}>{k}</div><b>{x}</b></div>
        ))}
      </div>
    </>
  );
}

export function FilesTab({ vmId, active }: { vmId: string; active: boolean }) {
  const [path, setPath] = useState('/');
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [preview, setPreview] = useState<{ path: string; content: string; truncated: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');

  const open = async (target: string, action: 'ls' | 'cat') => {
    setBusy(true);
    setErr('');
    try {
      const v = exploreView(await runJob(explorePath(vmId), undefined, { action, path: target }));
      if (action === 'ls') {
        setPath(v.path || target);
        setEntries(v.entries);
        setPreview(null);
      } else setPreview({ path: v.path || target, content: v.content, truncated: v.truncated });
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    setEntries(null);
    setPreview(null);
    setPath('/');
  }, [vmId]);
  useEffect(() => {
    if (active && entries === null && !busy) void open('/', 'ls');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, vmId]);

  const join = (n: string) => (path === '/' ? `/${n}` : `${path}/${n}`);
  const parts = path.split('/').filter(Boolean);
  return (
    <>
      <div className="crumbs" aria-label="Path">
        <button onClick={() => open('/', 'ls')}>/</button>
        {parts.map((p, i) => (
          <span key={i}>
            <ChevronRight size={13} />
            <button onClick={() => open('/' + parts.slice(0, i + 1).join('/'), 'ls')}>{p}</button>
          </span>
        ))}
      </div>
      {err && <div className="err" role="alert" style={{ marginBottom: 12 }}>{err}</div>}
      {busy && !entries && <Hint>Reading the disk…</Hint>}
      {entries && (
        <div className="files" aria-busy={busy}>
          {entries.length === 0 && <Hint>This folder is empty.</Hint>}
          {entries.map((e) => (
            <button key={e.name} onClick={() => open(join(e.name), e.dir ? 'ls' : 'cat')}>
              {e.dir ? <Folder size={16} /> : <File size={16} />}
              <span>{e.name}</span>
              <small>{e.dir ? '' : bytes(e.size)}</small>
            </button>
          ))}
        </div>
      )}
      {preview && (
        <div style={{ marginTop: 16 }}>
          <div className="eyebrow">{preview.path}</div>
          <pre className="mono preview">{preview.content || '(empty)'}</pre>
          {preview.truncated && <Hint>Showing the start of the file.</Hint>}
        </div>
      )}
    </>
  );
}
