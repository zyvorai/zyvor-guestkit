/** The GuestKit mark: a lens over a guest disk, on an indigo-to-blue tile. Same artwork as public/favicon.svg. */
export function Logo({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 64 64" role="img" aria-label="GuestKit">
      <defs>
        <linearGradient id="gk-g" x1="6" y1="4" x2="58" y2="60" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#5e5ce6" />
          <stop offset="1" stopColor="#0a84ff" />
        </linearGradient>
        <linearGradient id="gk-s" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#fff" stopOpacity=".28" />
          <stop offset="1" stopColor="#fff" stopOpacity="0" />
        </linearGradient>
      </defs>
      <rect width="64" height="64" rx="15" fill="url(#gk-g)" />
      <rect width="64" height="32" rx="15" fill="url(#gk-s)" />
      <circle cx="30" cy="30" r="13" fill="none" stroke="#fff" strokeWidth="5" />
      <path d="M40 40l11 11" stroke="#fff" strokeWidth="5.5" strokeLinecap="round" />
      <circle cx="30" cy="30" r="4.2" fill="#fff" />
    </svg>
  );
}
