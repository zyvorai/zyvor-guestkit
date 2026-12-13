// Dev-only stand-in for zyvor-api, so `npm run dev` and the browser checks work without a cluster.
//   node dev/mock-api.mjs            (listens on :8099)
//   GUESTKIT_API=http://127.0.0.1:8099 npm run dev
import http from 'node:http';

const vms = [
  { id: '11111111-1111-4111-8111-111111111111', tenant: 'demo', name: 'ubuntu-24.04-golden', format: 'qcow2', size_bytes: 3_221_225_472, status: 'ready', created_at: new Date(Date.now() - 3600e3).toISOString() },
  { id: '22222222-2222-4222-8222-222222222222', tenant: 'demo', name: 'win2022-vmware-export', format: 'vmdk', size_bytes: 42_949_672_960, status: 'ready', created_at: new Date(Date.now() - 86400e3 * 2).toISOString() },
  { id: '33333333-3333-4333-8333-333333333333', tenant: 'demo', name: 'rhel9-legacy', format: 'raw', size_bytes: 10_737_418_240, status: 'importing', created_at: new Date(Date.now() - 600e3).toISOString() },
];
const jobs = new Map();
const ok = (res, data, code = 200) => (res.writeHead(code, { 'content-type': 'application/json' }), res.end(JSON.stringify({ success: code < 400, data })));
const results = {
  inspect: { inspect: { operating_system: { product_name: 'Ubuntu', version: '24.04', arch: 'x86_64', hostname: 'golden' }, packages: { count: 812, manager: 'dpkg' }, services: { count: 41 }, users: { users: [{ name: 'root' }, { name: 'ubuntu' }, { name: 'sus' }] }, kernels: { current: '6.8.0-45-generic' }, firewall: { status: 'ufw inactive' }, ssh: { permit_root_login: 'no' } } },
  doctor: { bootability: { score: 74, blockers: [{ title: 'virtio drivers missing', message: 'The initramfs has no virtio_blk, so the disk will not appear on KVM.', remediation: 'Rebuild the initramfs with virtio modules.' }], warnings: [{ title: 'Stale fstab UUID', message: '/data points at a UUID that is not on this disk.', remediation: 'Use nofail or fix the UUID.' }], checks: [{ name: 'Net: eth0 pinned by MAC', passed: false, severity: 'low', message: 'The NIC name will change.' }] } },
  passport: { passport: { target: 'kvm', verdict: 'conditional' } },
  plan: { target: 'kvm', score: 68, required_changes: [{ title: 'Install virtio drivers', description: 'Add virtio_blk and virtio_net to the initramfs.' }, 'Regenerate initramfs', { title: 'Pin the NIC by name', reason: 'eth0 is matched by MAC and will change.' }] },
  repairDry: { dry_run: true, summary: '2 repairs would be made to the boot path.', operations: [{ title: 'Rebuild initramfs', detail: 'update-initramfs -u -k all' }, { title: 'Add nofail to /data', detail: 'Edit /etc/fstab' }] },
  repairApply: { dry_run: false, summary: 'Repairs applied.', operations: [{ title: 'Rebuild initramfs', detail: 'done' }] },
  passport: { passport: { target: 'kvm', verdict: 'Conditional', score: 74, os: 'Ubuntu 24.04', issued: '2026-12-13', blockers: 1 } },
};
const tree = { '/': ['etc/', 'home/', 'var/', 'boot/'], '/etc': ['fstab', 'hostname', 'os-release', 'ssh/'], '/etc/ssh': ['sshd_config'], '/home': ['ubuntu/'], '/var': ['log/'], '/boot': ['vmlinuz-6.8.0', 'grub/'] };
const files = { '/etc/fstab': 'UUID=1a2b-3c4d / ext4 defaults 0 1\nUUID=dead-beef /data ext4 defaults 0 2\n', '/etc/hostname': 'golden\n', '/etc/os-release': 'NAME="Ubuntu"\nVERSION="24.04 LTS"\n' };
const readBody = (req) => new Promise((r) => { let b = ''; req.on('data', (c) => (b += c)); req.on('end', () => { try { r(JSON.parse(b || '{}')); } catch { r({}); } }); });

http.createServer(async (req, res) => {
  const u = new URL(req.url, 'http://x');
  const p = u.pathname.replace(/^\/api\/v1/, '');
  res.setHeader('access-control-allow-origin', '*');
  if (p === '/auth/config') return ok(res, { auth_enabled: process.env.MOCK_AUTH === '1', allow_local_bypass: process.env.MOCK_AUTH !== '1' });
  if (p === '/auth/local') return ok(res, { token: 'mock', user: { username: 'admin' } });
  if (p === '/vms' && req.method === 'GET') return ok(res, vms);
  if (p === '/system/status') return ok(res, { agent: 'online', cluster: 'ready', storage: '/var/lib/guestkit/vault', kubevirt: 'ready', cdi: 'unknown', last_scan: new Date(Date.now() - 1200e3).toISOString(), disk_count: vms.length, cluster_vm_count: 7, worker: 'online' });
  const op = p.match(/^\/vms\/([^/]+)\/(inspect|doctor|passport|migration-plan|repair-plan|explore|profile)$/);
  if (op && req.method === 'POST') {
    const body = await readBody(req);
    const id = String(jobs.size + 1);
    let result;
    if (op[2] === 'explore') {
      const path = (body.path || '/').replace(/\/$/, '') || '/';
      result = body.action === 'cat' ? { action: 'cat', path, content: files[path] ?? '(binary or unreadable)', truncated: false } : { action: 'ls', path, entries: (tree[path] || []).map((n) => ({ name: n.replace(/\/$/, ''), is_dir: n.endsWith('/'), size: n.endsWith('/') ? undefined : 2048 })) };
    } else if (op[2] === 'repair-plan') result = u.searchParams.get('dry_run') === 'false' ? results.repairApply : results.repairDry;
    else if (op[2] === 'profile') result = { findings: [{ severity: 'medium', title: 'World-writable /tmp', description: 'No sticky bit.', remediation: 'chmod 1777 /tmp' }] };
    else result = results[op[2] === 'migration-plan' ? 'plan' : op[2]];
    jobs.set(id, { n: 0, result });
    return ok(res, { job_id: id, operation: op[2], status: 'queued' }, 202);
  }
  const job = p.match(/^\/jobs\/(.+)$/);
  if (job && jobs.has(job[1])) {
    const j = jobs.get(job[1]);
    j.n++;
    const done = j.n >= 3;
    return ok(res, { id: job[1], status: done ? 'completed' : 'running', live_status: { status: done ? 'completed' : 'running', message: done ? '' : 'reading the disk' }, result: done ? j.result : undefined });
  }
  const del = p.match(/^\/vms\/([^/]+)$/);
  if (del && req.method === 'DELETE') return ok(res, {});
  if (p === '/vms/import-from-url' && req.method === 'POST') return ok(res, vms[0], 201);
  if (p === '/vms/import' && req.method === 'POST') return ok(res, vms[0], 201);
  res.writeHead(404, { 'content-type': 'application/json' });
  res.end(JSON.stringify({ success: false, message: `no route ${p}` }));
}).listen(8099, '127.0.0.1', () => console.log('mock zyvor-api on :8099'));
