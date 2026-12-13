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
