import { useEffect, useState } from 'react';

/** Hash routing: "#/machines/abc" -> ["machines", "abc"]. No server config needed behind any proxy. */
export function parse(hash: string): string[] {
  return hash.replace(/^#\/?/, '').split('?')[0].split('/').filter(Boolean).map(decodeURIComponent);
}

export function useRoute(): string[] {
  const [segs, setSegs] = useState(() => parse(window.location.hash));
  useEffect(() => {
    const on = () => setSegs(parse(window.location.hash));
    window.addEventListener('hashchange', on);
    return () => window.removeEventListener('hashchange', on);
  }, []);
  return segs;
}

export const go = (path: string) => {
  window.location.hash = path;
};
