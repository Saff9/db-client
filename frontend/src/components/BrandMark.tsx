type Props = { size?: number; glow?: boolean };

export default function BrandMark({ size = 28, glow = false }: Props) {
  return (
    <img
      src="/db-icons/database.png"
      width={size}
      height={size}
      alt="QueryForge logo"
      draggable={false}
      style={{
        display: 'block',
        flexShrink: 0,
        borderRadius: Math.max(6, size * 0.24),
        filter: glow ? 'drop-shadow(0 6px 14px rgba(110, 139, 255, 0.35))' : undefined,
      }}
    />
  );
}
