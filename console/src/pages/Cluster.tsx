import { useEffect, useState } from 'react';
import { kubevirtVms, toolsBundle, toolsCoverage, type KubeVm, type ToolsBundle, type ToolsCoverage } from '../lib/api';
import { Chip, Empty, Hero, Skeleton, Stat, statusTone } from '../components/Ui';

/** The cluster pages need a Kubernetes connection; when there is none, say so plainly instead of showing an error wall. */
function NoCluster({ message }: { message: string }) {
  return (
    <div className="card">
      <Empty title="No cluster connection" body="These pages read from the cluster (KubeVirt and Kairon), so zyvor-api needs access to one.">
        <code className="mono" style={{ color: 'var(--fg-3)' }}>{message}</code>
      </Empty>
    </div>
  );
}

export function KubeVms() {
  const [rows, setRows] = useState<KubeVm[] | null>(null);
  const [err, setErr] = useState('');
  const [q, setQ] = useState('');
  useEffect(() => void kubevirtVms().then(setRows).catch((e) => setErr(e.message)), []);
  const shown = (rows || []).filter((v) => `${v.name} ${v.namespace} ${v.os_name || ''}`.toLowerCase().includes(q.toLowerCase()));
  return (
    <main className="page">
      <Hero eyebrow="Cluster" title="Every VM" accent="in the cluster." lede="Live state from the connected cluster: where each VM runs, its address, and whether its guest agent is talking." />
      {err ? <NoCluster message={err} /> : (
        <div className="card">
          {!rows ? <Skeleton rows={5} /> : rows.length === 0 ? <Empty title="No VMs" body="The cluster has no KubeVirt or Kairon VMs." /> : (
            <>
              <div className="field" style={{ maxWidth: 320 }}><input className="input" placeholder="Filter by name, namespace or OS" aria-label="Filter VMs" value={q} onChange={(e) => setQ(e.target.value)} /></div>
              <div className="table-wrap">
                <table className="table">
                  <thead><tr><th>Name</th><th>Platform</th><th>Namespace</th><th>Status</th><th>OS</th><th>Node</th><th>Address</th><th>Agent</th><th>Age</th></tr></thead>
                  <tbody>
                    {shown.map((v) => (
                      <tr key={`${v.platform}/${v.namespace}/${v.name}`}>
                        <td>{v.name}</td><td>{v.platform === 'kairon' ? 'Kairon' : 'KubeVirt'}</td><td>{v.namespace}</td>
                        <td><Chip tone={statusTone(v.status)}>{v.status}</Chip></td>
                        <td>{[v.os_name, v.os_version].filter(Boolean).join(' ') || '—'}</td>
                        <td>{v.node || '—'}</td><td className="mono">{v.ip_address || '—'}</td>
                        <td>{v.guest_agent_connected == null ? '—' : <Chip tone={v.guest_agent_connected ? 'ok' : 'warn'}>{v.guest_agent_connected ? 'connected' : 'not connected'}</Chip>}</td>
                        <td>{v.age}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </>
          )}
        </div>
      )}
    </main>
  );
}

export function VmTools() {
  const [cov, setCov] = useState<ToolsCoverage | null>(null);
  const [bundle, setBundle] = useState<ToolsBundle | null>(null);
  const [err, setErr] = useState('');
  useEffect(() => {
    toolsCoverage().then(setCov).catch((e) => setErr(e.message));
    toolsBundle().then(setBundle).catch(() => {});
  }, []);
  const links: Array<[string, string | null | undefined]> = bundle
    ? [['Agent binary', bundle.agent_binary_url], ['Linux tarball', bundle.linux_tar_url], ['Linux deb', bundle.linux_deb_url], ['Linux rpm', bundle.linux_rpm_url], ['Windows zip', bundle.windows_zip_url], ['ISO', bundle.iso_url]]
    : [];
  return (
    <main className="page">
      <Hero eyebrow="VM tools" title="Is the agent" accent="in every guest?" lede="Coverage of the GuestKit agent across your VMs, and the bundle to install it." />
      {err ? <NoCluster message={err} /> : (
        <div className="grid">
          <Stat k="VMs" v={cov?.total_vms ?? '…'} s={cov ? `${cov.installed} with the agent installed` : undefined} />
          <Stat k="Connected" v={cov?.connected ?? '…'} s={cov ? `${cov.pending} pending` : undefined} />
          <Stat k="Missing" v={cov?.missing ?? '…'} s={cov ? `${cov.outdated} outdated` : undefined} />
          <Stat k="Healthy" v={cov?.health_healthy ?? '…'} s={cov ? `${cov.health_degraded} degraded, ${cov.health_unhealthy} unhealthy` : undefined} />
        </div>
      )}
      {bundle && (
        <section className="section">
          <h2>Install bundle <span className="chip">{bundle.version}</span> <span className="chip">{bundle.channel}</span></h2>
          <div className="card">
            <div className="table-wrap">
              <table className="table">
                <tbody>
                  {links.filter(([, u]) => u).map(([k, u]) => <tr key={k}><td>{k}</td><td><a href={u!} className="mono">{u}</a></td></tr>)}
                  {bundle.linux_tar_sha256 && <tr><td>Tarball sha256</td><td className="mono">{bundle.linux_tar_sha256}</td></tr>}
                </tbody>
              </table>
            </div>
          </div>
        </section>
      )}
    </main>
  );
}
