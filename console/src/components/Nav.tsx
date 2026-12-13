import { useEffect, useRef, useState } from 'react';
import { Command, Menu, Moon, Sun, LogOut } from 'lucide-react';
import { NAV, groupOf } from '../lib/nav';
import { Logo } from './Logo';

function currentTheme(): 'light' | 'dark' {
  const set = document.documentElement.dataset.theme;
  if (set === 'light' || set === 'dark') return set;
  return matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

export function Nav({ page, onPalette, onSignOut, signedIn }: { page: string; onPalette: () => void; onSignOut: () => void; signedIn: boolean }) {
  const [open, setOpen] = useState<string | null>(null);
  const [mobile, setMobile] = useState(false);
  const [theme, setTheme] = useState(currentTheme);
  const ref = useRef<HTMLElement>(null);

  useEffect(() => {
    const away = (e: MouseEvent) => ref.current && !ref.current.contains(e.target as Node) && setOpen(null);
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && (setOpen(null), setMobile(false));
    document.addEventListener('mousedown', away);
    document.addEventListener('keydown', esc);
    return () => (document.removeEventListener('mousedown', away), document.removeEventListener('keydown', esc));
  }, []);

  const flip = () => {
    const next = theme === 'dark' ? 'light' : 'dark';
    document.documentElement.dataset.theme = next;
    localStorage.setItem('guestkit.theme', next);
    setTheme(next);
  };
  const active = groupOf(page)?.group;
  const close = () => (setOpen(null), setMobile(false));

  return (
    <nav className="nav" ref={ref} aria-label="Primary">
      <div className="nav-in">
        <a className="brand" href="#/" onClick={close}>
          <Logo /> GuestKit
        </a>
        <div className={`links ${mobile ? 'open' : ''}`}>
          {NAV.map((g) =>
            g.items.length === 1 ? (
              <a key={g.group} href={`#/${g.items[0].id}`} className={active === g.group ? 'is-active' : ''} onClick={close}>
                {g.group}
              </a>
            ) : (
              <div key={g.group} className="group" onMouseEnter={() => setOpen(g.group)} onMouseLeave={() => setOpen(null)}>
                <button className={active === g.group ? 'is-active' : ''} aria-expanded={open === g.group} onClick={() => setOpen(open === g.group ? null : g.group)}>
                  {g.group}
                </button>
                <div className={`mega ${open === g.group || mobile ? 'open' : ''}`}>
                  {g.items.map((i) => (
                    <a key={i.id} href={`#/${i.id}`} onClick={close}>
                      <b>{i.label}</b>
                      <small>{i.blurb}</small>
                    </a>
                  ))}
                </div>
              </div>
            ),
          )}
        </div>
        <div className="tools">
          <button className="icon-btn" onClick={onPalette} aria-label="Search and commands">
            <Command size={17} />
          </button>
          <button className="icon-btn" onClick={flip} aria-label={`Switch to ${theme === 'dark' ? 'light' : 'dark'} theme`}>
            {theme === 'dark' ? <Sun size={17} /> : <Moon size={17} />}
          </button>
          {signedIn && (
            <button className="icon-btn" onClick={onSignOut} aria-label="Sign out">
              <LogOut size={17} />
            </button>
          )}
          <button className="icon-btn burger" onClick={() => setMobile((m) => !m)} aria-label="Menu" aria-expanded={mobile}>
            <Menu size={18} />
          </button>
        </div>
      </div>
    </nav>
  );
}
