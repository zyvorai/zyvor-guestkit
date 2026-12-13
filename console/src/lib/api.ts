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
  allow_local_bypass: boolean;
  oidc?: boolean;
  saml?: boolean;
}

export async function authConfig(): Promise<AuthConfig> {
  try {
    const res = await fetch(`${BASE}/auth/config`);
    if (!res.ok) return { auth_enabled: false, allow_local_bypass: true };
    const body = await res.json();
    return body.data || { auth_enabled: false, allow_local_bypass: true };
  } catch {
    return { auth_enabled: false, allow_local_bypass: true };
  }
}

export async function localLogin(username?: string, password?: string): Promise<void> {
  const body = username ? JSON.stringify({ username, password }) : undefined;
  const res = await fetch(`${BASE}/auth/local`, {
    method: 'POST',
    headers: headers(body ? { 'Content-Type': 'application/json' } : {}),
    body,
  });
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
      onTick?.({ status, message: job.live_status?.message });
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
