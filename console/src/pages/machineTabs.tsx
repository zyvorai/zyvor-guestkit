import { useEffect, useState } from 'react';
import { ChevronRight, File, Folder } from 'lucide-react';
import { askCopilot, explorePath, getBriefing, runJob, vmJobs, PROFILES, type Briefing, type Insight, type JobRow } from '../lib/api';
import { exploreView, type DoctorView, type Entry, type Finding, type InspectView, type Item, type PassportView, type PlanView, type RepairView } from '../lib/views';
import { ago, bytes } from '../lib/format';
import { Chip, statusTone } from '../components/Ui';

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
      <div className="row" style={{ gap: 28, marginBottom: 12, alignItems: 'center' }}>
        {v.score != null && <Ring score={v.score} label="Migration readiness" />}
        {v.boot != null && <Ring score={v.boot} label="Boot" />}
        <div>
          <div className="eyebrow">Target</div>
          <b style={{ fontSize: 24, letterSpacing: '-0.02em' }}>{v.target || target}</b>
          {v.downtime != null && <div style={{ color: 'var(--fg-2)', marginTop: 4 }}>About {v.downtime} min downtime</div>}
        </div>
      </div>
      {v.summary && <p style={{ color: 'var(--fg-2)', marginBottom: 8 }}>{v.summary}</p>}
      {v.drivers.length > 0 && <p style={{ marginBottom: 8 }}>Drivers to add: {v.drivers.map((d) => <span key={d} className="chip" style={{ marginRight: 6 }}>{d}</span>)}</p>}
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
  const tone = v.verdict === 'ready' ? 'ok' : v.blockers.length ? 'bad' : 'warn';
  return (
    <>
      <div className="row" style={{ gap: 28, marginBottom: 18, alignItems: 'center' }}>
        {v.boot != null && <Ring score={v.boot} label="Boot" />}
        {v.migration != null && <Ring score={v.migration} label="Migration" />}
        {v.verdict && <div><div className="eyebrow">Verdict</div><Chip tone={tone}>{v.verdict}</Chip></div>}
      </div>
      {v.blockers.length > 0 && (
        <div style={{ marginBottom: 14 }}>
          <div className="eyebrow">Blockers</div>
          <ul className="steps">{v.blockers.map((b, i) => <li key={i}>{b}</li>)}</ul>
        </div>
      )}
      {v.actions.length > 0 && (
        <div style={{ marginBottom: 14 }}>
          <div className="eyebrow">Recommended actions</div>
          <ul className="steps">{v.actions.map((b, i) => <li key={i}>{b}</li>)}</ul>
        </div>
      )}
      <div className="grid">
        {v.facts.map(([k, x]) => (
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

export function AskTab({ vmId, hasRun }: { vmId: string; hasRun: boolean }) {
  const [briefing, setBriefing] = useState<Briefing | null>(null);
  const [note, setNote] = useState('');
  const [asked, setAsked] = useState<Insight[]>([]);
  const [q, setQ] = useState('');
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setBriefing(null);
    setNote('');
    setAsked([]);
    getBriefing(vmId)
      .then((r) => setBriefing(r.briefing))
      .catch((e) => setNote(e instanceof Error ? e.message : String(e)));
    // A Doctor run (hasRun flips) creates the briefing this tab reads.
  }, [vmId, hasRun]);

  const ask = async (question: string) => {
    if (!question.trim()) return;
    setBusy(true);
    setNote('');
    try {
      const r = await askCopilot(vmId, question.trim());
      setAsked((a) => [r.insight, ...a]);
      if (r.briefing) setBriefing(r.briefing);
      setQ('');
    } catch (e) {
      setNote(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      {briefing ? (
        <div style={{ marginBottom: 20 }}>
          <div className="row" style={{ gap: 8, marginBottom: 8 }}>
            <Chip tone={briefing.blocker_count ? 'bad' : briefing.warning_count ? 'warn' : 'ok'}>{briefing.readiness}</Chip>
            <Chip>{briefing.blocker_count} blocker(s)</Chip>
            <Chip>{briefing.warning_count} warning(s)</Chip>
          </div>
          <b style={{ fontSize: 24, letterSpacing: '-0.02em' }}>{briefing.headline}</b>
          <p style={{ ...muted, marginTop: 6 }}>{briefing.summary}</p>
          {briefing.next_workflow && <p style={{ marginTop: 8 }}><b>Next:</b> {briefing.next_workflow}</p>}
        </div>
      ) : (
        <Hint>{note ? 'There is no briefing for this disk yet.' : 'Loading the briefing…'} Run <b>Doctor</b> and the answers will appear here.</Hint>
      )}
      <form className="row" onSubmit={(e) => (e.preventDefault(), void ask(q))} style={{ margin: '12px 0' }}>
        <input className="input" style={{ flex: 1, minWidth: 220 }} placeholder="Ask about this disk, for example: what blocks the migration?" aria-label="Question" value={q} onChange={(e) => setQ(e.target.value)} />
        <button className="btn primary" disabled={busy || !briefing || !q.trim()}>{busy ? 'Thinking…' : 'Ask'}</button>
      </form>
      {briefing && note && <div className="err" role="alert">{note}</div>}
      {[...asked, ...(briefing?.insights || []).filter((b) => !asked.some((a) => a.id === b.id))].map((i, n) => (
        <div className="finding" key={`${i.id}-${n}`}>
          <div className="t">{i.question}</div>
          <p style={{ whiteSpace: 'pre-wrap' }}>{i.answer}</p>
        </div>
      ))}
    </>
  );
}

export function ProfilesTab({ v, busy, onRun }: { v: Finding[] | null; busy: boolean; onRun: (profiles: string[]) => void }) {
  const [on, setOn] = useState<string[]>([...PROFILES]);
  return (
    <>
      <div className="row" style={{ marginBottom: 16 }}>
        {PROFILES.map((p) => (
          <label key={p} className="chip" style={{ cursor: 'pointer', textTransform: 'capitalize' }}>
            <input type="checkbox" checked={on.includes(p)} onChange={(e) => setOn((xs) => (e.target.checked ? [...xs, p] : xs.filter((x) => x !== p)))} /> {p}
          </label>
        ))}
        <button className="btn primary" disabled={busy || on.length === 0} onClick={() => onRun(on)}>Run profiles</button>
      </div>
      {v == null ? <Hint>Profiles check the disk against security, compliance, hardening and migration baselines.</Hint> : <Findings items={v} />}
    </>
  );
}

export function HistoryTab({ vmId, refresh }: { vmId: string; refresh: number }) {
  const [rows, setRows] = useState<JobRow[] | null>(null);
  const [err, setErr] = useState('');
  useEffect(() => {
    setErr('');
    vmJobs(vmId).then(setRows).catch((e) => setErr(e instanceof Error ? e.message : String(e)));
  }, [vmId, refresh]);
  if (err) return <div className="err" role="alert">{err}</div>;
  if (!rows) return <Hint>Loading…</Hint>;
  if (!rows.length) return <Hint>Nothing has been run on this disk yet.</Hint>;
  return (
    <div className="table-wrap">
      <table className="table">
        <thead><tr><th>Operation</th><th>Status</th><th>Started</th><th>Took</th></tr></thead>
        <tbody>
          {rows.map((j) => (
            <tr key={j.id}>
              <td>{j.operation}</td>
              <td><Chip tone={statusTone(j.status)}>{j.status}</Chip></td>
              <td>{ago(j.submitted_at)}</td>
              <td>{took(j.submitted_at, j.completed_at)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function took(a: string, b?: string | null): string {
  if (!b) return '—';
  const s = Math.max(0, Math.round((Date.parse(b) - Date.parse(a)) / 1000));
  return Number.isNaN(s) ? '—' : s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`;
}
