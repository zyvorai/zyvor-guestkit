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
const briefed = new Set();
const history = [];
const briefing = { readiness: 'conditional', headline: 'Bootable on KVM after two fixes', summary: 'The disk boots, but virtio drivers are missing and one fstab entry is stale.', boot_score: 74, migration_score: 68, blocker_count: 1, warning_count: 2, recommended_actions: [], next_workflow: 'Preview the repair, then re-run Doctor.', insights: [{ id: 'why', question: 'Why is the score 74?', answer: 'One blocker (virtio_blk missing from the initramfs) costs 20 points; two warnings cost 6.' }, { id: 'first', question: 'What should I fix first?', answer: 'Rebuild the initramfs with virtio modules. Everything else is optional.' }] };
const ok = (res, data, code = 200) => (res.writeHead(code, { 'content-type': 'application/json' }), res.end(JSON.stringify({ success: code < 400, data })));
const results = {
  inspect: { inspect: { operating_system: { product_name: 'Ubuntu', version: '24.04', arch: 'x86_64', hostname: 'golden' }, packages: { count: 812, manager: 'dpkg' }, services: { count: 41 }, users: { users: [{ name: 'root' }, { name: 'ubuntu' }, { name: 'deploy' }] }, kernels: { current: '6.8.0-45-generic' }, firewall: { status: 'ufw inactive' }, ssh: { permit_root_login: 'no' } } },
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
  if (p === '/vms/compare' && req.method === 'POST') {
    const id = String(jobs.size + 1);
    jobs.set(id, { n: 0, result: { data: { before: u.searchParams.get('before'), after: u.searchParams.get('after'), diff: { boot_score_delta: -12, before_boot_score: 100, after_boot_score: 88, before_os: { distribution: 'ubuntu', version: '22.04', hostname: 'golden', arch: 'x86_64' }, after_os: { distribution: 'windows', version: '10.0', hostname: 'win-1', arch: 'x86_64' }, before_blockers: 0, after_blockers: 1, new_warnings: 3 } } } });
    return ok(res, { job_id: id, operation: 'guestkit.compare', status: 'pending' }, 202);
  }
  if (p === '/vms/compare/copilot' && req.method === 'POST') { await readBody(req); return ok(res, { headline: 'Prepared for KVM', summary: 'The after disk swaps VMware tools for the QEMU guest agent and moves the kernel forward.', recommendation: 'Safe to proceed; test boot once on KVM.', insights: [] }); }
  const cp = p.match(/^\/vms\/([^/]+)\/copilot\/(briefing|ask)$/);
  if (cp) {
    if (cp[2] === 'briefing') { if (briefed.has(cp[1])) return ok(res, { briefing, job_id: 'j' }); res.writeHead(400, { 'content-type': 'application/json' }); return res.end(JSON.stringify({ success: false, message: 'No copilot briefing yet: run Doctor with explain=true first' })); }
    const b = await readBody(req);
    return ok(res, { insight: { id: 'q', question: b.question, answer: `Short answer to "${b.question}": fix the virtio blocker first, then re-run Doctor.` }, briefing });
  }
  const hj = p.match(/^\/vms\/([^/]+)\/jobs$/);
  if (hj && req.method === 'GET') return ok(res, history.filter((h) => h.vm === hj[1]).reverse());
  if (p === '/kubevirt/vms') return ok(res, [{ platform: 'kairon', name: 'fresh-1', namespace: 'default', status: 'Running', node: 'node-a', ip_address: '10.0.2.15', os_name: 'ubuntu', os_version: '24.04', is_windows: false, age: '4d' }, { platform: 'kubevirt', name: 'web-1', namespace: 'prod', status: 'Running', node: 'node-a', ip_address: '10.0.0.12', guest_agent_connected: true, os_name: 'Ubuntu', os_version: '24.04', is_windows: false, age: '12d' }, { name: 'sql-1', namespace: 'prod', status: 'Running', node: 'node-b', ip_address: '10.0.0.40', guest_agent_connected: false, os_name: 'Windows Server', os_version: '2022', is_windows: true, age: '3d' }, { name: 'batch-7', namespace: 'dev', status: 'Stopped', is_windows: false, age: '40d' }]);
  if (p === '/vmtools/coverage') return ok(res, { total_vms: 3, installed: 2, connected: 1, pending: 1, missing: 1, outdated: 0, windows_virtio_win: 1, health_healthy: 1, health_degraded: 1, health_unhealthy: 0 });
  if (p === '/vmtools/bundle') return ok(res, { version: '1.3.2', channel: 'stable', agent_binary_url: 'https://github.com/zyvorai/zyvor-guestkit/releases/latest/download/guestkitd', iso_url: 'https://github.com/zyvorai/zyvor-guestkit/releases/latest/download/zyvor-vm-tools.iso', linux_tar_url: null, linux_tar_sha256: 'd69395a3e6f5c6e51d5eb9984ddeb41abb0fd9b9ec3baeca9a0cababd791bdae' });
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
    if (op[2] === 'doctor') briefed.add(op[1]);
    history.push({ vm: op[1], id, operation: op[2], status: 'completed', submitted_at: new Date().toISOString(), completed_at: new Date(Date.now() + 4000).toISOString() });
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
