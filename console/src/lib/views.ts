// Turn the loosely-shaped job results into something a page can render. Every field is optional on
// the wire, so each extractor tolerates missing parts and never throws.

type Obj = Record<string, any>; // eslint-disable-line @typescript-eslint/no-explicit-any

export interface Finding {
  severity: 'high' | 'medium' | 'low' | 'info';
  title: string;
  detail: string;
  fix: string;
}
export interface DoctorView {
  score: number | null;
  decision: string;
  findings: Finding[];
}

function sev(s: unknown): Finding['severity'] {
  const v = String(s || 'info').toLowerCase();
  if (['critical', 'high', 'blocker', 'error'].includes(v)) return 'high';
  if (['medium', 'warning', 'warn'].includes(v)) return 'medium';
  if (['low'].includes(v)) return 'low';
  return 'info';
}

export function doctorView(result: unknown): DoctorView {
  const r = (result || {}) as Obj;
  const payload: Obj = r.data?.bootability ? r.data : r.result?.data?.bootability ? r.result.data : r.result?.bootability ? r.result : r.bootability ? r : r.result || r;
  const boot: Obj = payload.bootability || payload.boot_report || {};
  const rawScore = Number(boot.score ?? payload.score ?? payload.boot_score);
  const score = Number.isFinite(rawScore) ? Math.round(rawScore) : null;
  const listed: Obj[] | undefined = Array.isArray(payload.findings) ? payload.findings : undefined;
  const from = (xs: Obj[] | undefined, s: Finding['severity']): Finding[] =>
    (xs || []).map((x) => ({ severity: s, title: x.title || x.check_id || x.name || 'Finding', detail: x.message || '', fix: x.remediation || '' }));
  const findings: Finding[] = listed
    ? listed.map((f) => ({ severity: sev(f.severity || f.level), title: f.title || f.id || f.check || 'Finding', detail: f.detail || f.message || f.evidence || f.summary || '', fix: f.fix || f.recommendation || f.remediation || '' }))
    : [
        ...from(boot.blockers, 'high'),
        ...from(boot.warnings, 'medium'),
        ...(boot.checks || []).filter((c: Obj) => c.passed === false).map((c: Obj) => ({ severity: sev(c.severity || 'medium'), title: c.name || c.id || 'Check', detail: c.message || '', fix: c.remediation || '' })),
      ];
  let decision: string = payload.decision || payload.verdict || boot.verdict || '';
  if (!decision && score != null) decision = score >= 90 ? 'Safe to cut over' : score >= 70 ? 'Review: fix the blockers first' : 'Stop: do not power on';
  return { score, decision, findings };
}

export interface InspectView {
  os: string;
  kernel: string;
  packages: { count: number; manager: string };
  services: number;
  users: string[];
  facts: Array<[string, string]>;
}

export function inspectView(result: unknown): InspectView | null {
  const r = (result || {}) as Obj;
  const root: Obj = r.data && typeof r.data === 'object' ? r.data : r.result?.data && typeof r.result.data === 'object' ? r.result.data : r.result && typeof r.result === 'object' ? r.result : r;
  const i: Obj = root.inspect || root;
  if (!i || typeof i !== 'object') return null;
  if (!i.operating_system && !i.packages && !i.network && !i.source) return null;
  const os: Obj = i.operating_system || {};
  const pk: Obj = i.packages || {};
  const sv: Obj = i.services || {};
  const us: any = i.users || {}; // eslint-disable-line @typescript-eslint/no-explicit-any
  const list: any[] = Array.isArray(us) ? us : us.users || us.accounts || us.sample || []; // eslint-disable-line @typescript-eslint/no-explicit-any
  const kernels: Obj = i.kernels || {};
  const name = [os.product_name || os.name || os.distro, os.version || os.major_version].filter(Boolean).join(' ');
  const facts: Array<[string, string]> = [];
  if (os.arch || os.architecture) facts.push(['Architecture', String(os.arch || os.architecture)]);
  if (os.hostname) facts.push(['Hostname', String(os.hostname)]);
  if (i.firewall?.status || i.firewall?.enabled != null) facts.push(['Firewall', String(i.firewall.status ?? (i.firewall.enabled ? 'enabled' : 'disabled'))]);
  if (i.ssh?.permit_root_login != null) facts.push(['SSH root login', String(i.ssh.permit_root_login)]);
  return {
    os: name || 'Unknown',
    kernel: String(kernels.current || kernels.default || (Array.isArray(kernels.installed) ? kernels.installed[0] : '') || '—'),
    packages: { count: Number(pk.count ?? (pk.sample || pk.packages || []).length ?? 0), manager: String(pk.manager || '') },
    services: Number(sv.count ?? (sv.sample || sv.enabled_services || []).length ?? 0),
    users: list.map((u) => (typeof u === 'string' ? u : u.name || u.username || '')).filter(Boolean),
    facts,
  };
}

// ---- Plan, repair, passport, profile and explore -------------------------------------------------

export interface Item {
  title: string;
  detail: string;
}

/** A change or step may arrive as a string or as an object with any of several field names. */
export function item(x: unknown): Item {
  if (typeof x === 'string') return { title: x, detail: '' };
  const o = (x || {}) as Obj;
  const title = o.title || o.name || o.action || o.operation || o.description || o.message || o.id;
  const detail = o.detail || o.reason || (title === o.description ? '' : o.description) || (title === o.message ? '' : o.message) || '';
  return { title: String(title ?? JSON.stringify(x)), detail: String(detail) };
}

const root = (result: unknown): Obj => {
  const r = (result || {}) as Obj;
  return r.data && typeof r.data === 'object' ? r.data : r.result?.data && typeof r.result.data === 'object' ? r.result.data : r.result && typeof r.result === 'object' ? r.result : r;
};
const arr = (...xs: unknown[]): unknown[] => (xs.find((x) => Array.isArray(x) && x.length) as unknown[]) || [];

export interface PlanView {
  score: number | null;
  target: string;
  changes: Item[];
  operations: Item[];
}
export function planView(result: unknown): PlanView {
  const d = root(result);
  const score = Number(d.score ?? d.migration_score ?? d.migration?.score);
  return {
    score: Number.isFinite(score) ? Math.round(score) : null,
    target: String(d.target || ''),
    changes: arr(d.required_changes, d.changes, d.migration?.required_changes, d.plan?.required_changes).map(item),
    operations: arr(d.operations, d.fix_plan?.operations, d.plan?.operations, d.ops).map(item),
  };
}

export interface RepairView {
  dryRun: boolean;
  summary: string;
  operations: Item[];
}
export function repairView(result: unknown, dryRun: boolean): RepairView {
  const d = root(result);
  return { dryRun, summary: String(d.summary || d.message || ''), operations: arr(d.operations, d.plan?.operations, d.fix_plan?.operations, d.steps).map(item) };
}

export interface PassportView {
  verdict: string;
  facts: Array<[string, string]>;
}
export function passportView(result: unknown): PassportView {
  const d = root(result);
  const p: Obj = d.passport && typeof d.passport === 'object' ? d.passport : d;
  const facts: Array<[string, string]> = Object.entries(p)
    .filter(([, v]) => ['string', 'number', 'boolean'].includes(typeof v) && v !== '')
    .map(([k, v]) => [k.replace(/_/g, ' '), String(v)]);
  return { verdict: String(p.verdict || p.status || p.decision || ''), facts };
}

export interface ProfileView {
  findings: Finding[];
}
export function profileView(result: unknown): ProfileView {
  const d = root(result);
  return {
    findings: arr(d.findings, d.issues).map((f) => {
      const o = f as Obj;
      return { severity: sev(o.severity || o.level), title: o.title || o.item || 'Finding', detail: o.description || o.detail || o.message || '', fix: o.remediation || o.fix || '' };
    }),
  };
}

export interface Entry {
  name: string;
  dir: boolean;
  size?: number;
}
export interface ExploreView {
  path: string;
  entries: Entry[];
  content: string;
  truncated: boolean;
}
export function exploreView(result: unknown): ExploreView {
  const d = root(result);
  const entries: Entry[] = (Array.isArray(d.entries) ? d.entries : []).map((e: unknown) => {
    if (typeof e === 'string') return { name: e.replace(/\/$/, ''), dir: e.endsWith('/') };
    const o = e as Obj;
    return { name: String(o.name || o.path || ''), dir: !!(o.is_dir ?? o.dir ?? (o.type === 'dir' || o.type === 'directory')), size: o.size != null ? Number(o.size) : undefined };
  });
  entries.sort((a, b) => Number(b.dir) - Number(a.dir) || a.name.localeCompare(b.name));
  return { path: String(d.path || '/'), entries, content: String(d.content || ''), truncated: !!d.truncated };
}

/** The diff of two disks is free-form JSON: group it by its top-level keys and count the leaves that changed. */
export interface DiffSection {
  name: string;
  lines: string[];
}
export function diffSections(diff: unknown): DiffSection[] {
  const d = (diff || {}) as Obj;
  const out: DiffSection[] = [];
  for (const [name, val] of Object.entries(d)) {
    const lines: string[] = [];
    const walk = (x: unknown, path: string) => {
      if (x == null) return;
      if (Array.isArray(x)) {
        x.forEach((e) => (typeof e === 'object' && e ? walk(e, path) : lines.push(`${path ? path + ': ' : ''}${String(e)}`)));
      } else if (typeof x === 'object') {
        for (const [k, y] of Object.entries(x as Obj)) walk(y, path ? `${path} / ${k}` : k);
      } else if (x !== '' && x !== false) lines.push(`${path}: ${String(x)}`);
    };
    walk(val, '');
    if (lines.length) out.push({ name: name.replace(/_/g, ' '), lines: lines.slice(0, 200) });
  }
  return out;
}
