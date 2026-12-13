import { useState } from 'react';
import { ChevronLeft } from 'lucide-react';
import { runOp, deleteVm, type Op, type Vm } from '../lib/api';
import { doctorView, inspectView, type DoctorView, type InspectView } from '../lib/views';
import { bytes } from '../lib/format';
import { Chip, Hero, statusTone } from '../components/Ui';
import { useToast } from '../components/Toast';
import { go } from '../lib/router';

type Tab = 'inspect' | 'doctor' | 'raw';

const sevTone = { high: 'bad', medium: 'warn', low: undefined, info: undefined } as const;

export function Machine({ vm, onChanged }: { vm: Vm | undefined; onChanged: () => void }) {
  const notify = useToast();
  const [tab, setTab] = useState<Tab>('inspect');
  const [target, setTarget] = useState('kvm');
  const [busy, setBusy] = useState<Op | null>(null);
  const [progress, setProgress] = useState('');
  const [error, setError] = useState('');
  const [inspect, setInspect] = useState<InspectView | null>(null);
  const [doctor, setDoctor] = useState<DoctorView | null>(null);
  const [raw, setRaw] = useState<unknown>(null);

  if (!vm) {
    return (
      <main className="page">
        <Hero eyebrow="Machine" title="That disk is not here." lede="It may have been removed, or the list has not loaded yet." >
          <button className="btn primary" onClick={() => go('/machines')}>Back to machines</button>
        </Hero>
      </main>
    );
  }

  const run = async (op: Op) => {
    setBusy(op);
    setError('');
    setProgress('Starting…');
    try {
      const result = await runOp(op, vm.id, target, (t) => setProgress(`${t.status}${t.message ? ` — ${t.message}` : ''}`));
      setRaw(result);
      if (op === 'inspect') {
        const v = inspectView(result);
        setInspect(v);
        setTab('inspect');
        if (!v) setError('Inspect finished but returned no inventory.');
      } else if (op === 'doctor') {
        setDoctor(doctorView(result));
        setTab('doctor');
      } else {
        setTab('raw');
      }
      notify(`${op[0].toUpperCase()}${op.slice(1)} finished`);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
      setProgress('');
    }
  };

  const remove = async () => {
    if (!confirm(`Remove ${vm.name} from the vault? This cannot be undone.`)) return;
    try {
      await deleteVm(vm.id);
      notify(`${vm.name} removed`);
      onChanged();
      go('/machines');
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const score = doctor?.score;
  const tone = score == null ? 'var(--fg-3)' : score >= 90 ? 'var(--ok)' : score >= 70 ? 'var(--warn)' : 'var(--bad)';

  return (
    <main className="page">
      <a className="crumb" href="#/machines"><ChevronLeft size={15} /> Machines</a>
      <Hero eyebrow={`${vm.format} · ${bytes(vm.size_bytes)}`} title={vm.name}>
        <Chip tone={statusTone(vm.status)}>{vm.status}</Chip>
      </Hero>

      <div className="card">
        <div className="row" style={{ justifyContent: 'space-between' }}>
          <div className="row">
            <button className="btn primary" disabled={!!busy} onClick={() => run('inspect')}>Inspect</button>
            <button className="btn primary" disabled={!!busy} onClick={() => run('doctor')}>Doctor</button>
            <button className="btn" disabled={!!busy} onClick={() => run('passport')}>Passport</button>
            <button className="btn" disabled={!!busy} onClick={() => run('plan')}>Migration plan</button>
          </div>
          <div className="row">
            <label htmlFor="target" style={{ color: 'var(--fg-2)', fontSize: 14 }}>Target</label>
            <select id="target" className="input" style={{ width: 'auto', padding: '8px 12px' }} value={target} onChange={(e) => setTarget(e.target.value)}>
              <option value="kvm">KVM</option>
              <option value="kubevirt">KubeVirt</option>
              <option value="vmware">VMware</option>
              <option value="hyperv">Hyper-V</option>
              <option value="aws">AWS</option>
              <option value="azure">Azure</option>
              <option value="gcp">GCP</option>
            </select>
          </div>
        </div>
        {busy && <div className="bar" aria-hidden><i style={{ width: '100%', animation: 'shimmer 1.2s linear infinite', backgroundSize: '200% 100%' }} /></div>}
        {busy && <p role="status" style={{ color: 'var(--fg-2)', marginTop: 10, fontSize: 14 }}>{busy}: {progress}</p>}
        {error && <div className="err" role="alert" style={{ marginTop: 14 }}>{error}</div>}
      </div>

      <div style={{ marginTop: 28 }}>
        <div className="tabs" role="tablist">
          {(['inspect', 'doctor', 'raw'] as Tab[]).map((t) => (
            <button key={t} role="tab" aria-selected={tab === t} onClick={() => setTab(t)}>{t === 'raw' ? 'Raw result' : t[0].toUpperCase() + t.slice(1)}</button>
          ))}
        </div>

        {tab === 'inspect' && (
          <div className="card">
            {!inspect ? <p style={{ color: 'var(--fg-2)' }}>Run <b>Inspect</b> to read the operating system, packages, services and users from the disk.</p> : (
              <div className="grid">
                <div><div className="eyebrow">Operating system</div><b style={{ fontSize: 22 }}>{inspect.os}</b><p style={{ color: 'var(--fg-2)' }}>Kernel {inspect.kernel}</p></div>
                <div><div className="eyebrow">Packages</div><b style={{ fontSize: 22 }}>{inspect.packages.count}</b><p style={{ color: 'var(--fg-2)' }}>{inspect.packages.manager || 'manager unknown'}</p></div>
                <div><div className="eyebrow">Services</div><b style={{ fontSize: 22 }}>{inspect.services}</b></div>
                <div><div className="eyebrow">Users</div><b style={{ fontSize: 22 }}>{inspect.users.length}</b><p style={{ color: 'var(--fg-2)' }}>{inspect.users.slice(0, 6).join(', ')}</p></div>
                {inspect.facts.map(([k, v]) => (
                  <div key={k}><div className="eyebrow">{k}</div><b>{v}</b></div>
                ))}
              </div>
            )}
          </div>
        )}

        {tab === 'doctor' && (
          <div className="card">
            {!doctor ? <p style={{ color: 'var(--fg-2)' }}>Run <b>Doctor</b> to score how well this disk will boot on {target}.</p> : (
              <>
                <div className="row" style={{ gap: 28, marginBottom: 12 }}>
                  <div className="ring" style={{ ['--p' as string]: score ?? 0, ['--c' as string]: tone, position: 'relative' }} role="img" aria-label={`Boot score ${score ?? 'unknown'} of 100`}>
                    <div><span><b>{score ?? '—'}</b><small>of 100</small></span></div>
                  </div>
                  <div><div className="eyebrow">Verdict</div><b style={{ fontSize: 24, letterSpacing: '-0.02em' }}>{doctor.decision || 'No verdict'}</b></div>
                </div>
                {doctor.findings.length === 0 ? <p style={{ color: 'var(--fg-2)' }}>No findings.</p> : doctor.findings.map((f, i) => (
                  <div className="finding" key={i}>
                    <div className="t"><Chip tone={sevTone[f.severity]}>{f.severity}</Chip>{f.title}</div>
                    {f.detail && <p>{f.detail}</p>}
                    {f.fix && <div className="fix"><b>Fix:</b> {f.fix}</div>}
                  </div>
                ))}
              </>
            )}
          </div>
        )}

        {tab === 'raw' && (
          <div className="card">
            {raw == null ? <p style={{ color: 'var(--fg-2)' }}>Results from Passport and Migration plan appear here as JSON.</p> : <pre className="mono" style={{ margin: 0, overflow: 'auto', maxHeight: 520 }}>{JSON.stringify(raw, null, 2)}</pre>}
          </div>
        )}
      </div>

      <div className="row" style={{ marginTop: 36 }}>
        <button className="btn danger" onClick={remove}>Remove from vault</button>
      </div>
    </main>
  );
}
