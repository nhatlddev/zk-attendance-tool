import { lazy, startTransition, Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { App as AntApp, ConfigProvider, Spin, theme as antTheme } from 'antd';
import viVN from 'antd/locale/vi_VN'; import enUS from 'antd/locale/en_US'; import zhCN from 'antd/locale/zh_CN'; import zhTW from 'antd/locale/zh_TW';
import { AuthProvider, useAuth } from './auth/AuthContext';
import { detectLang, I18nContext, makeI18n, type Lang } from './i18n';
import AppLayout, { type Page, type ThemeMode } from './components/AppLayout';
import DelayedFallback from './components/DelayedFallback';
const loaders = {
  login: () => import('./pages/Login'), setup: () => import('./pages/Setup'), overview: () => import('./pages/Overview'),
  devices: () => import('./pages/Devices'), live: () => import('./components/LiveFeed'),
  attendance: () => import('./pages/Attendance'), employees: () => import('./pages/Employees'),
  admin: () => import('./pages/Admin'), docs: () => import('./pages/Docs'),
} as const;
const Login = lazy(loaders.login); const Setup = lazy(loaders.setup); const Overview = lazy(loaders.overview);
const Devices = lazy(loaders.devices); const LiveFeed = lazy(loaders.live);
const Attendance = lazy(loaders.attendance); const Employees = lazy(loaders.employees);
const Admin = lazy(loaders.admin); const Docs = lazy(loaders.docs);
const antdLocales = { vi: viVN, en: enUS, 'zh-CN': zhCN, 'zh-TW': zhTW };
function Shell({ theme, setTheme }: { theme: ThemeMode; setTheme: (t: ThemeMode) => void }) {
  const auth = useAuth();
  const [page, setPageState] = useState<Page>(location.pathname === '/docs' ? 'docs' : 'overview');
  const [liveIp, setLiveIp] = useState('');
  const prefetched = useRef(new Set<string>());
  const prefetch = useCallback((p: Page | 'login' | 'setup') => {
    if (prefetched.current.has(p)) return;
    prefetched.current.add(p);
    void loaders[p]().catch(() => prefetched.current.delete(p));
  }, []);
  // Warm every page chunk while idle so first tab switch never waits on network.
  useEffect(() => {
    const warm = () => (Object.keys(loaders) as (Page | 'login' | 'setup')[]).forEach(prefetch);
    if ('requestIdleCallback' in window) { const id = requestIdleCallback(warm, { timeout: 2000 }); return () => cancelIdleCallback(id); }
    const id = setTimeout(warm, 300); return () => clearTimeout(id);
  }, [prefetch]);
  const setPage = useCallback((p: Page) => {
    prefetch(p);
    startTransition(() => setPageState(p)); // keep current page visible until next is ready
    history.pushState(null, '', p === 'docs' ? '/docs' : '/');
  }, [prefetch]);
  useEffect(() => { const onPop = () => startTransition(() => setPageState(location.pathname === '/docs' ? 'docs' : 'overview')); addEventListener('popstate', onPop); return () => removeEventListener('popstate', onPop); }, []);
  if (auth.loading) return <div className="center"><Spin size="large" /></div>;
  if (!auth.me && page !== 'docs') return <Suspense fallback={<DelayedFallback />}>
    {auth.needsSetup
      ? <Setup theme={theme} setTheme={setTheme} />
      : <Login theme={theme} setTheme={setTheme} />}
  </Suspense>;
  // Suspense inside layout content only: sider/header never unmount or flash.
  return <AppLayout page={page} setPage={setPage} prefetch={prefetch} theme={theme} setTheme={setTheme}>
    <Suspense fallback={<DelayedFallback />}>
      {page === 'overview' && <Overview />}
      {page === 'devices' && <Devices goLive={(ip) => { setLiveIp(ip); setPage('live'); }} />}
      {page === 'live' && <LiveFeed key={liveIp} initialIp={liveIp} />}
      {page === 'attendance' && <Attendance />}
      {page === 'employees' && <Employees />}
      {page === 'admin' && auth.me?.role === 'admin' && <Admin />}
      {page === 'docs' && <Docs />}
    </Suspense>
  </AppLayout>;
}
export default function App() {
  const [lang, setLangState] = useState<Lang>(detectLang());
  const [mode, setMode] = useState<ThemeMode>((localStorage.getItem('zk-theme') as ThemeMode) || 'system');
  const [systemDark, setSystemDark] = useState(matchMedia('(prefers-color-scheme: dark)').matches);
  useEffect(() => { const mq = matchMedia('(prefers-color-scheme: dark)'); const fn = () => setSystemDark(mq.matches); mq.addEventListener('change', fn); return () => mq.removeEventListener('change', fn); }, []);
  const setTheme = (t: ThemeMode) => { localStorage.setItem('zk-theme', t); setMode(t); };
  // Keep <html lang> in sync for accessibility; translate="no" in
  // index.html stays, so browser auto-translate never mangles the UI.
  useEffect(() => { document.documentElement.lang = lang; }, [lang]);
  const i18n = useMemo(() => makeI18n(lang, (l) => { localStorage.setItem('zk-lang', l); setLangState(l); }), [lang]);
  const dark = mode === 'dark' || (mode === 'system' && systemDark);
  return <I18nContext.Provider value={i18n}>
    <ConfigProvider locale={antdLocales[lang]} theme={{ algorithm: dark ? antTheme.darkAlgorithm : antTheme.defaultAlgorithm, token: { colorPrimary: '#1668dc', borderRadius: 10 } }}>
      <AntApp><AuthProvider><Shell theme={mode} setTheme={setTheme} /></AuthProvider></AntApp>
    </ConfigProvider></I18nContext.Provider>;
}
