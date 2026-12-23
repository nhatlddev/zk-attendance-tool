import { startTransition, Suspense, useCallback, useEffect, useState } from 'react';
import { Spin } from 'antd';
import { useAuth } from '../features/auth/AuthContext';
import DelayedFallback from '../shared/components/DelayedFallback';
import AppLayout from './AppLayout';
import {
  AdminPage,
  AttendancePage,
  DevicesPage,
  DocsPage,
  EmployeesPage,
  LivePage,
  LoginPage,
  OverviewPage,
  SetupPage,
  prefetchAllRoutes,
  prefetchRoute,
  type Page,
} from './pageRegistry';

const pageFromLocation = (): Page => (location.pathname === '/docs' ? 'docs' : 'overview');

/**
 * App shell: routing state (current page) is local UI state;
 * session/preferences/server data live in their providers.
 */
export default function App() {
  const auth = useAuth();
  const [page, setPageState] = useState<Page>(pageFromLocation);
  const [liveIp, setLiveIp] = useState('');

  // Warm every page chunk while idle so first tab switch never
  // waits on the network (the old loading-flash bug).
  useEffect(() => {
    if ('requestIdleCallback' in window) {
      const id = requestIdleCallback(prefetchAllRoutes, { timeout: 2000 });
      return () => cancelIdleCallback(id);
    }
    const id = setTimeout(prefetchAllRoutes, 300);
    return () => clearTimeout(id);
  }, []);

  const setPage = useCallback((next: Page) => {
    prefetchRoute(next);
    // Keep the current page visible until the next chunk is ready.
    startTransition(() => setPageState(next));
    history.pushState(null, '', next === 'docs' ? '/docs' : '/');
  }, []);

  useEffect(() => {
    const onPop = () => startTransition(() => setPageState(pageFromLocation()));
    addEventListener('popstate', onPop);
    return () => removeEventListener('popstate', onPop);
  }, []);

  if (auth.loading) {
    return (
      <div className="center">
        <Spin size="large" />
      </div>
    );
  }

  if (!auth.me && page !== 'docs') {
    return (
      <Suspense fallback={<DelayedFallback />}>
        {auth.needsSetup || auth.state.status === 'setupDone' ? <SetupPage /> : <LoginPage />}
      </Suspense>
    );
  }

  // Suspense inside layout content only: sider/header never
  // unmount or flash while a page chunk loads.
  return (
    <AppLayout page={page} setPage={setPage} prefetch={prefetchRoute}>
      <Suspense fallback={<DelayedFallback />}>
        {page === 'overview' && <OverviewPage />}
        {page === 'devices' && (
          <DevicesPage
            goLive={(ip: string) => {
              setLiveIp(ip);
              setPage('live');
            }}
          />
        )}
        {page === 'live' && <LivePage key={liveIp} initialIp={liveIp} />}
        {page === 'attendance' && <AttendancePage />}
        {page === 'employees' && <EmployeesPage />}
        {page === 'admin' && auth.me?.role === 'admin' && <AdminPage />}
        {page === 'docs' && <DocsPage />}
      </Suspense>
    </AppLayout>
  );
}
