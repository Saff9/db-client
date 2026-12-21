import type { ConnectionForm, ConnectionProfile, HistoryEntry, QueryResult, SchemaInfo, SessionInfo, TableColumn, TableInfo, TestResult } from './types';

type TauriInternals = {
  invoke?: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
};

function tauriInternals(): TauriInternals | null {
  const internals = (window as unknown as { __TAURI_INTERNALS__?: TauriInternals }).__TAURI_INTERNALS__;
  return internals || null;
}

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
let basePromise: Promise<string> | null = null;

/**
 * Browser builds use Vite's `/api` proxy. Packaged Tauri builds ask Rust for the
 * port of the embedded qf-server sidecar, then wait for its health endpoint.
 */
function apiBase(): Promise<string> {
  if (!basePromise) {
    basePromise = (async () => {
      // Self-hosted mobile builds embed the API URL at build time. Users can
      // override it in Settings without rebuilding.
      const savedBase = localStorage.getItem('qf.api.base')?.trim();
      const mobileBase = savedBase || (import.meta.env.VITE_QF_API_BASE as string | undefined)?.trim();
      if (mobileBase) return mobileBase.replace(/\/$/, '');

      const tauri = tauriInternals();
      if (!tauri?.invoke) return '/api';

      const base = await tauri.invoke<string>('qf_api_base');
      let lastError: unknown;
      for (let attempt = 0; attempt < 60; attempt++) {
        try {
          const res = await fetch(`${base}/health`, { cache: 'no-store' });
          if (res.ok) return base;
        } catch (error) {
          lastError = error;
        }
        await sleep(250);
      }
      console.error('Embedded server did not become ready', lastError);
      return base;
    })().catch((error) => {
      console.error('Could not resolve desktop API address', error);
      return tauriInternals() ? 'http://127.0.0.1:8787/api' : '/api';
    });
  }
  return basePromise;
}

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const BASE = await apiBase();
  const { headers, ...rest } = init || {};
  const isDesktop = !!tauriInternals();

  let lastNetworkError: unknown;
  for (let attempt = 0; attempt < 4; attempt++) {
    try {
      const res = await fetch(BASE + path, {
        ...rest,
        headers: { 'Content-Type': 'application/json', ...(headers as Record<string, string> || {}) },
      });
      const text = await res.text();
      let data: any = null;
      try { data = text ? JSON.parse(text) : null; } catch { data = text; }
      if (!res.ok) {
        const msg = data?.error || data?.message || `Request failed (${res.status})`;
        throw new Error(msg);
      }
      return data as T;
    } catch (error) {
      // The sidecar can still be starting when the first request is issued.
      if (!isDesktop || !(error instanceof TypeError) || attempt === 3) throw error;
      lastNetworkError = error;
      await sleep(250);
    }
  }
  throw lastNetworkError instanceof Error ? lastNetworkError : new Error('Request failed');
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
