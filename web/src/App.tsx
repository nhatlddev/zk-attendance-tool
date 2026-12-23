import { lazy, Suspense, useEffect, useMemo, useState } from 'react';
import { App as AntApp, ConfigProvider, Spin, theme as antTheme } from 'antd';
import viVN from 'antd/locale/vi_VN'; import enUS from 'antd/locale/en_US'; import zhCN from 'antd/locale/zh_CN'; import zhTW from 'antd/locale/zh_TW';
import { AuthProvider, useAuth } from './auth/AuthContext';
import { detectLang, I18nContext, makeI18n, type Lang } from './i18n';
import AppLayout, { type Page, type ThemeMode } from './components/AppLayout';
const Login = lazy(() => import('./pages/Login'));
const Overview = lazy(() => import('./pages/Overview'));
const Devices = lazy(() => import('./pages/Devices'));
const LiveFeed = lazy(() => import('./components/LiveFeed'));
const Attendance = lazy(() => import('./pages/Attendance'));
const Employees = lazy(() => import('./pages/Employees'));
const Admin = lazy(() => import('./pages/Admin'));
const Docs = lazy(() => import('./pages/Docs'));
const antdLocales = { vi: viVN, en: enUS, 'zh-CN': zhCN, 'zh-TW': zhTW };
function Shell({ theme, setTheme }: { theme: ThemeMode; setTheme: (t: ThemeMode) => void }) {
  const auth = useAuth();
  const [page, setPageState] = useState<Page>(location.pathname === '/docs' ? 'docs' : 'overview');
  const [liveIp, setLiveIp] = useState('');
  const setPage = (p: Page) => { setPageState(p); history.pushState(null, '', p === 'docs' ? '/docs' : '/'); };
  useEffect(() => { const onPop = () => setPageState(location.pathname === '/docs' ? 'docs' : 'overview'); addEventListener('popstate', onPop); return () => removeEventListener('popstate', onPop); }, []);
  if (auth.loading) return <div className="center"><Spin size="large" /></div>;
  if (!auth.me && page !== 'docs') return <Suspense fallback={<div className="center"><Spin size="large" /></div>}><Login /></Suspense>;
  return <Suspense fallback={<div className="center"><Spin size="large" /></div>}><AppLayout page={page} setPage={setPage} theme={theme} setTheme={setTheme}>
    {page === 'overview' && <Overview />}
    {page === 'devices' && <Devices goLive={(ip) => { setLiveIp(ip); setPage('live'); }} />}
    {page === 'live' && <LiveFeed key={liveIp} initialIp={liveIp} />}
    {page === 'attendance' && <Attendance />}
    {page === 'employees' && <Employees />}
    {page === 'admin' && auth.me?.role === 'admin' && <Admin />}
    {page === 'docs' && <Docs />}
  </AppLayout></Suspense>;
}
export default function App() {
  const [lang, setLangState] = useState<Lang>(detectLang());
  const [mode, setMode] = useState<ThemeMode>((localStorage.getItem('zk-theme') as ThemeMode) || 'system');
  const [systemDark, setSystemDark] = useState(matchMedia('(prefers-color-scheme: dark)').matches);
  useEffect(() => { const mq = matchMedia('(prefers-color-scheme: dark)'); const fn = () => setSystemDark(mq.matches); mq.addEventListener('change', fn); return () => mq.removeEventListener('change', fn); }, []);
  const setTheme = (t: ThemeMode) => { localStorage.setItem('zk-theme', t); setMode(t); };
  const i18n = useMemo(() => makeI18n(lang, (l) => { localStorage.setItem('zk-lang', l); setLangState(l); }), [lang]);
  const dark = mode === 'dark' || (mode === 'system' && systemDark);
  return <I18nContext.Provider value={i18n}>
    <ConfigProvider locale={antdLocales[lang]} theme={{ algorithm: dark ? antTheme.darkAlgorithm : antTheme.defaultAlgorithm, token: { colorPrimary: '#1668dc', borderRadius: 10 } }}>
      <AntApp><AuthProvider><Shell theme={mode} setTheme={setTheme} /></AuthProvider></AntApp>
    </ConfigProvider></I18nContext.Provider>;
}
