import { describe, expect, it } from 'vitest';
import { NAV, PAGES, groupOf, itemOf } from './nav';
import { parse } from './router';
import { ago, bytes } from './format';
import { compareView, diffSections, doctorView, exploreView, inspectView, item, passportView, planView, repairView } from './views';
import { normalizeAuthConfig, opPath } from './api';
import { score } from '../components/Palette';

describe('nav', () => {
  it('has unique page ids and a group for each', () => {
    expect(new Set(PAGES).size).toBe(PAGES.length);
    for (const p of PAGES) expect(groupOf(p)).toBeDefined();
    expect(itemOf('machines')?.label).toBe('Machines');
    expect(NAV.every((g) => g.items.length > 0)).toBe(true);
  });
});

describe('router', () => {
  it('splits and decodes a hash', () => {
    expect(parse('#/machines/abc%20d')).toEqual(['machines', 'abc d']);
    expect(parse('')).toEqual([]);
    expect(parse('#/import?x=1')).toEqual(['import']);
  });
});

describe('format', () => {
  it('formats sizes', () => {
    expect(bytes(0)).toBe('0 B');
    expect(bytes(1536)).toBe('1.5 KB');
    expect(bytes(5 * 1024 ** 3)).toBe('5.0 GB');
    expect(bytes(null)).toBe('—');
  });
  it('formats ages', () => {
    const now = Date.parse('2026-12-13T12:00:00Z');
    expect(ago('2026-12-13T11:59:50Z', now)).toBe('just now');
    expect(ago('2026-12-13T11:00:00Z', now)).toBe('1 h ago');
    expect(ago('2026-12-10T12:00:00Z', now)).toBe('3 d ago');
    expect(ago(null)).toBe('never');
  });
});

describe('doctorView', () => {
  it('reads blockers, warnings and failed checks, and derives a verdict', () => {
    const v = doctorView({ result: { bootability: { score: 62.4, blockers: [{ title: 'No bootloader', message: 'grub missing', remediation: 'reinstall grub' }], warnings: [{ check_id: 'fstab', message: 'stale uuid' }], checks: [{ name: 'net', passed: false, severity: 'low' }, { name: 'ok', passed: true }] } } });
    expect(v.score).toBe(62);
    expect(v.decision).toMatch(/^Stop/);
    expect(v.findings.map((f) => f.severity)).toEqual(['high', 'medium', 'low']);
    expect(v.findings[0].fix).toBe('reinstall grub');
  });
  it('never throws on nothing', () => {
    expect(doctorView(undefined)).toEqual({ score: null, decision: '', findings: [] });
  });
});

describe('inspectView', () => {
  it('summarises an inventory', () => {
    const v = inspectView({ data: { inspect: { operating_system: { product_name: 'Ubuntu', version: '24.04', arch: 'x86_64' }, packages: { count: 812, manager: 'dpkg' }, services: { count: 40 }, users: { users: [{ name: 'root' }, 'sus'] }, kernels: { current: '6.8.0' } } } });
    expect(v?.os).toBe('Ubuntu 24.04');
    expect(v?.packages).toEqual({ count: 812, manager: 'dpkg' });
    expect(v?.users).toEqual(['root', 'sus']);
    expect(v?.kernel).toBe('6.8.0');
  });
  it('returns null for a doctor payload', () => {
    expect(inspectView({ bootability: { score: 90 } })).toBeNull();
  });
});

describe('api paths and palette', () => {
  it('builds operation paths', () => {
    expect(opPath('inspect', 'x', 'kvm')).toBe('/vms/x/inspect');
    expect(opPath('doctor', 'x', 'aws')).toBe('/vms/x/doctor?target=aws&explain=true');
    expect(opPath('passport', 'x', 'kvm')).toBe('/vms/x/passport?target=kvm');
  });
  it('ranks prefix over substring over subsequence', () => {
    expect(score('mac', 'Machines')).toBe(3);
    expect(score('chi', 'Machines')).toBe(2);
    expect(score('mcs', 'Machines')).toBe(1);
    expect(score('zz', 'Machines')).toBe(0);
  });
});

describe('plan, repair, passport and explore', () => {
  it('normalises mixed change shapes', () => {
    expect(item('Regenerate initramfs')).toEqual({ title: 'Regenerate initramfs', detail: '' });
    expect(item({ title: 'Pin NIC', reason: 'eth0 is by MAC' })).toEqual({ title: 'Pin NIC', detail: 'eth0 is by MAC' });
    expect(item({ description: 'Only a description' })).toEqual({ title: 'Only a description', detail: '' });
    const v = planView({ result: { score: 67.6, target: 'kvm', required_changes: ['a', { title: 'b' }] } });
    expect(v.score).toBe(68);
    expect(v.changes.map((c) => c.title)).toEqual(['a', 'b']);
    expect(planView(null)).toEqual({ score: null, boot: null, target: '', summary: '', downtime: null, drivers: [], changes: [], operations: [] });
  });
  it('reads a repair preview and an applied repair', () => {
    const r = repairView({ data: { summary: 's', operations: [{ title: 'x' }] } }, true);
    expect(r).toEqual({ dryRun: true, summary: 's', operations: [{ title: 'x', detail: '' }] });
    expect(repairView({}, false).dryRun).toBe(false);
  });
  it('turns a passport into facts', () => {
    const p = passportView({ passport: { verdict: 'Conditional', score: 74, nested: { a: 1 }, os_name: 'Ubuntu' } });
    expect(p.verdict).toBe('Conditional');
    expect(p.facts).toContainEqual(['os name', 'Ubuntu']);
    expect(p.facts.find(([k]) => k === 'nested')).toBeUndefined();
  });
  it('sorts folders first and accepts string or object entries', () => {
    const v = exploreView({ data: { path: '/etc', entries: ['hostname', 'ssh/', { name: 'fstab', is_dir: false, size: 12 }, { name: 'apt', type: 'directory' }] } });
    expect(v.entries.map((e) => [e.name, e.dir])).toEqual([['apt', true], ['ssh', true], ['fstab', false], ['hostname', false]]);
    expect(exploreView({}).path).toBe('/');
  });
});

describe('diffSections', () => {
  it('groups changes by top-level key and skips empty sections', () => {
    const s = diffSections({ packages: { added: ['a', 'b'], removed: [] }, kernel: { changed: '1 -> 2' }, users: {}, flag: false });
    expect(s.map((x) => x.name)).toEqual(['packages', 'kernel']);
    expect(s[0].lines).toEqual(['added: a', 'added: b']);
    expect(s[1].lines).toEqual(['changed: 1 -> 2']);
    expect(diffSections(null)).toEqual([]);
  });
});

// Shapes captured from a real zyvor-api and worker (guestkit 1.3.2), trimmed.
describe('real worker payloads', () => {
  it('reads the plan score and changes from migration_score', () => {
    const v = planView({ data: { target: 'kvm', migration_score: { score: 90.0, driver_injections: ['virtio_blk'], required_changes: ['Set disk bus to virtio-blk'], estimated_downtime_minutes: 70 }, bootability: { score: 100.0, summary: '100% chance' }, fix_plan: { operations: [{ description: 'Load virtio drivers' }] } } });
    expect(v.score).toBe(90);
    expect(v.boot).toBe(100);
    expect(v.downtime).toBe(70);
    expect(v.drivers).toEqual(['virtio_blk']);
    expect(v.changes.map((c) => c.title)).toEqual(['Set disk bus to virtio-blk']);
    expect(v.operations.map((c) => c.title)).toEqual(['Load virtio drivers']);
  });
  it('unwraps the passport and reads scores, blockers and actions', () => {
    const v = passportView({ data: { passport: { target: 'kubevirt', tool_version: '1.3.2', scores: { boot: 100, migration: 99, readiness: 'ready' }, critical_blockers: [], recommended_actions: ['[MIG-L-009] Serial console missing'], image: { size_bytes: 851968 } } } });
    expect(v.verdict).toBe('ready');
    expect([v.boot, v.migration]).toEqual([100, 99]);
    expect(v.actions).toEqual(['[MIG-L-009] Serial console missing']);
    expect(v.blockers).toEqual([]);
    expect(v.facts.map((f) => f[0])).toContain('image size');
  });
});

describe('compareView', () => {
  it('reads the worker summary and lists only the OS fields that differ', () => {
    const v = compareView({ boot_score_delta: -20, before_boot_score: 100, after_boot_score: 80, before_blockers: 0, after_blockers: 1, new_warnings: 2, before_os: { distribution: 'ubuntu', version: '22.04', arch: 'x86_64' }, after_os: { distribution: 'ubuntu', version: '24.04', arch: 'x86_64' } });
    expect(v).toMatchObject({ before: 100, after: 80, delta: -20, blockers: [0, 1], newWarnings: 2 });
    expect(v?.osChanges).toEqual([['version', '22.04', '24.04']]);
  });
  it('returns null for a diff in another shape so the generic grouping is used', () => {
    expect(compareView({ packages: { added: ['a'] } })).toBeNull();
  });
});

describe('normalizeAuthConfig', () => {
  it('reads the real API field names', () => {
    const c = normalizeAuthConfig({ auth_enabled: true, oidc_enabled: true, saml_enabled: false, oidc_button_label: 'Sign in with Okta', allow_local_bypass: false });
    expect(c).toMatchObject({ auth_enabled: true, oidc: true, saml: false, oidcLabel: 'Sign in with Okta', allow_local_bypass: false });
  });
  it('treats a missing or auth-less config as open', () => {
    expect(normalizeAuthConfig(null)).toMatchObject({ auth_enabled: false, allow_local_bypass: true, oidc: false });
    expect(normalizeAuthConfig({ auth_enabled: false })).toMatchObject({ allow_local_bypass: true });
  });
});
