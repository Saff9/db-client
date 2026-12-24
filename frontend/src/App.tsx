import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react';
const Editor = lazy(() => import('@monaco-editor/react'));

import {
  Database, Plus, Play, Table2, Search, X, Settings, History, Terminal,
  ChevronRight, ChevronDown, Plug, Trash2, RefreshCw, Copy, Download,
  Upload, Moon, Sun, Command, Server, KeyRound, PanelLeft, FileJson,
  FileSpreadsheet, FileCode2, Eye, Edit3, Save, AlertCircle, CheckCircle2,
  Clock, Rows3, FolderTree, Cable, Keyboard, ArrowUp, ArrowDown, Braces, ArrowUpDown
} from 'lucide-react';
import { api, defaultPort, driverColor, driverLabel, formToPayload, parseConnectionUrl } from './lib/api';
import type { ConnectionForm, ConnectionProfile, HistoryEntry, ParsedConnectionUrl, QueryResult, SchemaInfo, SessionInfo, TableColumn, TableInfo } from './lib/types';
import BrandMark from './components/BrandMark';
import DriverIcon from './components/DriverIcon';

type Tab = { id: string; title: string; sql: string; result: QueryResult | null; error: string | null; running: boolean; connectionId?: string; kind: 'query' | 'table'; tableRef?: { schema?: string; table: string } };

const DRIVER_OPTIONS = [
  { value: 'postgres', label: 'PostgreSQL' },
  { value: 'mysql', label: 'MySQL' },
  { value: 'mariadb', label: 'MariaDB' },
  { value: 'sqlite', label: 'SQLite' },
  { value: 'mongodb', label: 'MongoDB' },
  { value: 'redis', label: 'Redis' },
] as const;

function uid() { return Math.random().toString(36).slice(2, 10); }

function emptyForm(): ConnectionForm {
  return { name: '', driver: 'postgres', host: '127.0.0.1', port: '5432', username: '', password: '', database: '', filePath: '', uri: '', ssl: false, color: '', readOnly: false };
}

function defaultSqlForDriver(driver?: string, database?: string | null): string {
  switch (driver) {
    case 'mongodb': return JSON.stringify({ db: database || 'test', collection: 'users', op: 'find', filter: {}, limit: 50 }, null, 2);
    case 'redis': return 'PING';
    case 'sqlite': return "SELECT name, type FROM sqlite_master WHERE type='table' ORDER BY name;";
    default: return 'SELECT 1 AS hello;';
  }
}

function fmtTime(iso?: string) {
  if (!iso) return '';
  try { const d = new Date(iso); return d.toLocaleString(); } catch { return iso; }
}

function cellDisplay(v: unknown): { text: string; cls: string; isNull: boolean } {
  if (v === null || v === undefined) return { text: 'NULL', cls: 'null-val', isNull: true };
  if (typeof v === 'boolean') return { text: v ? 'true' : 'false', cls: 'cell-bool', isNull: false };
  if (typeof v === 'number') return { text: String(v), cls: 'cell-num', isNull: false };
  if (typeof v === 'object') return { text: JSON.stringify(v), cls: '', isNull: false };
  return { text: String(v), cls: '', isNull: false };
}

function downloadText(filename: string, content: string, mime = 'text/plain') {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url; a.download = filename; a.click();
  URL.revokeObjectURL(url);
}

export default function App() {
  type ThemeName = 'dark' | 'light' | 'vercel' | 'linear' | 'midnight' | 'nord' | 'graphite';
  const THEMES: { value: ThemeName; label: string; note: string }[] = [
    { value: 'dark', label: 'Dark', note: 'Default' },
    { value: 'light', label: 'Light', note: 'Clean' },
    { value: 'vercel', label: 'Vercel', note: 'Pure black' },
    { value: 'linear', label: 'Linear', note: 'Slate violet' },
    { value: 'midnight', label: 'Midnight', note: 'Blue black' },
    { value: 'nord', label: 'Nord', note: 'Cool arctic' },
    { value: 'graphite', label: 'Graphite', note: 'Warm neutral' },
  ];
  const [theme, setTheme] = useState<ThemeName>(() => (localStorage.getItem('qf.theme') as ThemeName) || 'dark');
  const [editorFontSize, setEditorFontSize] = useState<number>(() => Number(localStorage.getItem('qf.editor.fontSize') || 13));
  const [editorMinimap, setEditorMinimap] = useState<boolean>(() => localStorage.getItem('qf.editor.minimap') === '1');
  const [editorWordWrap, setEditorWordWrap] = useState<boolean>(() => localStorage.getItem('qf.editor.wordWrap') !== '0');
  const [connections, setConnections] = useState<ConnectionProfile[]>([]);
  const [sessions, setSessions] = useState<Record<string, SessionInfo>>({}); // connectionId -> session
  const [activeConnId, setActiveConnId] = useState<string | null>(null);
  const [schemas, setSchemas] = useState<SchemaInfo[]>([]);
  const [tables, setTables] = useState<TableInfo[]>([]);
  const [selectedSchema, setSelectedSchema] = useState<string | null>(null);
  const [schemaOpen, setSchemaOpen] = useState<Record<string, boolean>>({});
  const [sidebarTab, setSidebarTab] = useState<'db' | 'history'>('db');
  const [sidebarWidth, setSidebarWidth] = useState<number>(() => {
    const n = Number(localStorage.getItem('qf.sidebar.width') || 280);
    return Number.isFinite(n) ? Math.min(520, Math.max(220, n)) : 280;
  });
  const [editorRatio, setEditorRatio] = useState<number>(() => {
    const n = Number(localStorage.getItem('qf.editor.ratio') || 42);
    return Number.isFinite(n) ? Math.min(75, Math.max(20, n)) : 42;
  });
  const [bottomPanel, setBottomPanel] = useState<'results' | 'output'>('results');
  const [outputLog, setOutputLog] = useState<{ id: string; ts: string; level: 'info' | 'error' | 'success'; text: string }[]>([]);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string | null>(null);
  const [showConnModal, setShowConnModal] = useState(false);
  const [editingConn, setEditingConn] = useState<ConnectionForm | null>(null);
  const [testResult, setTestResult] = useState<{ok:boolean; message:string} | null>(null);
  const [testing, setTesting] = useState(false);
  const [savingConn, setSavingConn] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [paletteQuery, setPaletteQuery] = useState('');
  const [statusMsg, setStatusMsg] = useState('Ready');
  const [backendError, setBackendError] = useState('');
  const [workspaceDir, setWorkspaceDir] = useState('');
  const [appVersion, setAppVersion] = useState('');
  const [tableFilter, setTableFilter] = useState('');
  const [connSearch, setConnSearch] = useState('');
  const [resultFilter, setResultFilter] = useState('');
  const [loadingSchema, setLoadingSchema] = useState(false);
  const workspaceRef = useRef<HTMLDivElement | null>(null);
  const contentSplitRef = useRef<HTMLDivElement | null>(null);
  const [showImport, setShowImport] = useState(false);
  const [importTable, setImportTable] = useState('');
  const [importSchema, setImportSchema] = useState('');
  const [importFormat, setImportFormat] = useState<'csv'|'json'>('csv');
  const [importContent, setImportContent] = useState('');
  const [importing, setImporting] = useState(false);
  const [rightPanel, setRightPanel] = useState<'results' | 'structure'>('results');
  const [tableColumns, setTableColumns] = useState<TableColumn[]>([]);
  const [loadingColumns, setLoadingColumns] = useState(false);
  const [toasts, setToasts] = useState<{ id: string; message: string; kind: 'info' | 'success' | 'error' }[]>([]);
  const [showShortcuts, setShowShortcuts] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [apiBaseOverride, setApiBaseOverride] = useState<string>(() => localStorage.getItem('qf.api.base') || '');
  const [historySearch, setHistorySearch] = useState('');
  const [sort, setSort] = useState<{ column: string; dir: 'asc' | 'desc' } | null>(null);
  const [resultsView, setResultsView] = useState<'grid' | 'json'>('grid');
  const [sidebarOpen, setSidebarOpen] = useState(() => typeof window === 'undefined' || window.innerWidth > 860);
  const [rowLimit, setRowLimit] = useState(500);

  const activeConn = connections.find(c => c.id === activeConnId) || null;
  const activeSession = activeConnId ? sessions[activeConnId] : undefined;
  const activeTab = tabs.find(t => t.id === activeTabId) || null;

  const setStatus = useCallback((message: string) => {
    setStatusMsg(message);
    if (!message || message === 'Ready' || message === 'Connecting...' || message === 'Connected') return;
    const kind: 'info' | 'success' | 'error' = /error|failed|cannot|invalid/i.test(message)
      ? 'error'
      : /completed|exported|imported|saved|disconnected|deleted|duplicated|copied/i.test(message)
        ? 'success'
        : 'info';
    const id = uid();
    setToasts(prev => [...prev.slice(-2), { id, message, kind }]);
    window.setTimeout(() => setToasts(prev => prev.filter(t => t.id !== id)), 3600);
  }, []);

  useEffect(() => { document.documentElement.setAttribute('data-theme', theme); localStorage.setItem('qf.theme', theme); }, [theme]);
  useEffect(() => { localStorage.setItem('qf.editor.fontSize', String(editorFontSize)); }, [editorFontSize]);
  useEffect(() => { localStorage.setItem('qf.editor.minimap', editorMinimap ? '1' : '0'); }, [editorMinimap]);
  useEffect(() => { localStorage.setItem('qf.editor.wordWrap', editorWordWrap ? '1' : '0'); }, [editorWordWrap]);
  useEffect(() => { localStorage.setItem('qf.sidebar.width', String(Math.round(sidebarWidth))); }, [sidebarWidth]);
  useEffect(() => { localStorage.setItem('qf.editor.ratio', String(Math.round(editorRatio))); }, [editorRatio]);
  useEffect(() => { setSort(null); setResultFilter(''); setResultsView('grid'); }, [activeTabId]);

  const loadConnections = useCallback(async () => {
    try {
      const list = await api.listConnections();
      setConnections(list);
    } catch (e: any) { setStatus(`Error: ${e.message}`); }
  }, []);

  const duplicateConnection = useCallback(async (conn: ConnectionProfile) => {
    try {
      const copy = await api.duplicateConnection(conn.id);
      await loadConnections();
      setStatus(`Duplicated "${conn.name}"`);
      setActiveConnId(copy.id);
    } catch (e: any) {
      setStatus(`Duplicate failed: ${e.message}`);
    }
  }, [loadConnections]);

  const loadHistory = useCallback(async () => {
    try { setHistory(await api.history(200)); } catch { /* ignore */ }
  }, []);

  useEffect(() => {
    let alive = true;
    api.health()
      .then(() => { if (alive) setBackendError(''); })
      .catch((e: any) => { if (alive) setBackendError(e?.message || String(e)); });
    return () => { alive = false; };
  }, []);

  useEffect(() => { loadConnections(); loadHistory(); api.workspace().then(w => { setWorkspaceDir(w.dataDir); setAppVersion(w.appVersion || ''); }).catch(()=>{}); }, [loadConnections, loadHistory]);

  // restore sessions on load
  useEffect(() => {
    (async () => {
      try {
        const s = await api.sessions();
        const map: Record<string, SessionInfo> = {};
        for (const sess of s) map[sess.connectionId] = sess;
        setSessions(map);
      } catch {}
    })();
  }, []);

  const ensureSession = useCallback(async (connId: string): Promise<SessionInfo> => {
    const existing = sessions[connId];
    if (existing) return existing;
    const s = await api.connect(connId);
    setSessions(prev => ({ ...prev, [connId]: s }));
    return s;
  }, [sessions]);

  const loadSchemaTree = useCallback(async (connId: string) => {
    setLoadingSchema(true);
    try {
      const sess = await ensureSession(connId);
      const sch = await api.schemas(sess.sessionId);
      setSchemas(sch);
      const preferredDb = (connections.find(c => c.id === connId)?.database || '').trim();
      const defaultSchema =
        (preferredDb && sch.find(s => s.name === preferredDb)?.name) ||
        sch.find(s => s.name === 'public')?.name ||
        sch.find(s => !['admin','local','config'].includes(s.name))?.name ||
        sch[0]?.name || null;
      setSelectedSchema(defaultSchema);
      if (defaultSchema) {
        setSchemaOpen(o => ({ ...o, [defaultSchema]: true }));
        const t = await api.tables(sess.sessionId, defaultSchema);
        setTables(t);
      } else {
        setTables([]);
      }
    } catch (e: any) {
      setStatus(`Schema load error: ${e.message}`);
      setSchemas([]); setTables([]);
    } finally { setLoadingSchema(false); }
  }, [ensureSession, connections]);

  const selectConnection = useCallback(async (connId: string) => {
    setActiveConnId(connId);
    setStatus('Connecting...');
    if (window.innerWidth <= 860) setSidebarOpen(false);
    try {
      await ensureSession(connId);
      setStatus('Connected');
      await loadSchemaTree(connId);
      // open a default tab if none for this connection
      setTabs(prev => {
        if (prev.some(t => t.connectionId === connId)) return prev;
        const conn = connections.find(c => c.id === connId);
        const tab: Tab = { id: uid(), title: 'Query 1', sql: defaultSqlForDriver(conn?.driver, conn?.database), result: null, error: null, running: false, connectionId: connId, kind: 'query' };
        setActiveTabId(tab.id);
        return [...prev, tab];
      });
    } catch (e: any) {
      setStatus(`Connection failed: ${e.message}`);
    }
  }, [ensureSession, loadSchemaTree, connections]);

  const disconnectConn = useCallback(async (connId: string) => {
    const sess = sessions[connId];
    if (sess) {
      try { await api.disconnect(sess.sessionId); } catch {}
      setSessions(prev => { const n = { ...prev }; delete n[connId]; return n; });
    }
    if (activeConnId === connId) { setActiveConnId(null); setSchemas([]); setTables([]); }
    setStatus('Disconnected');
  }, [sessions, activeConnId]);

  const openNewTab = useCallback(() => {
    const conn = activeConn;
    const tab: Tab = { id: uid(), title: `Query ${tabs.filter(t=>t.kind==='query').length + 1}`, sql: defaultSqlForDriver(conn?.driver, conn?.database), result: null, error: null, running: false, connectionId: activeConnId || undefined, kind: 'query' };
    setTabs(prev => [...prev, tab]);
    setActiveTabId(tab.id);
  }, [activeConn, activeConnId, tabs]);

  const closeTab = useCallback((id: string) => {
    setTabs(prev => {
      const next = prev.filter(t => t.id !== id);
      if (activeTabId === id) setActiveTabId(next[next.length - 1]?.id || null);
      return next;
    });
  }, [activeTabId]);

  const updateTab = useCallback((id: string, patch: Partial<Tab>) => {
    setTabs(prev => prev.map(t => t.id === id ? { ...t, ...patch } : t));
  }, []);

  const moveTab = useCallback((id: string, dir: -1 | 1) => {
    setTabs(prev => {
      const i = prev.findIndex(t => t.id === id);
      const j = i + dir;
      if (i < 0 || j < 0 || j >= prev.length) return prev;
      const next = [...prev];
      [next[i], next[j]] = [next[j], next[i]];
      return next;
    });
  }, []);

  const pushLog = useCallback((level: 'info' | 'error' | 'success', text: string) => {
    setOutputLog(prev => [...prev.slice(-199), { id: uid(), ts: new Date().toLocaleTimeString(), level, text }]);
  }, []);

  const runActiveQuery = useCallback(async () => {
    const tab = tabs.find(t => t.id === activeTabId);
    if (!tab) return;
    const connId = tab.connectionId || activeConnId;
    if (!connId) { updateTab(tab.id, { error: 'Select a connection first.' }); return; }
    updateTab(tab.id, { running: true, error: null });
    setStatus('Running query...');
    try {
      const sess = await ensureSession(connId);
      const res = await api.query(sess.sessionId, tab.sql, rowLimit);
      updateTab(tab.id, { running: false, result: res, error: null });
      setStatus(`Query completed in ${res.executionMs} ms${res.truncated ? ' (truncated)' : ''}`);
      pushLog('success', `Query completed in ${res.executionMs} ms${res.truncated ? ' (truncated)' : ''}`);
      loadHistory();
    } catch (e: any) {
      updateTab(tab.id, { running: false, error: e.message, result: null });
      setStatus('Query failed');
      pushLog('error', `Query failed: ${e.message}`);
      loadHistory();
    }
  }, [tabs, activeTabId, activeConnId, ensureSession, updateTab, loadHistory, rowLimit, pushLog]);

  const attachDrag = (cursor: string, onMove: (ev: PointerEvent) => void, el: HTMLElement) => {
    const cleanup = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', cleanup);
      window.removeEventListener('pointercancel', cleanup);
      window.removeEventListener('blur', cleanup);
      el.classList.remove('dragging');
      document.body.style.userSelect = '';
      document.body.style.cursor = '';
    };
    el.classList.add('dragging');
    document.body.style.userSelect = 'none';
    document.body.style.cursor = cursor;
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', cleanup);
    window.addEventListener('pointercancel', cleanup);
    window.addEventListener('blur', cleanup);
  };

  const startSidebarDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const startX = e.clientX;
    const startW = sidebarWidth;
    const maxW = Math.min(520, Math.max(220, (workspaceRef.current?.clientWidth || window.innerWidth) - 280));
    attachDrag('col-resize', (ev) => {
      setSidebarWidth(Math.min(maxW, Math.max(200, startW + ev.clientX - startX)));
    }, e.currentTarget);
  };

  const startSplitDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const split = contentSplitRef.current;
    if (!split) return;
    const rect = split.getBoundingClientRect();
    attachDrag('row-resize', (ev) => {
      const pct = ((ev.clientY - rect.top) / rect.height) * 100;
      setEditorRatio(Math.min(75, Math.max(20, pct)));
    }, e.currentTarget);
  };

  const cycleTheme = () => {
    setTheme(t => {
      const idx = THEMES.findIndex(x => x.value === t);
      return THEMES[(idx + 1) % THEMES.length].value;
    });
  };

  // keyboard shortcuts
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === 'enter') { e.preventDefault(); runActiveQuery(); }
      if (mod && e.key.toLowerCase() === 'k') { e.preventDefault(); setPaletteOpen(v => !v); setPaletteQuery(''); }
      if (mod && e.key.toLowerCase() === 'n') { e.preventDefault(); openNewTab(); }
      if (mod && e.key.toLowerCase() === 'b') { e.preventDefault(); setSidebarOpen(v => !v); }
      if (mod && e.shiftKey && e.key.toLowerCase() === 'l') { e.preventDefault(); cycleTheme(); }
      if (e.key === 'Escape') { setPaletteOpen(false); setShowConnModal(false); setShowShortcuts(false); setShowSettings(false); setShowImport(false); }
      if (e.key === '?' && !(e.target as HTMLElement)?.closest?.('input, textarea, .monaco-editor')) { e.preventDefault(); setShowShortcuts(v => !v); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [runActiveQuery, openNewTab, cycleTheme]);

  const openConnectionModal = (conn?: ConnectionProfile) => {
    setTestResult(null);
    if (conn) {
      setEditingConn({
        id: conn.id,
        name: conn.name,
        driver: conn.driver,
        host: conn.host || '',
        port: conn.port ? String(conn.port) : defaultPort(conn.driver),
        username: conn.username || '',
        password: '',
        database: conn.database || '',
        filePath: conn.filePath || '',
        uri: '',
        ssl: conn.ssl,
        color: conn.color || '',
        readOnly: conn.readOnly,
      });
    } else {
      setEditingConn(emptyForm());
    }
    setShowConnModal(true);
  };

  const applyParsedUrl = (parsed: ParsedConnectionUrl, rawUrl: string) => {
    setEditingConn(prev => {
      if (!prev) return prev;
      const next: ConnectionForm = {
        ...prev,
        driver: parsed.driver,
        host: parsed.host || prev.host,
        port: parsed.port != null ? String(parsed.port) : defaultPort(parsed.driver),
        username: parsed.username ?? '',
        password: parsed.password ?? '',
        database: parsed.database ?? '',
        filePath: parsed.driver === 'sqlite' ? (parsed.database || prev.filePath) : prev.filePath,
        uri: rawUrl,
        ssl: parsed.ssl,
      };
      if (!next.name.trim() && parsed.database) next.name = `${driverLabel(parsed.driver)} · ${parsed.database}`;
      return next;
    });
    setTestResult({ ok: true, message: 'URL parsed. Review the fields, then test or save the connection.' });
  };

  const onPasteConnectionUrl = (event: React.ClipboardEvent<HTMLInputElement>) => {
    const text = event.clipboardData.getData('text').trim();
    const parsed = parseConnectionUrl(text);
    if (parsed) {
      event.preventDefault();
      applyParsedUrl(parsed, text);
    }
  };

  const saveConnection = async () => {
    if (!editingConn) return;
    if (!editingConn.name.trim()) { setTestResult({ ok: false, message: 'Connection name is required.' }); return; }
    setSavingConn(true);
    try {
      const payload = formToPayload(editingConn);
      if (editingConn.id) await api.updateConnection(editingConn.id, payload);
      else await api.upsertConnection(payload);
      await loadConnections();
      setShowConnModal(false);
      setStatus('Connection saved');
    } catch (e: any) {
      setTestResult({ ok: false, message: e.message });
    } finally { setSavingConn(false); }
  };

  const testConnection = async () => {
    if (!editingConn) return;
    setTesting(true); setTestResult(null);
    try {
      const payload = formToPayload(editingConn);
      const res = await api.testConnection(payload);
      setTestResult({ ok: res.ok, message: res.ok ? `${res.message}${res.serverVersion ? ` · ${res.serverVersion}` : ''}${res.latencyMs != null ? ` · ${res.latencyMs} ms` : ''}` : res.message });
    } catch (e: any) {
      setTestResult({ ok: false, message: e.message });
    } finally { setTesting(false); }
  };

  const deleteConnection = async (conn: ConnectionProfile) => {
    if (!confirm(`Delete connection "${conn.name}"? This cannot be undone.`)) return;
    try {
      await api.deleteConnection(conn.id);
      if (sessions[conn.id]) await disconnectConn(conn.id);
      await loadConnections();
      if (activeConnId === conn.id) setActiveConnId(null);
      setStatus('Connection deleted');
    } catch (e: any) { setStatus(`Delete failed: ${e.message}`); }
  };

  const refreshSchema = async () => {
    if (!activeConnId) return;
    await loadSchemaTree(activeConnId);
  };

  const onSelectSchema = async (name: string) => {
    setSelectedSchema(name);
    setSchemaOpen(o => ({ ...o, [name]: !o[name] }));
    if (!activeConnId) return;
    try {
      const sess = await ensureSession(activeConnId);
      const t = await api.tables(sess.sessionId, name);
      setTables(t);
    } catch (e: any) { setStatus(`Failed to load tables: ${e.message}`); }
  };

  const openTablePreview = async (t: TableInfo) => {
    if (!activeConnId) return;
    const schema = t.schema || undefined;
    const conn = connections.find(c => c.id === activeConnId);
    const tab: Tab = {
      id: uid(),
      title: t.name,
      sql: conn?.driver === 'mongodb'
        ? JSON.stringify({ db: schema || conn?.database || 'test', collection: t.name, op: 'find', filter: {}, limit: rowLimit }, null, 2)
        : conn?.driver === 'redis'
          ? `HGETALL ${t.name}`
          : `SELECT * FROM ${schema ? `${quoteIdent(conn?.driver, schema)}.` : ''}${quoteIdent(conn?.driver, t.name)} LIMIT ${rowLimit};`,
      result: null, error: null, running: false, connectionId: activeConnId, kind: 'table', tableRef: { schema, table: t.name }
    };
    setTabs(prev => [...prev, tab]);
    setActiveTabId(tab.id);
    // auto-run
    setTimeout(async () => {
      updateTab(tab.id, { running: true });
      try {
        const sess = await ensureSession(activeConnId);
        const res = conn?.driver === 'redis'
          ? await api.previewTable(sess.sessionId, t.name, schema, rowLimit)
          : await api.query(sess.sessionId, tab.sql, rowLimit);
        updateTab(tab.id, { running: false, result: res, error: null });
        // also load structure
        loadTableStructure(t.name, schema);
      } catch (e: any) {
        updateTab(tab.id, { running: false, error: e.message });
      }
    }, 0);
  };

  const loadTableStructure = async (table: string, schema?: string) => {
    if (!activeConnId) return;
    setLoadingColumns(true);
    try {
      const sess = await ensureSession(activeConnId);
      const cols = await api.describe(sess.sessionId, table, schema);
      setTableColumns(cols);
    } catch { setTableColumns([]); }
    finally { setLoadingColumns(false); }
  };

  const exportResult = async (format: 'csv'|'json'|'sql') => {
    if (!activeTab?.result) return;
    const connId = activeTab.connectionId || activeConnId;
    if (!connId) return;
    try {
      const sess = await ensureSession(connId);
      const res = await api.exportQuery(sess.sessionId, activeTab.sql, format);
      downloadText(res.fileName || `export.${format}`, res.content, format === 'json' ? 'application/json' : 'text/plain');
      setStatus(`Exported ${format.toUpperCase()}`);
    } catch (e: any) { setStatus(`Export failed: ${e.message}`); }
  };

  const handleImport = async () => {
    if (!activeConnId || !importTable.trim() || !importContent.trim()) { setStatus('Import requires table name and content'); return; }
    setImporting(true);
    try {
      const sess = await ensureSession(activeConnId);
      const r = await api.importData({ sessionId: sess.sessionId, table: importTable.trim(), schema: importSchema || undefined, format: importFormat, content: importContent });
      setStatus(`Imported ${r.inserted} row(s)`);
      setShowImport(false); setImportContent('');
    } catch (e: any) { setStatus(`Import failed: ${e.message}`); }
    finally { setImporting(false); }
  };

  const filteredConnections = connections.filter(c => {
    const q = connSearch.toLowerCase().trim();
    if (!q) return true;
    return [c.name, c.driver, c.database || '', c.host || '', c.filePath || ''].some(v => v.toLowerCase().includes(q));
  });
  const filteredTables = tables.filter(t => !tableFilter || t.name.toLowerCase().includes(tableFilter.toLowerCase()));
  const filteredHistory = history.filter(h => {
    const q = historySearch.toLowerCase().trim();
    return !q || h.sql.toLowerCase().includes(q) || (h.driver || '').toLowerCase().includes(q);
  });

  const toggleSort = (column: string) => {
    setSort(prev => prev?.column === column
      ? (prev.dir === 'asc' ? { column, dir: 'desc' } : null)
      : { column, dir: 'asc' });
  };


  const visibleResult = useMemo(() => {
    const res = activeTab?.result;
    if (!res) return null;
    let rows = res.rows;
    if (sort) {
      const dir = sort.dir === 'asc' ? 1 : -1;
      rows = [...rows].sort((a, b) => {
        const av = (a as any)[sort.column];
        const bv = (b as any)[sort.column];
        if (av == null && bv == null) return 0;
        if (av == null) return 1;
        if (bv == null) return -1;
        if (typeof av === 'number' && typeof bv === 'number') return (av - bv) * dir;
        return String(av).localeCompare(String(bv), undefined, { numeric: true }) * dir;
      });
    }
    const q = resultFilter.trim().toLowerCase();
    if (!q) return { ...res, rows };
    const cols = res.columns.length > 0 ? res.columns.map(c => c.name) : Object.keys(rows[0] || {});
    const filtered = rows.filter(row => cols.some(c => {
      const v = (row as any)[c];
      const text = v === null || v === undefined ? 'null' : typeof v === 'string' ? v : JSON.stringify(v);
      return text.toLowerCase().includes(q);
    }));
    return { ...res, rows: filtered };
  }, [activeTab?.result, resultFilter, sort]);

  const showJsonView = rightPanel === 'results' && resultsView === 'json' && !!activeTab?.result && !activeTab?.error;

  const paletteItems = useMemo(() => {
    const items: { id: string; label: string; meta?: string; action: () => void }[] = [];
    items.push({ id: 'new-conn', label: 'New Connection', meta: 'Create', action: () => openConnectionModal() });
    items.push({ id: 'new-tab', label: 'New Query Tab', meta: 'Tab', action: openNewTab });
    items.push({ id: 'run', label: 'Run Query', meta: 'Ctrl/⌘+Enter', action: runActiveQuery });
    items.push({ id: 'refresh-schema', label: 'Refresh Schema', meta: 'Explorer', action: refreshSchema });
    for (const th of THEMES) {
      items.push({ id: `theme-${th.value}`, label: `Theme: ${th.label}`, meta: th.note + (theme === th.value ? ' (active)' : ''), action: () => setTheme(th.value) });
    }
    items.push({ id: 'toggle-wrap', label: 'Toggle Word Wrap', meta: editorWordWrap ? 'On' : 'Off', action: () => setEditorWordWrap(v=>!v) });
    items.push({ id: 'toggle-minimap', label: 'Toggle Minimap', meta: editorMinimap ? 'On' : 'Off', action: () => setEditorMinimap(v=>!v) });
    items.push({ id: 'font-up', label: 'Editor Font Size: Increase', meta: `${editorFontSize}px`, action: () => setEditorFontSize(s=>Math.min(22,s+1)) });
    items.push({ id: 'font-down', label: 'Editor Font Size: Decrease', meta: `${editorFontSize}px`, action: () => setEditorFontSize(s=>Math.max(11,s-1)) });
    if (activeTab) items.push({ id: 'move-tab-left', label: 'Move Active Tab Left', meta: 'Tabs', action: () => moveTab(activeTab.id, -1) });
    if (activeTab) items.push({ id: 'move-tab-right', label: 'Move Active Tab Right', meta: 'Tabs', action: () => moveTab(activeTab.id, 1) });
    if (activeTab) items.push({ id: 'rename-tab', label: 'Rename Active Tab', meta: activeTab.title, action: () => {
      const name = window.prompt('Rename tab', activeTab.title);
      if (name && name.trim()) updateTab(activeTab.id, { title: name.trim().slice(0, 40) });
    }});
    if (activeTab) items.push({ id: 'duplicate-tab', label: 'Duplicate Active Tab', meta: activeTab.title, action: () => {
      const t = { ...activeTab, id: uid(), title: `${activeTab.title} copy`, result: null, error: null, running: false };
      setTabs(prev => [...prev, t]); setActiveTabId(t.id);
    }});
    if (activeTab) items.push({ id: 'close-other-tabs', label: 'Close Other Tabs', meta: 'Tabs', action: () => {
      setTabs(prev => prev.filter(t => t.id === activeTab.id));
      setActiveTabId(activeTab.id);
    }});
    if (activeTab && activeTab.kind === 'query') items.push({ id: 'format-json', label: 'Format JSON (Mongo/JSON tab)', meta: 'Editor', action: () => {
      try { const obj = JSON.parse(activeTab.sql); updateTab(activeTab.id, { sql: JSON.stringify(obj, null, 2) }); setStatus('Formatted JSON'); } catch { setStatus('Format JSON failed: content is not valid JSON'); }
    }});
    items.push({ id: 'history', label: 'Show Query History', meta: 'Sidebar', action: () => setSidebarTab('history') });
    items.push({ id: 'shortcuts', label: 'Keyboard Shortcuts', meta: 'Help', action: () => setShowShortcuts(true) });
    items.push({ id: 'settings', label: 'Open Settings', meta: 'App', action: () => setShowSettings(true) });
    items.push({ id: 'toggle-sidebar', label: 'Toggle Sidebar', meta: 'Ctrl/⌘+B', action: () => setSidebarOpen(v=>!v) });
    items.push({ id: 'show-output', label: 'Show Output Panel', meta: 'VS Code style', action: () => { setBottomPanel('output'); } });
    items.push({ id: 'show-results', label: 'Show Results Panel', meta: 'VS Code style', action: () => { setBottomPanel('results'); } });
    items.push({ id: 'reset-layout', label: 'Reset Panel Layout', meta: 'Layout', action: () => { setSidebarWidth(280); setEditorRatio(42); setSidebarOpen(true); } });
    for (const c of connections) {
      items.push({ id: `conn-${c.id}`, label: `Connect: ${c.name}`, meta: driverLabel(c.driver), action: () => selectConnection(c.id) });
    }
    const q = paletteQuery.toLowerCase().trim();
    return q ? items.filter(i => i.label.toLowerCase().includes(q) || (i.meta||'').toLowerCase().includes(q)) : items;
  }, [connections, paletteQuery, theme, openNewTab, runActiveQuery, editorWordWrap, editorMinimap, editorFontSize, activeTab, updateTab, selectConnection, refreshSchema, moveTab]);

  const activeDriver = activeConn?.driver || 'postgres';
  const editorLang = activeDriver === 'mongodb' ? 'json' : activeDriver === 'redis' ? 'plaintext' : 'sql';
  return (
    <>
      {backendError && (
        <div className="backend-banner" role="alert">
          <AlertCircle size={15} />
          <span>Local backend unavailable: {backendError}</span>
          <button className="btn ghost sm" onClick={() => window.location.reload()}>Retry</button>
        </div>
      )}
      <div className="app">
      <header className="topbar">
        <div className="brand" title="QueryForge">
          <button className="icon-btn brand-toggle" onClick={() => setSidebarOpen(v=>!v)} title="Toggle sidebar (Ctrl/⌘+B)"><PanelLeft size={16}/></button>
          <BrandMark size={30} glow />
          <span className="brand-name">QueryForge</span>
          <span className="muted brand-ver hide-mobile">v{appVersion || 'dev'}</span>
        </div>
        <div className="topbar-center">
          <div className="seg">
            <button className={sidebarTab === 'db' ? 'active' : ''} onClick={() => setSidebarTab('db')}><span style={{display:'inline-flex',alignItems:'center',gap:6}}><FolderTree size={13}/> Explorer</span></button>
            <button className={sidebarTab === 'history' ? 'active' : ''} onClick={() => { setSidebarTab('history'); loadHistory(); }}><span style={{display:'inline-flex',alignItems:'center',gap:6}}><History size={13}/> History</span></button>
          </div>
        </div>
        <div className="topbar-right">
          <button className="icon-btn mobile-only" onClick={() => setSidebarOpen(v=>!v)} title="Toggle sidebar (Ctrl/⌘+B)">
            <PanelLeft size={16} />
          </button>
          {activeConn && activeSession && (
            <button className="conn-pill connected" onClick={() => disconnectConn(activeConn.id)} title={`Connected to ${activeConn.name} · click to disconnect`}>
              <DriverIcon driver={activeConn.driver} size={16} />
              <span className="truncate">{activeConn.name}</span>
              <span className="faint hide-mobile">· {driverLabel(activeConn.driver)}</span>
            </button>
          )}
          <button className="btn ghost sm hide-mobile" onClick={() => { setPaletteOpen(true); setPaletteQuery(''); }} title="Command palette (Ctrl/⌘+K)">
            <Command size={14} /> <span className="muted">Command</span> <span className="kbd">⌘K</span>
          </button>
          <button className="icon-btn" onClick={() => setShowShortcuts(true)} title="Keyboard shortcuts (?)">
            <Keyboard size={16} />
          </button>
          <button className="icon-btn" onClick={() => setShowSettings(true)} title="Settings / About">
            <Settings size={16} />
          </button>
          <div className="theme-picker" title="Theme">
            <select
              className="input theme-select"
              value={theme}
              onChange={(e) => setTheme(e.target.value as any)}
              aria-label="Theme"
            >
              {THEMES.map(t => <option key={t.value} value={t.value}>{t.label}</option>)}
            </select>
          </div>
          <button className="btn primary sm" onClick={() => openConnectionModal()}>
            <Plus size={14} /> <span className="hide-mobile">New Connection</span>
          </button>
        </div>
      </header>

      <div ref={workspaceRef} className={`workspace ${sidebarOpen ? '' : 'sidebar-collapsed'}`} style={{ ['--sidebar-width' as any]: `${sidebarWidth}px` }}>
        {sidebarOpen && <div className="sidebar-overlay" onClick={() => setSidebarOpen(false)} aria-hidden="true" />}
        <aside className="sidebar">
          <div className="sidebar-header">
            <span className="sidebar-title">{sidebarTab === 'db' ? 'Connections' : 'Query History'}</span>
            {sidebarTab === 'db' ? (
              <button className="icon-btn" onClick={() => openConnectionModal()} title="New connection"><Plus size={15}/></button>
            ) : (
              <button className="icon-btn" onClick={async () => { await api.clearHistory(); loadHistory(); }} title="Clear history"><Trash2 size={14}/></button>
            )}
          </div>

          {sidebarTab === 'db' ? (
            <>
              <div style={{padding:'8px 14px', borderBottom:'1px solid var(--border-subtle)'}}>
                <input className="input" placeholder="Filter connections..." value={connSearch} onChange={e => setConnSearch(e.target.value)} style={{height:30}} />
              </div>
              <div className="sidebar-section" style={{maxHeight: 260, overflowY: 'auto'}}>
                <div className="conn-list">
                  {filteredConnections.length === 0 && (
                    <div className="tree-empty" style={{padding:'16px 8px'}}>{connections.length === 0 ? 'No connections yet. Create one to get started.' : 'No connections match your filter.'}</div>
                  )}
                  {filteredConnections.map(c => {
                    const isActive = c.id === activeConnId;
                    const isConnected = !!sessions[c.id];
                    return (
                      <div key={c.id} className={`conn-item ${isActive ? 'active' : ''}`} onClick={() => selectConnection(c.id)}>
                        <div className="conn-icon-wrap" style={{background: (c.color || driverColor(c.driver)) + '18', borderColor: (c.color || driverColor(c.driver)) + '40'}}>
                          <DriverIcon driver={c.driver} size={22} />
                        </div>
                        <div className="conn-meta">
                          <div className="conn-name">{c.name}</div>
                          <div className="conn-sub">{driverLabel(c.driver)}{c.database ? ` · ${c.database}` : c.filePath ? ` · ${c.filePath}` : ''}</div>
                        </div>
                        <div style={{display:'flex', alignItems:'center', gap:6}}>
                          <span className={`dot ${isConnected ? 'ok' : ''}`} title={isConnected ? 'Connected' : 'Disconnected'}></span>
                          <div className="conn-actions">
                            <button className="icon-btn" style={{width:24,height:24}} title="Duplicate" onClick={(e) => { e.stopPropagation(); duplicateConnection(c); }}><Copy size={13}/></button>
                            <button className="icon-btn" style={{width:24,height:24}} title="Edit" onClick={(e) => { e.stopPropagation(); openConnectionModal(c); }}><Edit3 size={13}/></button>
                            <button className="icon-btn" style={{width:24,height:24}} title="Delete" onClick={(e) => { e.stopPropagation(); deleteConnection(c); }}><Trash2 size={13}/></button>
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>

              <div style={{padding:'10px 14px', borderTop:'1px solid var(--border)', borderBottom:'1px solid var(--border)', display:'flex', alignItems:'center', justifyContent:'space-between', gap:8}}>
                <span className="sidebar-title" style={{margin:0}}>Schema</span>
                <div style={{display:'flex', gap:4}}>
                  <button className="icon-btn" style={{width:24,height:24}} onClick={refreshSchema} title="Refresh"><RefreshCw size={13}/></button>
                </div>
              </div>

              <div style={{padding:'8px 10px', borderBottom:'1px solid var(--border-subtle)'}}>
                <input className="input" placeholder="Filter tables..." value={tableFilter} onChange={e => setTableFilter(e.target.value)} style={{height:30}} />
              </div>

              <div className="sidebar-section grow">
                {!activeConnId && <div className="tree-empty">Select a connection to browse schemas.</div>}
                {activeConnId && loadingSchema && <div className="tree-empty">Loading schema...</div>}
                {activeConnId && !loadingSchema && schemas.length === 0 && <div className="tree-empty">No schemas found.</div>}
                {activeConnId && !loadingSchema && schemas.map(s => {
                  const open = !!schemaOpen[s.name];
                  const isSel = selectedSchema === s.name;
                  return (
                    <div key={s.name} className="tree-group">
                      <div className="tree-group-header" onClick={() => onSelectSchema(s.name)}>
                        {open ? <ChevronDown size={14}/> : <ChevronRight size={14}/>}
                        <FolderTree size={14} style={{color: isSel ? 'var(--accent)' : undefined}} />
                        <span style={{flex:1, minWidth:0}} className="truncate">{s.name}</span>
                        {isSel && <span className="badge" style={{padding:'1px 6px'}}>{tables.length}</span>}
                      </div>
                      {open && isSel && (
                        <div>
                          {filteredTables.length === 0 && <div className="tree-empty" style={{paddingLeft:26}}>No tables</div>}
                          {filteredTables.map(t => (
                            <div key={`${t.schema || ''}.${t.name}`} className={`tree-item ${activeTab?.tableRef?.table === t.name && activeTab?.tableRef?.schema === (t.schema||undefined) ? 'active' : ''}`}
                              onClick={() => openTablePreview(t)} title={t.name}>
                              <Table2 size={13} style={{color:'var(--text-faint)', flexShrink:0}} />
                              <span className="name">{t.name}</span>
                              <span className="kind">{t.tableType === 'BASE TABLE' ? 'tbl' : t.tableType === 'VIEW' ? 'view' : t.tableType}</span>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>

              <div className="sidebar-footer">
                <button className="btn ghost sm" style={{flex:1}} onClick={() => setShowImport(true)} disabled={!activeSession || !activeConn?.driver || !['postgres','mysql','mariadb','sqlite'].includes(activeConn.driver)}>
                  <Upload size={13}/> Import
                </button>
                <button className="btn ghost sm" style={{flex:1}} onClick={() => activeSession && disconnectConn(activeConnId!)} disabled={!activeSession}>
                  <Cable size={13}/> Disconnect
                </button>
              </div>
            </>
          ) : (
            <>
            <div className="history-tools">
              <input className="input" placeholder="Search history..." value={historySearch} onChange={e => setHistorySearch(e.target.value)} style={{height:30}} />
            </div>
            <div className="sidebar-section grow" style={{padding:0}}>
              {history.length === 0 && <div className="tree-empty" style={{padding:16}}>No query history yet.</div>}
              {history.length > 0 && filteredHistory.length === 0 && <div className="tree-empty" style={{padding:16}}>No history matches your search.</div>}
              <div className="history-list">
                {filteredHistory.map(h => (
                  <div key={h.id} className="history-item" onClick={() => {
                    if (activeTab) updateTab(activeTab.id, { sql: h.sql });
                    else openNewTab();
                    setSidebarTab('db');
                  }}>
                    <span className={`dot ${h.success ? 'ok' : 'err'}`} style={{marginTop:4}}></span>
                    <div style={{minWidth:0, flex:1}}>
                      <div className="history-sql">{h.sql}</div>
                      <div className="history-meta">
                        <span>{h.driver || ''}</span>
                        {h.executionMs != null && <span>{h.executionMs} ms</span>}
                        <span>{fmtTime(h.createdAt)}</span>
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            </div>
            </>
          )}
        </aside>
        <div className="sidebar-splitter" onMouseDown={startSidebarDrag} title="Drag to resize sidebar" />

        <main className="main">
          {!activeConnId && tabs.length === 0 ? (
            <div className="welcome">
              <div className="welcome-card">
                <div style={{marginBottom:20}}>
                  <BrandMark size={72} glow />
                </div>
                <h1>Welcome to <span className="grad">QueryForge</span></h1>
                <p className="lead">A fast, secure, and beautiful database workspace. Connect to your databases, explore schemas, run queries, and manage data — all in one place.</p>
                 <div className="welcome-actions">
                   <button className="btn primary" onClick={() => openConnectionModal()}><Plus size={15}/> New Connection</button>
                   <button className="btn" onClick={() => { setPaletteOpen(true); setPaletteQuery(''); }}><Command size={15}/> Command Palette</button>
                 </div>
                 <div className="quick-steps">
                   <span className="step"><b>1</b> Create a connection</span>
                   <span className="step"><b>2</b> Explore the schema</span>
                   <span className="step"><b>3</b> Run a query</span>
                 </div>
                <div className="supported-dbs" aria-label="Supported databases">
                  {DRIVER_OPTIONS.map(d => (
                    <div key={d.value} className="supported-db" title={d.label}>
                      <DriverIcon driver={d.value} size={22} />
                      <span>{d.label}</span>
                    </div>
                  ))}
                </div>
                <div className="feature-grid">
                  <div className="feature">
                    <div className="f-icon"><ZapIcon /></div>
                    <h4>Fast by design</h4>
                    <p>Native Rust backend with async connection pooling for responsive queries and low overhead.</p>
                  </div>
                  <div className="feature">
                    <div className="f-icon"><KeyRound size={18}/></div>
                    <h4>Secure by default</h4>
                    <p>Credentials encrypted at rest locally. Secrets never leak to the frontend or logs.</p>
                  </div>
                  <div className="feature">
                    <div className="f-icon"><Server size={18}/></div>
                    <h4>Multi-database</h4>
                    <p>PostgreSQL, MySQL, MariaDB, SQLite, MongoDB, and Redis with a modular driver system.</p>
                  </div>
                </div>
              </div>
            </div>
          ) : (
            <>
              <div className="tabs-bar">
                {tabs.map(t => (
                  <div key={t.id} className={`tab ${t.id === activeTabId ? 'active' : ''}`} onClick={() => setActiveTabId(t.id)}>
                    <span className="tab-dot" style={{background: driverColor(connections.find(c=>c.id===t.connectionId)?.driver || 'postgres')}}></span>
                    <span className="truncate">{t.title}</span>
                    <span className="tab-close" onClick={(e) => { e.stopPropagation(); closeTab(t.id); }}><X size={12}/></span>
                  </div>
                ))}
                <button className="icon-btn" style={{marginLeft:4, marginBottom:4}} onClick={openNewTab} title="New tab"><Plus size={15}/></button>
                <div style={{flex:1}} />
                {activeConn && <div style={{padding:'0 8px 8px', fontSize:11, color:'var(--text-muted)', display:'flex', alignItems:'center', gap:8}}>
                  <DriverIcon driver={activeConn.driver} size={14} />
                  <span>{activeConn.name}</span>
                  <span className="faint">·</span>
                  <span className="faint">{driverLabel(activeConn.driver)}</span>
                  {!activeSession && <button className="btn ghost sm" style={{height:24,padding:'0 8px'}} onClick={() => selectConnection(activeConn.id)}><Plug size={12}/> Connect</button>}
                </div>}
              </div>

              <div ref={contentSplitRef} className="content-split" style={{ gridTemplateRows: `minmax(140px, ${editorRatio}%) 6px minmax(140px, 1fr)` }}>
                <div className="pane">
                  <div className="pane-header">
                    <div className="pane-title"><Terminal size={13}/> {activeTab?.kind === 'table' ? 'Table Query' : 'Query Editor'}</div>
                    <div className="pane-actions">
                      {activeTab?.tableRef && (
                        <div className="seg" style={{marginRight:8}}>
                          <button className={rightPanel === 'results' ? 'active' : ''} onClick={() => setRightPanel('results')}>Results</button>
                          <button className={rightPanel === 'structure' ? 'active' : ''} onClick={() => { setRightPanel('structure'); if (activeTab.tableRef) loadTableStructure(activeTab.tableRef.table, activeTab.tableRef.schema); }}>Structure</button>
                        </div>
                      )}
                      <select className="select limit-select" value={String(rowLimit)} onChange={e => setRowLimit(Number(e.target.value))} title="Row limit">
                        {[100,200,500,1000,5000].map(n => <option key={n} value={n}>Limit {n}</option>)}
                      </select>
                      <button className="btn ghost sm" onClick={() => { if (activeTab) navigator.clipboard.writeText(activeTab.sql); setStatus('SQL copied'); }} title="Copy SQL"><Copy size={13}/> <span className="icon-btn-label">Copy</span></button>
                      <button className="btn primary sm" onClick={runActiveQuery} disabled={activeTab?.running || !activeTab}>
                        <Play size={13}/> {activeTab?.running ? 'Running...' : 'Run'} <span className="kbd hide-mobile" style={{marginLeft:4}}>⌘↵</span>
                      </button>
                    </div>
                  </div>
                  <div className="editor-wrap">
                    <Suspense fallback={<div className="tree-empty" style={{padding:16}}>Loading editor...</div>}>
                    <Editor
                      height="100%"
                      language={editorLang}
                      theme={theme === 'light' ? 'light' : 'vs-dark'}
                      value={activeTab?.sql || ''}
                      loading={<div className="tree-empty" style={{padding:16}}>Loading editor...</div>}
                      onChange={(v) => { if (activeTab) updateTab(activeTab.id, { sql: v || '' }); }}
                      options={{
                        minimap: { enabled: editorMinimap },
                        fontSize: editorFontSize,
                        fontFamily: "'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace",
                        lineNumbers: 'on',
                        scrollBeyondLastLine: false,
                        wordWrap: editorWordWrap ? 'on' : 'off',
                        padding: { top: 12, bottom: 12 },
                        renderLineHighlight: 'line',
                        overviewRulerBorder: false,
                        automaticLayout: true,
                        tabSize: 2,
                        suggestOnTriggerCharacters: true,
                        quickSuggestions: true,
                        smoothScrolling: true,
                        cursorBlinking: 'smooth',
                        bracketPairColorization: { enabled: true },
                      }}
                    />
                    </Suspense>
                  </div>
                </div>

                <div className="splitter" onMouseDown={startSplitDrag} title="Drag to resize editor/results" />

                <div className="pane">
                  <div className="pane-header">
                    <div className="pane-title">
                      <div className="seg" style={{marginRight:8}}>
                        <button className={bottomPanel === 'results' ? 'active' : ''} onClick={() => setBottomPanel('results')}><Rows3 size={12}/> Results</button>
                        <button className={bottomPanel === 'output' ? 'active' : ''} onClick={() => setBottomPanel('output')}><Terminal size={12}/> Output</button>
                      </div>
                      {bottomPanel === 'results' && (rightPanel === 'structure' ? <><Table2 size={13}/> Structure</> : <><Rows3 size={13}/> Results</>)}
                      {activeTab?.result && rightPanel === 'results' && (
                        <span className="badge" style={{marginLeft:4}}>
                          {(visibleResult?.rows.length ?? activeTab.result.rows.length)} row{(visibleResult?.rows.length ?? activeTab.result.rows.length) === 1 ? '' : 's'}
                          {activeTab.result.executionMs != null ? ` · ${activeTab.result.executionMs} ms` : ''}
                          {activeTab.result.truncated ? ' · truncated' : ''}
                        </span>
                      )}
                    </div>
                    <div className="pane-actions">
                      {bottomPanel === 'results' && rightPanel === 'results' && (
                        <>
                          <div className="seg" style={{marginRight:2}}>
                            <button className={resultsView === 'grid' ? 'active' : ''} onClick={() => setResultsView('grid')} title="Grid view"><Table2 size={12}/> Grid</button>
                            <button className={resultsView === 'json' ? 'active' : ''} onClick={() => setResultsView('json')} title="JSON view"><Braces size={12}/> JSON</button>
                          </div>
                          <input className="input" placeholder="Filter results..." value={resultFilter} onChange={e => setResultFilter(e.target.value)} style={{height:28, width:180}} />
                          <button className="btn ghost sm" disabled={!activeTab?.result} onClick={() => exportResult('csv')} title="Export CSV"><FileSpreadsheet size={13}/> CSV</button>
                          <button className="btn ghost sm" disabled={!activeTab?.result} onClick={() => exportResult('json')} title="Export JSON"><FileJson size={13}/> JSON</button>
                          <button className="btn ghost sm" disabled={!activeTab?.result} onClick={() => exportResult('sql')} title="Export SQL"><FileCode2 size={13}/> SQL</button>
                        </>
                      )}
                    </div>
                  </div>

                  {bottomPanel === 'output' ? (
                    <div className="results-wrap output-panel">
                      <div className="output-toolbar">
                        <span className="pane-title"><Terminal size={13}/> Output</span>
                        <button className="btn ghost sm" onClick={() => setOutputLog([])}><Trash2 size={12}/> Clear</button>
                      </div>
                      {outputLog.length === 0 ? (
                        <div className="empty-state" style={{minHeight:120}}><div className="icon-wrap"><Terminal size={18}/></div><h3>No output yet</h3><p>Query status and errors will be logged here.</p></div>
                      ) : outputLog.map(line => (
                        <div key={line.id} className={`output-line ${line.level}`}><span className="ts">{line.ts}</span><span>{line.text}</span></div>
                      ))}
                    </div>
                  ) : rightPanel === 'structure' && activeTab?.tableRef ? (
                    <div className="results-wrap">
                      {loadingColumns ? <div className="tree-empty" style={{padding:20}}>Loading structure...</div> : (
                        <table className="data-table">
                          <thead><tr>
                            <th style={{width:50}}>#</th><th>Column</th><th>Type</th><th>Nullable</th><th>Primary Key</th><th>Default</th>
                          </tr></thead>
                          <tbody>
                            {tableColumns.map((c, i) => (
                              <tr key={c.name + i}>
                                <td className="row-num">{c.ordinal}</td>
                                <td style={{color:'var(--text)', fontWeight:500}}>{c.isPrimaryKey ? '🔑 ' : ''}{c.name}</td>
                                <td style={{color:'var(--accent-2)'}}>{c.dataType}</td>
                                <td>{c.nullable ? <span className="muted">YES</span> : <span className="faint">NO</span>}</td>
                                <td>{c.isPrimaryKey ? <span style={{color:'var(--success)'}}>YES</span> : <span className="faint">—</span>}</td>
                                <td className="muted">{c.defaultValue ?? <span className="null-val">NULL</span>}</td>
                              </tr>
                            ))}
                            {tableColumns.length === 0 && <tr><td colSpan={6} style={{padding:20, color:'var(--text-muted)'}}>No columns found (or schemaless collection).</td></tr>}
                          </tbody>
                        </table>
                      )}
                    </div>
                  ) : (
                    <div className="results-wrap">
                      {showJsonView && <pre className="json-view">{JSON.stringify(visibleResult?.rows ?? [], null, 2)}</pre>}
                      {!showJsonView && activeTab?.error && (
                        <div style={{padding:16}}>
                          <div className="notice error"><div style={{display:'flex', gap:10, alignItems:'flex-start'}}><AlertCircle size={16} style={{flexShrink:0, marginTop:1}}/><div><div style={{fontWeight:600, marginBottom:4}}>Query error</div><div style={{whiteSpace:'pre-wrap', fontFamily:'var(--mono)', fontSize:11}}>{activeTab.error}</div></div></div></div>
                        </div>
                      )}
                      {!showJsonView && !activeTab?.error && !activeTab?.result && (
                        <div className="empty-state" style={{minHeight:180}}>
                          <div className="icon-wrap"><Play size={20}/></div>
                          <h3>Ready to run</h3>
                          <p>Write a query and press <span className="kbd">Ctrl</span> + <span className="kbd">Enter</span> to execute. Results will appear here.</p>
                        </div>
                      )}
                      {!showJsonView && !activeTab?.error && activeTab?.result && (
                        activeTab.result.rows.length === 0 && (!activeTab.result.columns || activeTab.result.columns.length === 0) ? (
                          <div style={{padding:16}}>
                            <div className="notice success">
                              <div style={{display:'flex', gap:10, alignItems:'center'}}>
                                <CheckCircle2 size={16}/>
                                <span>{activeTab.result.message || 'Query executed successfully.'}{activeTab.result.rowsAffected != null ? ` (${activeTab.result.rowsAffected} rows affected)` : ''}</span>
                                <span className="muted" style={{marginLeft:'auto'}}>{activeTab.result.executionMs} ms</span>
                              </div>
                            </div>
                          </div>
                        ) : (
                          <table className="data-table">
                            <thead>
                              <tr>
                                <th className="row-num">#</th>
                                {((visibleResult || activeTab.result).columns.length > 0 ? (visibleResult || activeTab.result).columns.map(c => c.name) : Object.keys((visibleResult || activeTab.result).rows[0] || {})).map((c) => (
                                  <th key={c} className="sortable" onClick={() => toggleSort(c)} title={`Sort by ${c}`}>
                                    <span>{c}</span>
                                    {sort?.column === c
                                      ? (sort.dir === 'asc' ? <ArrowUp size={11}/> : <ArrowDown size={11}/>)
                                      : <ArrowUpDown size={11} className="sort-hint" />}
                                  </th>
                                ))}
                              </tr>
                            </thead>
                            <tbody>
                              {(visibleResult || activeTab.result).rows.map((row, i) => {
                                const cols = (visibleResult || activeTab.result)!.columns.length > 0 ? (visibleResult || activeTab.result)!.columns.map(c => c.name) : Object.keys((visibleResult || activeTab.result)!.rows[0] || {});
                                return (
                                  <tr key={i}>
                                    <td className="row-num">{i + 1}</td>
                                    {cols.map(col => {
                                      const d = cellDisplay((row as any)[col]);
                                      return <td key={col} className={d.cls} title={d.text}>{d.text}</td>;
                                    })}
                                  </tr>
                                );
                              })}
                              {(visibleResult || activeTab.result).rows.length === 0 && (
                                <tr><td colSpan={99} style={{padding:20, color:'var(--text-muted)'}}>No rows match the current filter.</td></tr>
                              )}
                            </tbody>
                          </table>
                        )
                      )}
                    </div>
                  )}
                </div>
              </div>
            </>
          )}
        </main>
      </div>

      <footer className="statusbar">
        <div className="statusbar-left">
          <span className="status-item"><span className={`dot ${activeSession ? 'ok' : ''}`}></span>{activeSession ? 'Connected' : 'Not connected'}</span>
          {activeConn && <span className="status-item"><Server size={12}/> {activeConn.name}</span>}
          {activeTab?.result && <span className="status-item"><Clock size={12}/> {activeTab.result.executionMs} ms</span>}
        </div>
        <div className="statusbar-right">
          <span className="status-item">{statusMsg}</span>
          <span className="status-item faint" title={workspaceDir || ''}>{workspaceDir ? workspaceDir.replace('/home/saffanakbar942', '~') : 'QueryForge'}</span>
          {appVersion && <span className="status-item faint">v{appVersion}</span>}
        </div>
      </footer>

      {/* Connection Modal */}
      {showConnModal && editingConn && (
        <div className="modal-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) setShowConnModal(false); }}>
          <div className="modal">
            <div className="modal-header">
              <div>
                <h2>{editingConn.id ? 'Edit Connection' : 'New Connection'}</h2>
                <p>Configure a database connection. Credentials are encrypted locally and never exposed to the browser.</p>
              </div>
              <button className="icon-btn" onClick={() => setShowConnModal(false)}><X size={18}/></button>
            </div>
            <div className="modal-body">
              <div className="field">
                <label>Connection name</label>
                <input className="input" placeholder="My Production DB" value={editingConn.name} onChange={e => setEditingConn({...editingConn, name: e.target.value})} />
              </div>
              <div className="field">
                <label>Database type</label>
                <div className="driver-picker">
                  {DRIVER_OPTIONS.map(o => (
                    <button
                      key={o.value}
                      type="button"
                      className={`driver-option ${editingConn.driver === o.value ? 'active' : ''}`}
                      onClick={() => setEditingConn({...editingConn, driver: o.value as any, port: defaultPort(o.value)})}
                    >
                      <DriverIcon driver={o.value} size={24} />
                      <div style={{minWidth:0}}>
                        <div className="name">{o.label}</div>
                        <div className="meta">{o.value === 'sqlite' ? 'Local file' : `Port ${defaultPort(o.value) || '—'}`}</div>
                      </div>
                    </button>
                  ))}
                </div>
              </div>

              {editingConn.driver === 'sqlite' ? (
                <div className="field">
                  <label>Database file path</label>
                  <input className="input mono" placeholder="/path/to/database.sqlite" value={editingConn.filePath} onChange={e => setEditingConn({...editingConn, filePath: e.target.value})} />
                  <div className="form-hint">Use an absolute path, or <span className="mono">:memory:</span> for an in-memory database.</div>
                </div>
              ) : (
                <>
                  <div className="field-row-3">
                    <div className="field">
                      <label>Host</label>
                      <input className="input mono" placeholder="127.0.0.1" value={editingConn.host} onChange={e => setEditingConn({...editingConn, host: e.target.value})} />
                    </div>
                    <div className="field">
                      <label>Port</label>
                      <input className="input mono" placeholder={defaultPort(editingConn.driver)} value={editingConn.port} onChange={e => setEditingConn({...editingConn, port: e.target.value})} />
                    </div>
                    <div className="field">
                      <label>Database</label>
                      <input className="input mono" placeholder={editingConn.driver === 'redis' ? '0' : editingConn.driver === 'mongodb' ? 'myDatabase (recommended)' : 'postgres'} value={editingConn.database} onChange={e => setEditingConn({...editingConn, database: e.target.value})} />
                    </div>
                  </div>
                  <div className="field-row">
                    <div className="field">
                      <label>Username</label>
                      <input className="input mono" placeholder={editingConn.driver === 'postgres' ? 'postgres' : 'user'} value={editingConn.username} onChange={e => setEditingConn({...editingConn, username: e.target.value})} />
                    </div>
                    <div className="field">
                      <label>Password {editingConn.id ? <span className="faint">(leave blank to keep)</span> : null}</label>
                      <input className="input mono" type="password" placeholder="••••••••" value={editingConn.password} onChange={e => setEditingConn({...editingConn, password: e.target.value})} />
                    </div>
                  </div>
                </>
              )}

              <div className="field">
                <label>Connection URL / URI <span className="faint">(paste to auto-fill)</span></label>
                <input
                  className="input mono"
                  placeholder="Paste postgres://, mysql://, mongodb://, mongodb+srv://, redis:// or sqlite:// URL"
                  value={editingConn.uri}
                  onPaste={onPasteConnectionUrl}
                  onChange={e => {
                    const value = e.target.value;
                    setEditingConn(prev => prev ? { ...prev, uri: value } : prev);
                    const parsed = parseConnectionUrl(value);
                    if (parsed) applyParsedUrl(parsed, value);
                  }}
                />
                <div className="form-hint">Paste a full database URL and the form fills automatically. The URL is stored encrypted locally. For MongoDB on managed hosts, set the database name to avoid admin-permission schema errors.</div>
              </div>

              <div style={{display:'flex', gap:18, alignItems:'center', flexWrap:'wrap'}}>
                <label style={{display:'flex', alignItems:'center', gap:8, fontSize:12, color:'var(--text-muted)', cursor:'pointer'}}>
                  <input type="checkbox" checked={editingConn.ssl} onChange={e => setEditingConn({...editingConn, ssl: e.target.checked})} />
                  Enable SSL/TLS
                </label>
                <label style={{display:'flex', alignItems:'center', gap:8, fontSize:12, color:'var(--text-muted)', cursor:'pointer'}}>
                  <input type="checkbox" checked={editingConn.readOnly} onChange={e => setEditingConn({...editingConn, readOnly: e.target.checked})} />
                  Read-only mode (UI hint)
                </label>
                <div style={{display:'flex', alignItems:'center', gap:8}}>
                  <label style={{fontSize:12, color:'var(--text-muted)'}}>Color</label>
                  <input type="color" value={editingConn.color || driverColor(editingConn.driver)} onChange={e => setEditingConn({...editingConn, color: e.target.value})} style={{width:28, height:28, border:'1px solid var(--border)', borderRadius:6, background:'transparent', padding:0}} />
                </div>
              </div>

              {testResult && (
                <div className={`notice ${testResult.ok ? 'success' : 'error'}`}>
                  <div style={{display:'flex', gap:8, alignItems:'flex-start'}}>
                    {testResult.ok ? <CheckCircle2 size={15} style={{marginTop:1, flexShrink:0}}/> : <AlertCircle size={15} style={{marginTop:1, flexShrink:0}}/>}
                    <span>{testResult.message}</span>
                  </div>
                </div>
              )}
            </div>
            <div className="modal-footer">
              <button className="btn" onClick={testConnection} disabled={testing}>
                <Plug size={14}/> {testing ? 'Testing...' : 'Test Connection'}
              </button>
              <div className="modal-footer-right">
                <button className="btn ghost" onClick={() => setShowConnModal(false)}>Cancel</button>
                <button className="btn primary" onClick={saveConnection} disabled={savingConn}>
                  <Save size={14}/> {savingConn ? 'Saving...' : 'Save Connection'}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Import Modal */}
      {showImport && (
        <div className="modal-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) setShowImport(false); }}>
          <div className="modal" style={{width:'min(760px, 100%)'}}>
            <div className="modal-header">
              <div>
                <h2>Import Data</h2>
                <p>Import CSV or JSON rows into a table in the active SQL connection.</p>
              </div>
              <button className="icon-btn" onClick={() => setShowImport(false)}><X size={18}/></button>
            </div>
            <div className="modal-body">
              <div className="field-row-3">
                <div className="field">
                  <label>Table name</label>
                  <input className="input mono" placeholder="users" value={importTable} onChange={e => setImportTable(e.target.value)} />
                </div>
                <div className="field">
                  <label>Schema (optional)</label>
                  <input className="input mono" placeholder="public" value={importSchema} onChange={e => setImportSchema(e.target.value)} />
                </div>
                <div className="field">
                  <label>Format</label>
                  <select className="select" value={importFormat} onChange={e => setImportFormat(e.target.value as any)}>
                    <option value="csv">CSV</option>
                    <option value="json">JSON</option>
                  </select>
                </div>
              </div>
              <div className="field">
                <label>Data</label>
                <textarea className="textarea" rows={14} placeholder={importFormat === 'csv' ? 'id,name,email\n1,Ada,ada@example.com' : '[{"id":1,"name":"Ada"}]'} value={importContent} onChange={e => setImportContent(e.target.value)} />
              </div>
              <div className="form-hint">For CSV, the first row must be headers. JSON must be an array of objects. Import runs as individual INSERT statements (MVP).</div>
            </div>
            <div className="modal-footer">
              <div />
              <div className="modal-footer-right">
                <button className="btn ghost" onClick={() => setShowImport(false)}>Cancel</button>
                <button className="btn primary" onClick={handleImport} disabled={importing}><Upload size={14}/> {importing ? 'Importing...' : 'Import'}</button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Toasts */}
      <div className="toast-stack">
        {toasts.map(t => (
          <div key={t.id} className={`toast ${t.kind}`} onClick={() => setToasts(prev => prev.filter(x => x.id !== t.id))}>
            {t.kind === 'error' ? <AlertCircle size={15}/> : t.kind === 'success' ? <CheckCircle2 size={15}/> : <Terminal size={15}/>}
            <span>{t.message}</span>
          </div>
        ))}
      </div>

      {/* Keyboard Shortcuts */}
      {showShortcuts && (
        <div className="modal-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) setShowShortcuts(false); }}>
          <div className="modal shortcuts-modal">
            <div className="modal-header">
              <div>
                <h2>Keyboard shortcuts</h2>
                <p>Move faster without leaving the keyboard.</p>
              </div>
              <button className="icon-btn" onClick={() => setShowShortcuts(false)}><X size={18}/></button>
            </div>
            <div className="modal-body">
              {[
                ['Run query', 'Ctrl / ⌘ + Enter'],
                ['New query tab', 'Ctrl / ⌘ + N'],
                ['Command palette', 'Ctrl / ⌘ + K'],
                ['Toggle sidebar', 'Ctrl / ⌘ + B'],
                ['Cycle theme', 'Ctrl / ⌘ + Shift + L'],
                ['Show shortcuts', '?'],
                ['Close dialog', 'Esc'],
                ['Sort results column', 'Click column header'],
                ['Copy a result row', 'Row copy button'],
              ].map(([label, keys]) => (
                <div key={label} className="shortcut-row">
                  <span>{label}</span>
                  <span className="kbd">{keys}</span>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}

      {showSettings && (
        <div className="modal-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) setShowSettings(false); }}>
          <div className="modal" style={{width: 620}}>
            <div className="modal-header">
              <div>
                <h2>Settings</h2>
                <p>Local app details and workspace info.</p>
              </div>
              <button className="icon-btn" onClick={() => setShowSettings(false)}><X size={18}/></button>
            </div>
            <div className="modal-body">
              <div className="settings-grid">
                <div className="settings-row"><span className="label">App</span><span className="value">QueryForge {appVersion ? `v${appVersion}` : ''}</span></div>
                <div className="settings-row"><span className="label">Theme</span>
                  <select className="input" style={{width:180,height:32}} value={theme} onChange={e=>setTheme(e.target.value as any)}>
                    {THEMES.map(t => <option key={t.value} value={t.value}>{t.label} — {t.note}</option>)}
                  </select>
                </div>
                <div className="settings-row"><span className="label">Data directory</span><span className="value mono" title={workspaceDir}>{workspaceDir || '—'}</span></div>
                <div className="settings-row"><span className="label">Connections</span><span className="value">{connections.length}</span></div>
                <div className="settings-row"><span className="label">Active sessions</span><span className="value">{Object.keys(sessions).length}</span></div>
                <div className="settings-row"><span className="label">Backend</span><span className="value">{import.meta.env.VITE_QF_API_BASE || 'Embedded local Rust server'}</span></div>
                <div className="settings-row"><span className="label">API address</span>
                  <input className="input mono" style={{width:280}} placeholder="http://host:8787/api" value={apiBaseOverride} onChange={e => setApiBaseOverride(e.target.value)} />
                </div>
                <div className="muted small" style={{marginTop:-8}}>Mobile builds connect to a self-hosted qf-server. Save a URL here to override the embedded default, then reload.</div>
              </div>

              <div className="settings-section" style={{marginTop:16}}>
                <div className="section-title">Editor</div>
                <div className="settings-grid">
                  <div className="settings-row"><span className="label">Font size</span>
                    <select className="input" style={{width:120,height:32}} value={String(editorFontSize)} onChange={e=>setEditorFontSize(Number(e.target.value))}>
                      {[12,13,14,15,16,18].map(n => <option key={n} value={n}>{n}px</option>)}
                    </select>
                  </div>
                  <div className="settings-row"><span className="label">Word wrap</span>
                    <label className="check" style={{margin:0}}><input type="checkbox" checked={editorWordWrap} onChange={e=>setEditorWordWrap(e.target.checked)} /> Enabled</label>
                  </div>
                  <div className="settings-row"><span className="label">Minimap</span>
                    <label className="check" style={{margin:0}}><input type="checkbox" checked={editorMinimap} onChange={e=>setEditorMinimap(e.target.checked)} /> Enabled</label>
                  </div>
                </div>
              </div>

              <div className="settings-section" style={{marginTop:16}}>
                <div className="section-title">Web / Self-host</div>
                <div className="muted small" style={{lineHeight:1.7}}>
                  <div><b style={{color:'var(--text)'}}>Desktop:</b> download the installer from GitHub Releases (recommended for local DBs).</div>
                  <div style={{marginTop:6}}><b style={{color:'var(--text)'}}>Web (self-host):</b> run the Rust server and open its URL. It serves the built frontend and API from one port.</div>
                  <div style={{marginTop:6}} className="mono">cargo run -p qf-server  # then open http://127.0.0.1:8787</div>
                  <div style={{marginTop:6}}>For remote access, put it behind HTTPS + auth (VPN/reverse proxy). Do not expose an unauthenticated DB client to the public internet.</div>
                </div>
              </div>

              <div className="muted small" style={{marginTop:14, lineHeight:1.6}}>
                Credentials are stored locally and encrypted at rest. Passwords are never written to logs.
              </div>
              <div className="modal-footer" style={{paddingLeft:0,paddingRight:0,paddingBottom:0}}>
                <button className="btn" onClick={() => { setShowSettings(false); setShowShortcuts(true); }}><Keyboard size={14}/> Shortcuts</button>
                <button className="btn primary" onClick={() => {
                  const v = apiBaseOverride.trim().replace(/\/$/, '');
                  if (v) localStorage.setItem('qf.api.base', v); else localStorage.removeItem('qf.api.base');
                  setShowSettings(false);
                  if (v) window.location.reload();
                }}>Done</button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Command Palette */}
      {paletteOpen && (
        <div className="palette-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) setPaletteOpen(false); }}>
          <div className="palette">
            <div className="palette-input-wrap">
              <Search size={16} color="var(--text-muted)" />
              <input autoFocus placeholder="Type a command..." value={paletteQuery} onChange={e => setPaletteQuery(e.target.value)} />
              <span className="kbd">Esc</span>
            </div>
            <div className="palette-list">
              {paletteItems.length === 0 && <div className="palette-empty">No matching commands.</div>}
              {paletteItems.map(item => (
                <div key={item.id} className="palette-item" onClick={() => { item.action(); setPaletteOpen(false); }}>
                  <span className="p-label">{item.label}</span>
                  {item.meta && <span className="p-meta">{item.meta}</span>}
                </div>
              ))}
            </div>
          </div>
        </div>
      )}
      </div>
    </>
  );
}

function quoteIdent(driver: string | undefined, name: string): string {
  if (driver === 'mysql' || driver === 'mariadb') return '`' + name.replace(/`/g, '``') + '`';
  return '"' + name.replace(/"/g, '""') + '"';
}

function ZapIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"></polygon>
    </svg>
  );
}
