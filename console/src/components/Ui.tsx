import type { ReactNode } from 'react';

export function Hero({ eyebrow, title, accent, lede, children }: { eyebrow: string; title: string; accent?: string; lede?: string; children?: ReactNode }) {
  return (
    <header className="hero">
      <div className="eyebrow">{eyebrow}</div>
      <h1>
        {title} {accent && <em>{accent}</em>}
      </h1>
      {lede && <p className="lede">{lede}</p>}
      {children && <div className="row" style={{ marginTop: 22 }}>{children}</div>}
    </header>
  );
}

export function Stat({ k, v, s }: { k: string; v: ReactNode; s?: string }) {
  return (
    <div className="card stat">
      <div className="k">{k}</div>
      <div className="v">{v}</div>
      {s && <div className="s">{s}</div>}
    </div>
  );
}

export function Chip({ tone, children }: { tone?: 'ok' | 'warn' | 'bad'; children: ReactNode }) {
  return (
    <span className={`chip ${tone || ''}`}>
      <i className="dot" />
      {children}
    </span>
  );
}

export function statusTone(s: string): 'ok' | 'warn' | 'bad' | undefined {
  const v = s.toLowerCase();
  if (['ready', 'online', 'ok', 'completed', 'imported', 'available', 'healthy'].includes(v)) return 'ok';
  if (['failed', 'error', 'offline', 'degraded'].includes(v)) return 'bad';
  if (['pending', 'importing', 'running', 'unknown', 'processing'].includes(v)) return 'warn';
  return undefined;
}

export function Empty({ title, body, children }: { title: string; body: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <h3>{title}</h3>
      <p>{body}</p>
      {children && <div className="row" style={{ justifyContent: 'center', marginTop: 16 }}>{children}</div>}
    </div>
  );
}

export function Skeleton({ rows = 3 }: { rows?: number }) {
  return (
    <div style={{ display: 'grid', gap: 14 }}>
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="skeleton" style={{ width: `${90 - i * 12}%` }} />
      ))}
    </div>
  );
}
