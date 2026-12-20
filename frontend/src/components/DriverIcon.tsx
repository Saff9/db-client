import type { CSSProperties } from 'react';
import type { DriverKind } from '../lib/types';

type Props = { driver: DriverKind | string; size?: number; style?: CSSProperties; className?: string; withBg?: boolean };

/**
 * Database icons bundled locally under frontend/public/db-icons.
 * Sources requested by project owner: Flaticon (PostgreSQL, MySQL, MariaDB, SQLite, DB logo)
 * and Icons8 (MongoDB, Redis).
 */
const ICON_FILES: Record<string, { title: string; src: string; color: string }> = {
  postgres: { title: 'PostgreSQL', src: '/db-icons/postgresql.png', color: '#336791' },
  mysql: { title: 'MySQL', src: '/db-icons/mysql.png', color: '#4479A1' },
  mariadb: { title: 'MariaDB', src: '/db-icons/mariadb.png', color: '#003545' },
  sqlite: { title: 'SQLite', src: '/db-icons/sqlite.png', color: '#003B57' },
  mongodb: { title: 'MongoDB', src: '/db-icons/mongodb.png', color: '#47A248' },
  redis: { title: 'Redis', src: '/db-icons/redis.png', color: '#D82C20' },
  database: { title: 'Database', src: '/db-icons/database.png', color: '#6E8BFF' },
};

export default function DriverIcon({ driver, size = 20, style, className, withBg = false }: Props) {
  const icon = ICON_FILES[driver] || { title: String(driver), src: '/db-icons/database.png', color: '#6B7280' };
  const img = (
    <img
      src={icon.src}
      width={withBg ? Math.round(size * 0.72) : size}
      height={withBg ? Math.round(size * 0.72) : size}
      alt={icon.title}
      loading="lazy"
      decoding="async"
      draggable={false}
      style={{ display: 'block', objectFit: 'contain', flexShrink: 0, ...(withBg ? {} : style) }}
      className={withBg ? undefined : className}
    />
  );

  if (withBg) {
    return (
      <span
        className={className}
        style={{
          width: size,
          height: size,
          borderRadius: Math.max(6, size * 0.28),
          background: icon.color + '18',
          border: `1px solid ${icon.color}30`,
          display: 'inline-flex',
          alignItems: 'center',
          justifyContent: 'center',
          flexShrink: 0,
          ...style,
        }}
        aria-label={icon.title}
        role="img"
      >
        {img}
      </span>
    );
  }
  return img;
}
