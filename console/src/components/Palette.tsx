import { useEffect, useMemo, useRef, useState } from 'react';
import { NAV } from '../lib/nav';
import { go } from '../lib/router';
import type { Vm } from '../lib/api';

interface Cmd {
  id: string;
  label: string;
  hint: string;
  run: () => void;
}

export function score(q: string, text: string): number {
  const t = text.toLowerCase();
  const s = q.toLowerCase().trim();
  if (!s) return 1;
  if (t.startsWith(s)) return 3;
  if (t.includes(s)) return 2;
  let i = 0;
  for (const c of t) if (c === s[i]) i++;
  return i === s.length ? 1 : 0;
}

export function Palette({ open, onClose, vms, onTheme, onSignOut }: { open: boolean; onClose: () => void; vms: Vm[]; onTheme: () => void; onSignOut: () => void }) {
  const [q, setQ] = useState('');
  const [sel, setSel] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  const all = useMemo<Cmd[]>(
    () => [
      ...NAV.flatMap((g) => g.items.map((i) => ({ id: `p-${i.id}`, label: `Go to ${i.label}`, hint: g.group, run: () => go(`/${i.id}`) }))),
      ...vms.map((v) => ({ id: `v-${v.id}`, label: v.name, hint: 'Machine', run: () => go(`/machines/${v.id}`) })),
      { id: 'theme', label: 'Toggle light or dark theme', hint: 'Appearance', run: onTheme },
      { id: 'out', label: 'Sign out', hint: 'Session', run: onSignOut },
    ],
    [vms, onTheme, onSignOut],
  );
  const shown = useMemo(() => all.map((c) => ({ c, s: score(q, c.label) })).filter((x) => x.s > 0).sort((a, b) => b.s - a.s).slice(0, 40).map((x) => x.c), [all, q]);

  useEffect(() => {
    if (open) {
      setQ('');
      setSel(0);
      setTimeout(() => input.current?.focus(), 0);
    }
  }, [open]);
  useEffect(() => setSel(0), [q]);
  if (!open) return null;

  const run = (c?: Cmd) => {
    if (!c) return;
    onClose();
    c.run();
  };
  return (
    <div className="scrim" onMouseDown={onClose}>
      <div className="palette" role="dialog" aria-label="Command palette" onMouseDown={(e) => e.stopPropagation()}>
        <input
          ref={input}
          value={q}
          placeholder="Search machines, pages and actions"
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown') (e.preventDefault(), setSel((s) => Math.min(s + 1, shown.length - 1)));
            else if (e.key === 'ArrowUp') (e.preventDefault(), setSel((s) => Math.max(s - 1, 0)));
            else if (e.key === 'Enter') run(shown[sel]);
            else if (e.key === 'Escape') onClose();
          }}
        />
        {shown.length ? (
          <ul role="listbox">
            {shown.map((c, i) => (
              <li key={c.id} role="option" aria-selected={i === sel} onMouseEnter={() => setSel(i)} onClick={() => run(c)}>
                <span>{c.label}</span>
                <small>{c.hint}</small>
              </li>
            ))}
          </ul>
        ) : (
          <div className="none">Nothing matches “{q}”.</div>
        )}
      </div>
    </div>
  );
}
