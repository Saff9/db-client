type Props = { size?: number; glow?: boolean };

export default function BrandMark({ size = 28, glow = false }: Props) {
  const id = `qf-${size}`;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 64 64"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-label="QueryForge logo"
      role="img"
      style={{ display: 'block', flexShrink: 0 }}
    >
      <defs>
        <linearGradient id={`${id}-bg`} x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse">
          <stop stopColor="#7C8CFF" />
          <stop offset="1" stopColor="#4FD1C5" />
        </linearGradient>
        <linearGradient id={`${id}-fg`} x1="18" y1="16" x2="46" y2="50" gradientUnits="userSpaceOnUse">
          <stop stopColor="#FFFFFF" />
          <stop offset="1" stopColor="#D7DEFF" />
        </linearGradient>
        {glow && (
          <filter id={`${id}-glow`} x="-20%" y="-20%" width="140%" height="150%">
            <feDropShadow dx="0" dy="4" stdDeviation="4" floodColor="#6E8BFF" floodOpacity="0.45" />
          </filter>
        )}
      </defs>
      <rect x="2" y="2" width="60" height="60" rx="18" fill={`url(#${id}-bg)`} />
      <rect x="2.5" y="2.5" width="59" height="59" rx="17.5" stroke="white" strokeOpacity="0.18" />
      <g filter={glow ? `url(#${id}-glow)` : undefined}>
        <ellipse cx="30" cy="22" rx="13" ry="5.2" stroke={`url(#${id}-fg)`} strokeWidth="2.4" />
        <path d="M17 22v9.5c0 2.9 5.8 5.2 13 5.2s13-2.3 13-5.2V22" stroke={`url(#${id}-fg)`} strokeWidth="2.4" />
        <path d="M17 31.5V41c0 2.9 5.8 5.2 13 5.2 2.8 0 5.5-.35 7.7-1" stroke={`url(#${id}-fg)`} strokeWidth="2.4" strokeLinecap="round" />
        <path d="M39.5 40.5l4 4 7-8.5" stroke="#A8FFE6" strokeWidth="2.7" strokeLinecap="round" strokeLinejoin="round" />
      </g>
    </svg>
  );
}
