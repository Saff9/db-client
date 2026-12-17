import type { ConnectionForm, ConnectionProfile, HistoryEntry, QueryResult, SchemaInfo, SessionInfo, TableColumn, TableInfo, TestResult } from './types';

const BASE = '/api';

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(BASE + path, {
    headers: { 'Content-Type': 'application/json', ...(init?.headers || {}) },
    ...init,
  });
  const text = await res.text();
  let data: any = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = text; }
  if (!res.ok) {
    const msg = data?.error || data?.message || `Request failed (${res.status})`;
    throw new Error(msg);
  }
  return data as T;
}

export type DriverMeta = {
  id: string;
  name: string;
  defaultPort?: number | null;
  isSql: boolean;
  supportsSchemas: boolean;
  supportsSsl: boolean;
  queryLanguage: 'sql' | 'json' | 'commands';
};

export const api = {
  health: () => req<{ok:boolean; name:string; version:string}>('/health'),
  workspace: () => req<{dataDir:string; appVersion:string}>('/workspace'),
  drivers: () => req<{drivers: DriverMeta[]}>('/drivers'),
  listConnections: () => req<ConnectionProfile[]>('/connections'),
  upsertConnection: (payload: any) => req<ConnectionProfile>('/connections', { method: 'POST', body: JSON.stringify(payload) }),
  updateConnection: (id: string, payload: any) => req<ConnectionProfile>(`/connections/${id}`, { method: 'PUT', body: JSON.stringify(payload) }),
  duplicateConnection: (id: string) => req<ConnectionProfile>(`/connections/${id}/duplicate`, { method: 'POST' }),
  deleteConnection: (id: string) => req<{ok:boolean}>(`/connections/${id}/delete`, { method: 'POST' }),
  testConnection: (payload: any) => req<TestResult>('/connections/test', { method: 'POST', body: JSON.stringify(payload) }),
  connect: (connectionId: string) => req<SessionInfo>('/connect', { method: 'POST', body: JSON.stringify({ connectionId }) }),
  disconnect: (sessionId: string) => req<{ok:boolean}>('/disconnect', { method: 'POST', body: JSON.stringify({ sessionId }) }),
  sessions: () => req<SessionInfo[]>('/sessions'),
  query: (sessionId: string, sql: string, limit = 500) => req<QueryResult>('/query', { method: 'POST', body: JSON.stringify({ sessionId, sql, limit, offset: 0 }) }),
  schemas: (sessionId: string) => req<SchemaInfo[]>('/schemas', { method: 'POST', body: JSON.stringify({ sessionId }) }),
  tables: (sessionId: string, schema?: string) => req<TableInfo[]>('/tables', { method: 'POST', body: JSON.stringify({ sessionId, schema }) }),
  describe: (sessionId: string, table: string, schema?: string) => req<TableColumn[]>('/describe', { method: 'POST', body: JSON.stringify({ sessionId, table, schema }) }),
  previewTable: (sessionId: string, table: string, schema?: string, limit = 200, offset = 0, filter?: string, orderBy?: string, orderDir?: string) =>
    req<QueryResult>('/preview', { method: 'POST', body: JSON.stringify({ sessionId, table, schema, limit, offset, filter, orderBy, orderDir }) }),
  history: (limit = 200) => req<HistoryEntry[]>(`/history?limit=${limit}`),
  clearHistory: () => req<{ok:boolean}>('/history/clear', { method: 'POST' }),
  exportQuery: (sessionId: string, sql: string, format: 'csv'|'json'|'sql') => req<{format:string; fileName:string; content:string}>('/export', { method: 'POST', body: JSON.stringify({ sessionId, sql, format }) }),
  importData: (payload: {sessionId:string; table:string; schema?:string; format:string; content:string; truncateFirst?:boolean}) => req<{ok:boolean; inserted:number}>('/import', { method: 'POST', body: JSON.stringify(payload) }),
};

export function formToPayload(f: ConnectionForm) {
  return {
    id: f.id || undefined,
    name: f.name.trim(),
    driver: f.driver,
    host: f.host || undefined,
    port: f.port ? Number(f.port) : undefined,
    username: f.username || undefined,
    password: f.password || undefined,
    database: f.database || undefined,
    filePath: f.filePath || undefined,
    uri: f.uri || undefined,
    ssl: f.ssl,
    color: f.color || undefined,
    readOnly: f.readOnly,
  };
}

export function defaultPort(driver: string): string {
  switch (driver) {
    case 'postgres': return '5432';
    case 'mysql':
    case 'mariadb': return '3306';
    case 'mongodb': return '27017';
    case 'redis': return '6379';
    default: return '';
  }
}

export function driverLabel(d: string): string {
  const map: Record<string,string> = { postgres:'PostgreSQL', mysql:'MySQL', mariadb:'MariaDB', sqlite:'SQLite', mongodb:'MongoDB', redis:'Redis' };
  return map[d] || d;
}

export function driverColor(d: string): string {
  const map: Record<string,string> = { postgres:'#4F8BFF', mysql:'#F59E42', mariadb:'#C0765A', sqlite:'#5BC4A8', mongodb:'#59B36A', redis:'#E05A5A' };
  return map[d] || '#7c7c8a';
}
