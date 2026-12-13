import { useMemo, useState } from 'react';
import type { Vm } from '../lib/api';
import { ago, bytes } from '../lib/format';
import { Chip, Empty, Hero, Skeleton, statusTone } from '../components/Ui';
import { go } from '../lib/router';

export function Machines({ vms, error, reload }: { vms: Vm[] | null; error: string; reload: () => void }) {
  const [q, setQ] = useState('');
  const shown = useMemo(() => (vms || []).filter((v) => `${v.name} ${v.format} ${v.status}`.toLowerCase().includes(q.toLowerCase())), [vms, q]);
  return (
    <main className="page">
      <Hero eyebrow="Machines" title="Every disk," accent="one click from the truth." lede="Pick a disk to inspect its inventory, run doctor, and see what it takes to boot elsewhere.">
        <button className="btn primary" onClick={() => go('/import')}>Import a disk</button>
        <button className="btn" onClick={reload}>Refresh</button>
      </Hero>
      {error && <div className="err" role="alert" style={{ marginBottom: 16 }}>{error}</div>}
      <div className="card">
        {!vms ? <Skeleton rows={5} /> : vms.length === 0 ? (
          <Empty title="No disks yet" body="Import a disk image from a file or a URL to get started.">
            <button className="btn primary" onClick={() => go('/import')}>Import a disk</button>
          </Empty>
        ) : (
          <>
            <div className="field" style={{ maxWidth: 320 }}>
              <input className="input" placeholder="Filter by name, format or status" aria-label="Filter machines" value={q} onChange={(e) => setQ(e.target.value)} />
            </div>
            <div className="table-wrap">
              <table className="table">
                <thead><tr><th>Name</th><th>Status</th><th>Format</th><th>Size</th><th>Added</th></tr></thead>
                <tbody>
                  {shown.map((v) => (
                    <tr key={v.id} className="link" tabIndex={0} onClick={() => go(`/machines/${v.id}`)} onKeyDown={(e) => e.key === 'Enter' && go(`/machines/${v.id}`)}>
                      <td>{v.name}</td>
                      <td><Chip tone={statusTone(v.status)}>{v.status}</Chip></td>
                      <td>{v.format}</td><td>{bytes(v.size_bytes)}</td><td>{ago(v.created_at)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {shown.length === 0 && <Empty title="No match" body={`Nothing matches “${q}”.`} />}
            </div>
          </>
        )}
      </div>
    </main>
  );
}
