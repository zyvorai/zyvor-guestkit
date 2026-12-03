// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

/** GuestKit API client — wires Apple shell to zyvor-api /api/v1 */

const API_BASE = window.ZYVOR_API_URL || '/api/v1';
const AUTH_TOKEN_KEY = 'guestkit.authToken';
const AUTH_USER_KEY = 'guestkit.authUser';

function getAuthToken() {
  return localStorage.getItem(AUTH_TOKEN_KEY) || '';
}
function setAuthToken(token) {
  if (token) localStorage.setItem(AUTH_TOKEN_KEY, token);
  else localStorage.removeItem(AUTH_TOKEN_KEY);
}
function clearAuth() {
  localStorage.removeItem(AUTH_TOKEN_KEY);
  localStorage.removeItem(AUTH_USER_KEY);
}
function authHeaders(extra = {}) {
  const h = { ...extra };
  const t = getAuthToken();
  if (t) h.Authorization = `Bearer ${t}`;
  return h;
}

async function api(path, options = {}) {
  const headers = authHeaders(options.headers || {});
  const res = await fetch(`${API_BASE}${path}`, { ...options, headers });
  const data = await res.json().catch(() => ({}));
  if (res.status === 401) {
    clearAuth();
    throw new Error('Authentication required');
  }
  if (!res.ok) throw new Error(data.message || data.error || data.detail || res.statusText);
  return data;
}

async function fetchAuthConfig() {
  try {
    const res = await fetch(`${API_BASE}/auth/config`);
    if (!res.ok) return { auth_enabled: false, allow_local_bypass: true };
    const data = await res.json();
    return data.data || { auth_enabled: false, allow_local_bypass: true };
  } catch {
    return { auth_enabled: false, allow_local_bypass: true };
  }
}

async function localLogin(username, password) {
  const body = username
    ? JSON.stringify({ username, password })
    : undefined;
  const res = await fetch(`${API_BASE}/auth/local`, {
    method: 'POST',
    headers: authHeaders(body ? { 'Content-Type': 'application/json' } : {}),
    body,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.message || 'Local login failed');
  if (data.data?.token) setAuthToken(data.data.token);
  if (data.data?.user) localStorage.setItem(AUTH_USER_KEY, JSON.stringify(data.data.user));
  return data.data;
}

async function checkHealth() {
  const res = await fetch(`${API_BASE}/health`, { headers: authHeaders() });
  if (!res.ok) throw new Error(`health ${res.status}`);
  return res.json().catch(() => ({ ok: true }));
}

async function listVms() {
  const data = await api('/vms');
  return data.data || [];
}

async function importVm(file, onProgress) {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    const form = new FormData();
    form.append('file', file);
    xhr.upload.addEventListener('progress', (e) => {
      if (e.lengthComputable && onProgress) onProgress(Math.round((e.loaded / e.total) * 100));
    });
    xhr.addEventListener('load', () => {
      let data = {};
      try { data = JSON.parse(xhr.responseText); } catch { /* */ }
      if (xhr.status >= 200 && xhr.status < 300) resolve(data.data || data);
      else reject(new Error(data.message || data.error || xhr.statusText));
    });
    xhr.addEventListener('error', () => reject(new Error('Upload failed')));
    xhr.open('POST', `${API_BASE}/vms/import`);
    const token = getAuthToken();
    if (token) xhr.setRequestHeader('Authorization', `Bearer ${token}`);
    xhr.send(form);
  });
}

async function importFromUrl(url) {
  const data = await api('/vms/import-from-url', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ url }),
  });
  return data.data;
}

function pollJob(jobId, { intervalMs = 2000, timeoutMs = 300000, onTick } = {}) {
  const started = Date.now();
  let failures = 0;
  return new Promise((resolve, reject) => {
    const tick = async () => {
      try {
        if (Date.now() - started > timeoutMs) {
          reject(new Error('Job timed out'));
          return;
        }
        const data = await api(`/jobs/${jobId}`);
        failures = 0;
        const live = data?.data?.live_status || {};
        const status = live.status || data?.data?.status || 'pending';
        if (onTick) onTick({ status, live, data });
        if (status === 'completed') {
          resolve({ ok: true, data: data.data, result: data.data?.result || live.result });
          return;
        }
        if (status === 'failed') {
          const err = live.error || data?.data?.result?.error?.message || 'Job failed';
          reject(new Error(err));
          return;
        }
      } catch (e) {
        failures += 1;
        if (e.message === 'Authentication required' || failures >= 5) {
          reject(e);
          return;
        }
      }
      setTimeout(tick, intervalMs);
    };
    tick();
  });
}

async function enqueueAndPoll(path, action, opts) {
  const method = opts?.method || 'POST';
  const headers = opts?.body ? { 'Content-Type': 'application/json' } : {};
  const data = await api(path, {
    method,
    headers,
    body: opts?.body ? JSON.stringify(opts.body) : undefined,
  });
  const jobId = data.data?.job_id || data.data?.id;
  if (!jobId) throw new Error(`No job id from ${action}`);
  return pollJob(jobId, opts);
}

function doctorPath(vmId, target, explain = true) {
  const q = new URLSearchParams({ target: target || 'kvm', explain: String(!!explain) });
  return `/vms/${vmId}/doctor?${q}`;
}
function planPath(vmId, target) {
  const q = new URLSearchParams({ target: target || 'kvm', explain: 'true' });
  return `/vms/${vmId}/migration-plan?${q}`;
}
function passportPath(vmId, target) {
  const q = new URLSearchParams({ target: target || 'kvm' });
  return `/vms/${vmId}/passport?${q}`;
}
function provisionPath(vmId, apply = false) {
  return `/vms/${vmId}/provision?apply=${apply ? 'true' : 'false'}`;
}
function repairPath(vmId, dryRun = true) {
  const q = new URLSearchParams({ dry_run: String(!!dryRun), fix: 'boot' });
  return `/vms/${vmId}/repair-plan?${q}`;
}
function profilePath(vmId) {
  return `/vms/${vmId}/profile`;
}
function explorePath(vmId) {
  return `/vms/${vmId}/explore`;
}

function unwrapJobData(result) {
  if (!result) return {};
  if (result.data && typeof result.data === 'object') return result.data;
  if (result.result?.data && typeof result.result.data === 'object') return result.result.data;
  if (result.result && typeof result.result === 'object') return result.result;
  return result;
}

function extractDoctorView(result) {
  const payload =
    result?.data?.bootability ? result.data :
    result?.result?.data?.bootability ? result.result.data :
    result?.result?.bootability ? result.result :
    result?.bootability ? result :
    result?.result || result || {};
  const boot = payload.bootability || payload.boot_report || {};
  const score = Number(boot.score ?? payload.score ?? payload.boot_score);
  const warnings = boot.warnings || [];
  const blockers = boot.blockers || [];
  const checks = boot.checks || [];
  const findings = payload.findings || [
    ...blockers.map((b) => ({
      severity: 'high',
      title: b.title || b.check_id || 'Blocker',
      detail: b.message || '',
      fix: b.remediation || '',
    })),
    ...warnings.map((w) => ({
      severity: 'medium',
      title: w.title || w.check_id || 'Warning',
      detail: w.message || '',
      fix: w.remediation || '',
    })),
    ...checks.filter((c) => c.passed === false).map((c) => ({
      severity: (c.severity || 'medium').toLowerCase(),
      title: c.name || c.id || 'Check',
      detail: c.message || '',
      fix: c.remediation || '',
    })),
  ];
  const normalized = (Array.isArray(findings) ? findings : []).map((f) => ({
    severity: f.severity || f.level || 'info',
    title: f.title || f.id || f.check || 'Finding',
    detail: f.detail || f.message || f.evidence || f.summary || '',
    fix: f.fix || f.recommendation || f.remediation || '',
  }));
  let decision = payload.decision || payload.verdict || boot.verdict || '';
  if (!decision && !Number.isNaN(score)) {
    decision = score >= 90 ? 'SAFE — ready to cut over' : score >= 70 ? 'REVIEW — fix blockers first' : 'STOP — do not power on';
  }
  return {
    score: Number.isNaN(score) ? null : Math.round(score),
    decision,
    findings: normalized,
    raw: payload,
  };
}

function extractInspectView(result) {
  const root = unwrapJobData(result);
  const inspect = root.inspect || root;
  if (!inspect || typeof inspect !== 'object') return null;
  if (!inspect.operating_system && !inspect.packages && !inspect.network && !inspect.source) {
    // Might be a doctor payload mistaken for inspect
    if (inspect.bootability || inspect.score != null) return null;
  }
  const os = inspect.operating_system || {};
  const packages = inspect.packages || {};
  const services = inspect.services || {};
  const users = inspect.users || {};
  const network = inspect.network || {};
  const storage = inspect.storage || {};
  const kernels = inspect.kernels || {};
  const security = inspect.security || {};
  const pkgSample = packages.sample || packages.packages || [];
  const svcSample = services.sample || services.enabled_services || [];
  const unitSample = (inspect.systemd_units && inspect.systemd_units.sample) || [];
  const userList = Array.isArray(users)
    ? users
    : (users.users || users.accounts || users.sample || []);
  return {
    os,
    packages: {
      count: packages.count ?? (Array.isArray(pkgSample) ? pkgSample.length : 0),
      manager: packages.manager || '',
      sample: Array.isArray(pkgSample) ? pkgSample : [],
    },
    services: {
      count: services.count ?? (Array.isArray(svcSample) ? svcSample.length : 0),
      sample: Array.isArray(svcSample) ? svcSample : [],
      units: Array.isArray(unitSample) ? unitSample : [],
    },
    users: Array.isArray(userList) ? userList : [],
    network,
    storage,
    kernels,
    kernel_modules: inspect.kernel_modules || {},
    security,
    firewall: inspect.firewall || {},
    ssh: inspect.ssh || {},
    mountpoints: inspect.mountpoints || {},
    raw: inspect,
  };
}

function extractPlanView(result) {
  const data = unwrapJobData(result);
  const changes =
    data.required_changes ||
    data.changes ||
    data.migration?.required_changes ||
    data.plan?.required_changes ||
    [];
  const ops =
    data.operations ||
    data.fix_plan?.operations ||
    data.plan?.operations ||
    data.ops ||
    [];
  const score = data.score ?? data.migration_score ?? data.migration?.score;
  return {
    score: score != null ? Number(score) : null,
    target: data.target || '',
    changes: Array.isArray(changes) ? changes : [],
    operations: Array.isArray(ops) ? ops : [],
    raw: data,
  };
}

function extractRepairView(result) {
  const data = unwrapJobData(result);
  const ops =
    data.operations ||
    data.plan?.operations ||
    data.fix_plan?.operations ||
    data.steps ||
    [];
  return {
    dry_run: data.dry_run !== false,
    operations: Array.isArray(ops) ? ops : [],
    summary: data.summary || data.message || '',
    raw: data,
  };
}

function extractProfileView(result) {
  const data = unwrapJobData(result);
  const findings = data.findings || data.issues || [];
  const normalized = (Array.isArray(findings) ? findings : []).map((f) => ({
    severity: String(f.severity || f.level || 'info').toLowerCase(),
    title: f.title || f.item || 'Finding',
    detail: f.description || f.detail || f.message || '',
    fix: f.remediation || f.fix || '',
    profile: (f.references && f.references[0]) || f.profile || data.profile_name || '',
  }));
  return {
    findings: normalized,
    profiles: data.profiles || [],
    summary: data.summary || {},
    raw: data,
  };
}

function extractExploreView(result) {
  const data = unwrapJobData(result);
  return {
    action: data.action || 'ls',
    path: data.path || '/',
    entries: Array.isArray(data.entries) ? data.entries : [],
    content: data.content || '',
    truncated: !!data.truncated,
    size: data.size,
    exists: data.exists,
    is_dir: data.is_dir,
    is_file: data.is_file,
    raw: data,
  };
}

function downloadJson(filename, obj) {
  const blob = new Blob([JSON.stringify(obj, null, 2)], { type: 'application/json' });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  URL.revokeObjectURL(a.href);
}

function downloadText(filename, text, mime = 'text/plain') {
  const blob = new Blob([String(text ?? '')], { type: mime });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  URL.revokeObjectURL(a.href);
}

window.GuestKitAPI = {
  API_BASE,
  getAuthToken,
  setAuthToken,
  clearAuth,
  authHeaders,
  api,
  fetchAuthConfig,
  localLogin,
  checkHealth,
  listVms,
  importVm,
  importFromUrl,
  pollJob,
  enqueueAndPoll,
  doctorPath,
  planPath,
  passportPath,
  provisionPath,
  repairPath,
  profilePath,
  explorePath,
  unwrapJobData,
  extractDoctorView,
  extractInspectView,
  extractPlanView,
  extractRepairView,
  extractProfileView,
  extractExploreView,
  downloadJson,
  downloadText,
};
