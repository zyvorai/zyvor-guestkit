import { useState } from 'react';
import { ChevronLeft } from 'lucide-react';
import { profilePath, repairPath, runJob, runOp, deleteVm, type Op, type Vm } from '../lib/api';
import { doctorView, inspectView, passportView, planView, profileView, repairView, type DoctorView, type Finding, type InspectView, type PassportView, type PlanView, type RepairView } from '../lib/views';
import { bytes } from '../lib/format';
import { Chip, Hero, statusTone } from '../components/Ui';
import { useToast } from '../components/Toast';
import { go } from '../lib/router';
import { AskTab, DoctorTab, FilesTab, Hint, HistoryTab, InspectTab, PassportTab, PlanTab, ProfilesTab, RepairTab } from './machineTabs';

const TABS = [
  ['inspect', 'Inspect'],
  ['doctor', 'Doctor'],
  ['plan', 'Plan'],
  ['repair', 'Repair'],
  ['passport', 'Passport'],
  ['profiles', 'Profiles'],
  ['files', 'Files'],
  ['ask', 'Ask'],
  ['history', 'History'],
  ['raw', 'Raw'],
] as const;
type Tab = (typeof TABS)[number][0];

export function Machine({ vm, onChanged }: { vm: Vm | undefined; onChanged: () => void }) {
  const notify = useToast();
  const [tab, setTab] = useState<Tab>('inspect');
  const [target, setTarget] = useState('kvm');
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState('');
  const [error, setError] = useState('');
  const [inspect, setInspect] = useState<InspectView | null>(null);
  const [doctor, setDoctor] = useState<DoctorView | null>(null);
  const [plan, setPlan] = useState<PlanView | null>(null);
  const [repair, setRepair] = useState<RepairView | null>(null);
  const [passport, setPassport] = useState<PassportView | null>(null);
  const [profiles, setProfiles] = useState<Finding[] | null>(null);
  const [runs, setRuns] = useState(0);
  const [raw, setRaw] = useState<{ label: string; data: unknown } | null>(null);

  if (!vm) {
    return (
      <main className="page">
        <Hero eyebrow="Machine" title="That disk is not here." lede="It may have been removed, or the list has not loaded yet.">
          <button className="btn primary" onClick={() => go('/machines')}>Back to machines</button>
        </Hero>
      </main>
    );
  }

  const exec = async (label: string, job: () => Promise<unknown>, apply: (r: unknown) => Tab) => {
    setBusy(label);
    setError('');
    setProgress('Starting…');
    try {
      const result = await job();
      setRaw({ label, data: result });
      setRuns((n) => n + 1);
      setTab(apply(result));
      notify(`${label} finished`);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
      setProgress('');
    }
  };
  const tick = (t: { status: string; message?: string; waited?: number }) =>
    setProgress(
      t.status === 'pending' && (t.waited ?? 0) >= 10
        ? `still pending after ${t.waited}s. No worker has picked this job up; check that guestkit-worker is running.`
        : `${t.status}${t.message ? `: ${t.message}` : ''}`,
    );

  const run = (op: Op) =>
    exec(op === 'plan' ? 'Migration plan' : op[0].toUpperCase() + op.slice(1), () => runOp(op, vm.id, target, tick), (r): Tab => {
      if (op === 'inspect') {
        const v = inspectView(r);
        setInspect(v);
        if (!v) setError('Inspect finished but returned no inventory.');
        return 'inspect';
      }
      if (op === 'doctor') return (setDoctor(doctorView(r)), 'doctor');
      if (op === 'plan') return (setPlan(planView(r)), 'plan');
      return (setPassport(passportView(r)), 'passport');
    });

  const preview = () => exec('Repair preview', () => runJob(repairPath(vm.id, true), tick), (r) => (setRepair(repairView(r, true)), 'repair'));
  const runProfiles = (list: string[]) => exec('Profiles', () => runJob(profilePath(vm.id), tick, { profiles: list }), (r) => (setProfiles(profileView(r).findings), 'profiles'));
  const apply = () => {
    if (!confirm(`Apply the previewed repairs to ${vm.name}? This writes to the disk and cannot be undone.`)) return;
    void exec('Repair', () => runJob(repairPath(vm.id, false), tick), (r) => (setRepair(repairView(r, false)), 'repair'));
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

  const working = busy !== null;
  return (
    <main className="page">
      <a className="crumb" href="#/machines"><ChevronLeft size={15} /> Machines</a>
      <Hero eyebrow={`${vm.format} · ${bytes(vm.size_bytes)}`} title={vm.name}>
        <Chip tone={statusTone(vm.status)}>{vm.status}</Chip>
      </Hero>

      <div className="card">
        <div className="row" style={{ justifyContent: 'space-between' }}>
          <div className="row">
            <button className="btn primary" disabled={working} onClick={() => run('inspect')}>Inspect</button>
            <button className="btn primary" disabled={working} onClick={() => run('doctor')}>Doctor</button>
            <button className="btn" disabled={working} onClick={() => run('plan')}>Migration plan</button>
            <button className="btn" disabled={working} onClick={() => run('passport')}>Passport</button>
          </div>
          <div className="row">
            <label htmlFor="target" style={{ color: 'var(--fg-2)', fontSize: 14 }}>Target</label>
            <select id="target" className="input" style={{ width: 'auto', padding: '8px 12px' }} value={target} onChange={(e) => setTarget(e.target.value)}>
              {[['kvm', 'KVM'], ['kubevirt', 'KubeVirt'], ['vmware', 'VMware'], ['hyperv', 'Hyper-V'], ['aws', 'AWS'], ['azure', 'Azure'], ['gcp', 'GCP']].map(([v, l]) => <option key={v} value={v}>{l}</option>)}
            </select>
          </div>
        </div>
        {working && <div className="bar" aria-hidden><i style={{ width: '100%', animation: 'shimmer 1.2s linear infinite', backgroundSize: '200% 100%' }} /></div>}
        {working && <p role="status" style={{ color: 'var(--fg-2)', marginTop: 10, fontSize: 14 }}>{busy}: {progress}</p>}
        {error && <div className="err" role="alert" style={{ marginTop: 14 }}>{error}</div>}
      </div>

      <div style={{ marginTop: 28 }}>
        <div className="tabs" role="tablist" style={{ maxWidth: '100%', overflowX: 'auto' }}>
          {TABS.map(([id, label]) => (
            <button key={id} role="tab" aria-selected={tab === id} onClick={() => setTab(id)}>{label}</button>
          ))}
        </div>
        <div className="card">
          {tab === 'inspect' && <InspectTab v={inspect} />}
          {tab === 'doctor' && <DoctorTab v={doctor} target={target} />}
          {tab === 'plan' && <PlanTab v={plan} target={target} />}
          {tab === 'repair' && <RepairTab v={repair} busy={working} onPreview={preview} onApply={apply} />}
          {tab === 'passport' && <PassportTab v={passport} target={target} />}
          {tab === 'profiles' && <ProfilesTab v={profiles} busy={working} onRun={runProfiles} />}
          {tab === 'ask' && <AskTab vmId={vm.id} hasRun={doctor != null} />}
          {tab === 'history' && <HistoryTab vmId={vm.id} refresh={runs} />}
          <div hidden={tab !== 'files'}><FilesTab vmId={vm.id} active={tab === 'files'} /></div>
          {tab === 'raw' && (raw == null ? <Hint>The raw JSON of the last result appears here.</Hint> : (
            <>
              <div className="eyebrow">{raw.label}</div>
              <pre className="mono preview">{JSON.stringify(raw.data, null, 2)}</pre>
            </>
          ))}
        </div>
      </div>

      <div className="row" style={{ marginTop: 36 }}>
        <button className="btn danger" onClick={remove}>Remove from vault</button>
      </div>
    </main>
  );
}
