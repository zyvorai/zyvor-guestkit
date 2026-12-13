import { useState } from 'react';
import { compareCopilot, compareVms, type CompareSummary, type Vm } from '../lib/api';
import { compareView, diffSections, type CompareView, type DiffSection } from '../lib/views';
import { Empty, Hero, Stat } from '../components/Ui';

export function Compare({ vms }: { vms: Vm[] | null }) {
  const [before, setBefore] = useState('');
  const [after, setAfter] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const [status, setStatus] = useState('');
  const [sections, setSections] = useState<DiffSection[] | null>(null);
  const [view, setView] = useState<CompareView | null>(null);
  const [summary, setSummary] = useState<CompareSummary | null>(null);

  const name = (id: string) => vms?.find((v) => v.id === id)?.name || id;
  const run = async () => {
    setBusy(true);
    setErr('');
    setStatus('');
    setSections(null);
    setView(null);
    setSummary(null);
    try {
      const { diff } = await compareVms(before, after, (t) => setStatus(t.status === 'pending' && (t.waited ?? 0) >= 10 ? 'Waiting for a worker to pick this up…' : t.status === 'running' ? 'Reading both disks…' : ''));
      const cv = compareView(diff);
      setView(cv);
      setSections(cv ? [] : diffSections(diff));
      // The written summary is a bonus: a diff without one is still a diff.
      compareCopilot(name(before), name(after), diff).then(setSummary).catch(() => {});
    } catch (e) {
      const m = e instanceof Error ? e.message : String(e);
      // Compare reads both disks inside zyvor-api itself, so the API needs the same disk access the worker has.
      setErr(/permission denied/i.test(m) ? `${m}. The API could not open the disks. Compare runs inside zyvor-api, so it needs the same privileged disk access as the worker.` : m);
    } finally {
      setBusy(false);
      setStatus('');
    }
  };

  return (
    <main className="page">
      <Hero eyebrow="Compare" title="What changed" accent="between two disks." lede="Pick a before and an after, for example a golden image and the machine built from it." />
      <div className="card">
        {!vms || vms.length < 2 ? (
          <Empty title="You need two disks" body="Import at least two disks to compare them." />
        ) : (
          <div className="row" style={{ alignItems: 'end' }}>
            {([['Before', before, setBefore], ['After', after, setAfter]] as const).map(([label, val, set]) => (
              <div className="field" key={label} style={{ flex: 1, minWidth: 220, marginBottom: 0 }}>
                <label htmlFor={label}>{label}</label>
                <select id={label} className="input" value={val} onChange={(e) => set(e.target.value)}>
                  <option value="">Choose a disk</option>
                  {vms.map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
                </select>
              </div>
            ))}
            <button className="btn primary" disabled={busy || !before || !after || before === after} onClick={run}>{busy ? 'Comparing…' : 'Compare'}</button>
          </div>
        )}
        {before && before === after && <p style={{ color: 'var(--fg-2)', marginTop: 10 }}>Choose two different disks.</p>}
        {busy && status && <p role="status" style={{ color: 'var(--fg-2)', marginTop: 10 }}>{status}</p>}
        {err && <div className="err" role="alert" style={{ marginTop: 14 }}>{err}</div>}
      </div>
      {summary && (
        <section className="section">
          <h2>{summary.headline}</h2>
          <div className="card">
            <p>{summary.summary}</p>
            {summary.recommendation && <p style={{ marginTop: 10 }}><b>Recommendation:</b> {summary.recommendation}</p>}
          </div>
        </section>
      )}
      {view && (
        <section className="section">
          <h2>Differences</h2>
          <div className="grid">
            <Stat k="Boot score" v={view.before != null && view.after != null ? `${view.before} to ${view.after}` : '—'} s={view.delta == null ? undefined : view.delta === 0 ? 'No change' : `${view.delta > 0 ? '+' : ''}${view.delta} points`} />
            <Stat k="Blockers" v={view.blockers ? `${view.blockers[0]} to ${view.blockers[1]}` : '—'} s={view.newWarnings ? `${view.newWarnings} new warning(s)` : 'No new warnings'} />
          </div>
          <div className="card" style={{ marginTop: 16 }}>
            {view.osChanges.length === 0 ? <p style={{ color: 'var(--fg-2)' }}>The operating system details are identical.</p> : (
              <div className="table-wrap"><table className="table">
                <thead><tr><th>Field</th><th>Before</th><th>After</th></tr></thead>
                <tbody>{view.osChanges.map(([k, a, b]) => <tr key={k}><td style={{ textTransform: 'capitalize' }}>{k}</td><td>{a}</td><td>{b}</td></tr>)}</tbody>
              </table></div>
            )}
          </div>
        </section>
      )}
      {sections && !view && (
        <section className="section">
          <h2>Differences</h2>
          <div className="card">
            {sections.length === 0 ? <p style={{ color: 'var(--fg-2)' }}>No differences found.</p> : sections.map((s) => (
              <details key={s.name} className="diff" open={sections.length <= 3}>
                <summary><b style={{ textTransform: 'capitalize' }}>{s.name}</b> <span className="chip">{s.lines.length}</span></summary>
                <ul>{s.lines.map((l, i) => <li key={i} className="mono">{l}</li>)}</ul>
              </details>
            ))}
          </div>
        </section>
      )}
    </main>
  );
}
