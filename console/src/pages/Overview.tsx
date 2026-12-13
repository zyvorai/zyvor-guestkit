import { useEffect, useState } from 'react';
import { listVms, systemStatus, type SystemStatus, type Vm } from '../lib/api';
import { ago, bytes } from '../lib/format';
import { Chip, Empty, Hero, Skeleton, Stat, statusTone } from '../components/Ui';
import { go } from '../lib/router';

export function Overview() {
  const [st, setSt] = useState<SystemStatus | null>(null);
  const [vms, setVms] = useState<Vm[] | null>(null);
  const [err, setErr] = useState('');
  useEffect(() => {
    systemStatus().then(setSt).catch((e) => setErr(e.message));
    listVms().then(setVms).catch((e) => setErr(e.message));
  }, []);

  const worker = typeof st?.worker === 'string' ? st.worker : st?.worker?.status;
  const total = vms?.reduce((n, v) => n + (v.size_bytes || 0), 0);
  return (
    <main className="page">
      <Hero eyebrow="Overview" title="Know your disks" accent="before they boot." lede="Inspect, diagnose and plan migrations for guest disks, with the evidence in one place." />
      {err && <div className="err" role="alert">{err}</div>}
      <div className="grid">
        <Stat k="Disks in the vault" v={vms ? vms.length : '…'} s={total != null ? bytes(total) : undefined} />
        <Stat k="Last scan" v={st ? ago(st.last_scan) : '…'} s={st?.disk_count != null ? `${st.disk_count} disk(s) known` : undefined} />
        <Stat k="Cluster VMs" v={st?.cluster_vm_count ?? '…'} s={st ? `Cluster ${st.cluster ?? 'unknown'}` : undefined} />
        <Stat k="Agent" v={st?.agent ?? '…'} s={worker ? `Worker ${worker}` : undefined} />
      </div>
      <section className="section">
        <h2>Platform</h2>
        <div className="card">
          {!st ? <Skeleton /> : (
            <div className="row" style={{ gap: 14 }}>
              {(['agent', 'cluster', 'kubevirt', 'cdi'] as const).map((k) => (
                <Chip key={k} tone={statusTone(String(st[k] ?? 'unknown'))}>{k} {String(st[k] ?? 'unknown')}</Chip>
              ))}
              {st.storage && <span className="mono" style={{ color: 'var(--fg-3)' }}>{st.storage}</span>}
            </div>
          )}
        </div>
      </section>
      <section className="section">
        <h2>Recent machines</h2>
        <div className="card">
          {!vms ? <Skeleton rows={4} /> : vms.length === 0 ? (
            <Empty title="The vault is empty" body="Import a disk to inspect it, run doctor, and plan a migration.">
              <button className="btn primary" onClick={() => go('/import')}>Import a disk</button>
            </Empty>
          ) : (
            <div className="table-wrap">
              <table className="table">
                <thead><tr><th>Name</th><th>Format</th><th>Size</th><th>Added</th></tr></thead>
                <tbody>
                  {vms.slice(0, 5).map((v) => (
                    <tr key={v.id} className="link" onClick={() => go(`/machines/${v.id}`)}>
                      <td>{v.name}</td><td>{v.format}</td><td>{bytes(v.size_bytes)}</td><td>{ago(v.created_at)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </section>
    </main>
  );
}
