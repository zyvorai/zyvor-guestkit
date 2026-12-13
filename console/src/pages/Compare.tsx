import { useState } from 'react';
import { compareCopilot, compareVms, type CompareSummary, type Vm } from '../lib/api';
import { diffSections, type DiffSection } from '../lib/views';
import { Empty, Hero } from '../components/Ui';

export function Compare({ vms }: { vms: Vm[] | null }) {
  const [before, setBefore] = useState('');
  const [after, setAfter] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const [sections, setSections] = useState<DiffSection[] | null>(null);
  const [summary, setSummary] = useState<CompareSummary | null>(null);

  const name = (id: string) => vms?.find((v) => v.id === id)?.name || id;
  const run = async () => {
    setBusy(true);
    setErr('');
    setSections(null);
    setSummary(null);
    try {
      const { diff } = await compareVms(before, after);
      setSections(diffSections(diff));
      // The written summary is a bonus: a diff without one is still a diff.
      compareCopilot(name(before), name(after), diff).then(setSummary).catch(() => {});
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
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
      {sections && (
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
