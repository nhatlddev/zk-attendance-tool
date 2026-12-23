import { useMemo, useState, type ReactNode } from 'react';
import { App as AntApp, ConfigProvider, theme as antTheme } from 'antd';
import viVN from 'antd/locale/vi_VN';
import enUS from 'antd/locale/en_US';
import zhCN from 'antd/locale/zh_CN';
import zhTW from 'antd/locale/zh_TW';
import { QueryClientProvider } from '@tanstack/react-query';
import AuthProvider from '../features/auth/AuthProvider';
import PreferencesProvider from '../i18n/PreferencesProvider';
import { usePreferences } from '../i18n/PreferencesContext';
import { createQueryClient } from './queryClient';

const antdLocales = { vi: viVN, en: enUS, 'zh-CN': zhCN, 'zh-TW': zhTW };

function ThemedApp({ children }: { children: ReactNode }) {
  const { lang, dark } = usePreferences();
  const theme = useMemo(
    () => ({
      algorithm: dark ? antTheme.darkAlgorithm : antTheme.defaultAlgorithm,
      token: { colorPrimary: '#1668dc', borderRadius: 10 },
    }),
    [dark],
  );
  return (
    <ConfigProvider locale={antdLocales[lang]} theme={theme}>
      <AntApp>
        <AuthProvider>{children}</AuthProvider>
      </AntApp>
    </ConfigProvider>
  );
}

/**
 * Provider composition root, outermost first:
 * server state (React Query) -> preferences/i18n -> AntD theme ->
 * auth session. Auth sits inside QueryClient so login/logout can
 * clear the server-state cache.
 */
export default function Providers({ children }: { children: ReactNode }) {
  const [queryClient] = useState(createQueryClient);
  return (
    <QueryClientProvider client={queryClient}>
      <PreferencesProvider>
        <ThemedApp>{children}</ThemedApp>
      </PreferencesProvider>
    </QueryClientProvider>
  );
}
