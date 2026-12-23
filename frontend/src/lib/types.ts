export type DriverKind = 'postgres' | 'mysql' | 'mariadb' | 'sqlite' | 'mongodb' | 'redis';

export interface ConnectionProfile {
  id: string;
  name: string;
  driver: DriverKind;
  host?: string | null;
  port?: number | null;
  username?: string | null;
  database?: string | null;
  filePath?: string | null;
  hasUri: boolean;
  ssl: boolean;
  sshEnabled: boolean;
  color?: string | null;
  readOnly: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface ConnectionForm {
  id?: string;
  name: string;
  driver: DriverKind;
  host: string;
  port: string;
  username: string;
  password: string;
  database: string;
  filePath: string;
  uri: string;
  ssl: boolean;
  color: string;
  readOnly: boolean;
}

export interface ParsedConnectionUrl {
  driver: DriverKind;
  host: string;
  port: number | null;
  username: string | null;
  password: string | null;
  database: string | null;
  ssl: boolean;
}

export interface SessionInfo {
  sessionId: string;
  connectionId: string;
  driver: DriverKind;
  connectedAt: string;
  database?: string | null;
}

export interface ColumnInfo { name: string; dataType: string; nullable?: boolean | null }
export interface QueryResult {
  columns: ColumnInfo[];
  rows: Record<string, unknown>[];
  rowsAffected?: number | null;
  executionMs: number;
  truncated: boolean;
  totalRows?: number | null;
  message?: string | null;
}

export interface SchemaInfo { name: string }
export interface TableInfo { schema?: string | null; name: string; tableType: string; rowCountEstimate?: number | null }
export interface TableColumn { name: string; dataType: string; nullable: boolean; isPrimaryKey: boolean; defaultValue?: string | null; ordinal: number }
export interface HistoryEntry {
  id: string; sessionId?: string; connectionId?: string; driver?: string;
  sql: string; success: boolean; executionMs?: number; rowCount?: number; error?: string; createdAt: string;
}

export interface TestResult { ok: boolean; message: string; latencyMs?: number; serverVersion?: string }
