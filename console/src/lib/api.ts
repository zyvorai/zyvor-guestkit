// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

// GuestKit API client for zyvor-api (/api/v1). Every reply is { success, data }.
// Long operations (inspect, doctor, passport, migration plan) are jobs: POST returns a
// job id, then GET /jobs/:id until it completes.

const BASE = (typeof window !== 'undefined' && (window as unknown as { ZYVOR_API_URL?: string }).ZYVOR_API_URL) || '/api/v1';
const TOKEN_KEY = 'guestkit.authToken';
const USER_KEY = 'guestkit.authUser';

export class AuthRequired extends Error {
  constructor() {
    super('Sign in to continue');
  }
}

export const token = {
  get: () => localStorage.getItem(TOKEN_KEY) || '',
  set: (t: string) => (t ? localStorage.setItem(TOKEN_KEY, t) : localStorage.removeItem(TOKEN_KEY)),
  clear: () => {
    localStorage.removeItem(TOKEN_KEY);
    localStorage.removeItem(USER_KEY);
  },
};

export function savedUser(): string {
  try {
    const u = JSON.parse(localStorage.getItem(USER_KEY) || 'null');
    return u?.username || u?.name || u?.email || '';
  } catch {
    return '';
  }
}

function headers(extra: Record<string, string> = {}): Record<string, string> {
  const h = { ...extra };
  const t = token.get();
  if (t) h.Authorization = `Bearer ${t}`;
  return h;
}

export async function api<T = unknown>(path: string, init: RequestInit = {}): Promise<T> {
  const res = await fetch(`${BASE}${path}`, { ...init, headers: headers((init.headers as Record<string, string>) || {}) });
  const body = await res.json().catch(() => ({}));
  if (res.status === 401) {
    token.clear();
    throw new AuthRequired();
  }
  if (!res.ok) throw new Error(body.message || body.error || body.detail || `${res.status} ${res.statusText}`);
  return ((body as { data?: T }).data ?? body) as T;
}

export interface AuthConfig {
  auth_enabled: boolean;
  /** The credential-free local operator sign-in. Off by default once auth is enabled. */
  allow_local_bypass: boolean;
  oidc: boolean;
  saml: boolean;
  oidcLabel: string;
  samlLabel: string;
}

/** Normalise `/auth/config` (the API sends `oidc_enabled`, `saml_enabled` and button labels). */
export function normalizeAuthConfig(d: Record<string, unknown> | null | undefined): AuthConfig {
  const x = d || {};
  const auth = x.auth_enabled === true;
  return {
    auth_enabled: auth,
    allow_local_bypass: x.allow_local_bypass === true || !auth,
    oidc: x.oidc_enabled === true || x.oidc === true,
    saml: x.saml_enabled === true || x.saml === true,
    oidcLabel: typeof x.oidc_button_label === 'string' && x.oidc_button_label ? x.oidc_button_label : 'Sign in with SSO',
    samlLabel: typeof x.saml_button_label === 'string' && x.saml_button_label ? x.saml_button_label : 'Sign in with SAML',
  };
}

export async function authConfig(): Promise<AuthConfig> {
  try {
    const res = await fetch(`${BASE}/auth/config`);
    if (!res.ok) return normalizeAuthConfig(null);
    return normalizeAuthConfig((await res.json()).data);
  } catch {
    return normalizeAuthConfig(null);
  }
}

/** The local operator sign-in. The API takes no credentials: it issues an operator token when the bypass is allowed. */
export async function localLogin(): Promise<void> {
  const res = await fetch(`${BASE}/auth/local`, { method: 'POST', headers: headers({}) });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.message || 'Sign-in failed');
  if (data.data?.token) token.set(data.data.token);
  if (data.data?.user) localStorage.setItem(USER_KEY, JSON.stringify(data.data.user));
}

export interface Vm {
  id: string;
  tenant?: string;
  name: string;
  format: string;
  size_bytes: number;
  status: string;
  created_at: string;
  checksum?: string | null;
}

export interface SystemStatus {
  agent?: string;
  cluster?: string;
  storage?: string;
  kubevirt?: string;
  cdi?: string;
  last_scan?: string | null;
  disk_count?: number;
  cluster_vm_count?: number;
  worker?: string | { status?: string };
  [k: string]: unknown;
}

export const listVms = () => api<Vm[]>('/vms');
export const systemStatus = () => api<SystemStatus>('/system/status');
export const health = () => api<unknown>('/health');
export const deleteVm = (id: string) => api<unknown>(`/vms/${id}`, { method: 'DELETE' });

export async function importFromUrl(url: string): Promise<Vm> {
  return api<Vm>('/vms/import-from-url', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ url }),
  });
}

export function importFile(file: File, onProgress: (pct: number) => void): Promise<Vm> {
  return new Promise((resolve, reject) => {
    const form = new FormData();
    form.append('file', file);
    const xhr = new XMLHttpRequest();
    xhr.open('POST', `${BASE}/vms/import`);
    const t = token.get();
    if (t) xhr.setRequestHeader('Authorization', `Bearer ${t}`);
    xhr.upload.onprogress = (e) => e.lengthComputable && onProgress(Math.round((e.loaded / e.total) * 100));
    xhr.onload = () => {
      let body: { data?: Vm; message?: string } = {};
      try {
        body = JSON.parse(xhr.responseText);
      } catch {
        /* keep empty */
      }
      if (xhr.status === 401) {
        token.clear();
        reject(new AuthRequired());
      } else if (xhr.status >= 200 && xhr.status < 300 && body.data) resolve(body.data);
      else reject(new Error(body.message || `Import failed (${xhr.status})`));
    };
    xhr.onerror = () => reject(new Error('Network error during import'));
    xhr.send(form);
  });
}

export type Op = 'inspect' | 'doctor' | 'passport' | 'plan';

export function opPath(op: Op, id: string, target: string): string {
  const q = (o: Record<string, string>) => new URLSearchParams(o).toString();
  switch (op) {
    case 'inspect':
      return `/vms/${id}/inspect`;
    case 'doctor':
      return `/vms/${id}/doctor?${q({ target, explain: 'true' })}`;
    case 'passport':
      return `/vms/${id}/passport?${q({ target })}`;
    case 'plan':
      return `/vms/${id}/migration-plan?${q({ target, explain: 'true' })}`;
  }
}

export interface JobTick {
  status: string;
  message?: string;
  /** Seconds since the job was submitted. */
  waited?: number;
}

export const repairPath = (id: string, dryRun: boolean) => `/vms/${id}/repair-plan?${new URLSearchParams({ dry_run: String(dryRun), fix: 'boot' })}`;
export const profilePath = (id: string) => `/vms/${id}/profile`;
export const explorePath = (id: string) => `/vms/${id}/explore`;

/** POST a job, then poll /jobs/:id until it completes. Resolves with the job's result. */
export async function runJob(path: string, onTick?: (t: JobTick) => void, body?: unknown): Promise<unknown> {
  const label = path.split('?')[0].split('/').pop() || 'job';
  const started = await api<{ job_id?: string; id?: string }>(path, {
    method: 'POST',
    headers: body === undefined ? {} : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const jobId = started.job_id || started.id;
  if (!jobId) throw new Error(`The server did not return a job for ${label}`);
  const t0 = Date.now();
  let failures = 0;
  for (;;) {
    if (Date.now() - t0 > 5 * 60_000) throw new Error(`${label} timed out after 5 minutes`);
    try {
      const job = await api<{ status?: string; result?: unknown; live_status?: { status?: string; message?: string; error?: string; result?: unknown } }>(`/jobs/${jobId}`);
      failures = 0;
      const status = job.live_status?.status || job.status || 'pending';
      onTick?.({ status, message: job.live_status?.message, waited: Math.round((Date.now() - t0) / 1000) });
      if (status === 'completed') return job.result ?? job.live_status?.result ?? job;
      if (status === 'failed') throw new JobFailed(job.live_status?.error || `${label} failed`);
    } catch (e) {
      if (e instanceof AuthRequired || e instanceof JobFailed || ++failures >= 5) throw e;
    }
    await new Promise((r) => setTimeout(r, 1500));
  }
}

class JobFailed extends Error {}

/** Start one of the named operations and resolve with its result. */
export const runOp = (op: Op, id: string, target: string, onTick?: (t: JobTick) => void) => runJob(opPath(op, id, target), onTick);

// ---- Copilot, history, compare, cluster -------------------------------------------------------

export interface Insight {
  id: string;
  question: string;
  answer: string;
}
export interface Briefing {
  readiness: string;
  headline: string;
  summary: string;
  boot_score: number;
  migration_score?: number | null;
  blocker_count: number;
  warning_count: number;
  recommended_actions: unknown[];
  insights: Insight[];
  next_workflow: string;
}
export const getBriefing = (id: string) => api<{ briefing: Briefing; job_id?: string }>(`/vms/${id}/copilot/briefing`);
export const askCopilot = (id: string, question: string) =>
  api<{ insight: Insight; briefing?: Briefing }>(`/vms/${id}/copilot/ask`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ question }) });

export interface JobRow {
  id: string;
  operation: string;
  status: string;
  submitted_at: string;
  completed_at?: string | null;
}
export const vmJobs = (id: string) => api<JobRow[]>(`/vms/${id}/jobs`);

export const PROFILES = ['security', 'compliance', 'hardening', 'migration'] as const;

/** Compare is a worker job (the API cannot read disks itself): the job result is `{ data: { before, after, diff } }`. */
export async function compareVms(before: string, after: string, onTick?: (t: JobTick) => void): Promise<{ diff: unknown }> {
  const r = (await runJob(`/vms/compare?${new URLSearchParams({ before, after })}`, onTick)) as { data?: { diff?: unknown }; diff?: unknown } | null;
  return { diff: r?.data?.diff ?? r?.diff ?? r };
}
export interface CompareSummary {
  headline: string;
  summary: string;
  recommendation: string;
  insights: Insight[];
}
export const compareCopilot = (before_name: string, after_name: string, diff: unknown) =>
  api<CompareSummary>('/vms/compare/copilot', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ before_name, after_name, diff }) });

export interface KubeVm {
  /** `kubevirt` or `kairon`; older servers do not send it. */
  platform?: string;
  name: string;
  namespace: string;
  status: string;
  node?: string | null;
  ip_address?: string | null;
  guest_agent_connected?: boolean | null;
  os_name?: string | null;
  os_version?: string | null;
  is_windows: boolean;
  age: string;
  tools_version?: string | null;
}
export const kubevirtVms = () => api<KubeVm[]>('/kubevirt/vms');

export interface ToolsCoverage {
  total_vms: number;
  installed: number;
  connected: number;
  pending: number;
  missing: number;
  outdated: number;
  windows_virtio_win: number;
  health_healthy: number;
  health_degraded: number;
  health_unhealthy: number;
}
export interface ToolsBundle {
  version: string;
  channel: string;
  agent_binary_url: string;
  iso_url?: string | null;
  linux_tar_url?: string | null;
  linux_deb_url?: string | null;
  linux_rpm_url?: string | null;
  windows_zip_url?: string | null;
  linux_tar_sha256?: string | null;
}
export const toolsCoverage = () => api<ToolsCoverage>('/vmtools/coverage');
export const toolsBundle = () => api<ToolsBundle>('/vmtools/bundle');
