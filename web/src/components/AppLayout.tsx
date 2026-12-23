import { useState, type ReactNode } from 'react';
import { Button, Layout, Menu, Segmented, Select, Space, Typography } from 'antd';
import { DashboardOutlined, DesktopOutlined, ThunderboltOutlined, ScheduleOutlined, TeamOutlined, SettingOutlined, BookOutlined, LogoutOutlined, MenuFoldOutlined, MenuUnfoldOutlined } from '@ant-design/icons';
import { useAuth } from '../auth/AuthContext'; import { useI18n, type Lang } from '../i18n';
export type Page = 'overview' | 'devices' | 'live' | 'attendance' | 'employees' | 'admin' | 'docs';
export type ThemeMode = 'system' | 'light' | 'dark';
interface Props { page: Page; setPage: (p: Page) => void; theme: ThemeMode; setTheme: (t: ThemeMode) => void; children: ReactNode }
export default function AppLayout({ page, setPage, theme, setTheme, children }: Props) {
  const { t, tc, lang, setLang } = useI18n(); const auth = useAuth(); const [collapsed, setCollapsed] = useState(false);
  const items = [
    { key: 'overview', icon: <DashboardOutlined />, label: t('navOverview') },
    { key: 'devices', icon: <DesktopOutlined />, label: t('navDevices') },
    { key: 'live', icon: <ThunderboltOutlined />, label: t('navLive') },
    { key: 'attendance', icon: <ScheduleOutlined />, label: t('navAttendance') },
    { key: 'employees', icon: <TeamOutlined />, label: t('navEmployees') },
    ...(auth.me?.role === 'admin' ? [{ key: 'admin', icon: <SettingOutlined />, label: t('navAdmin') }] : []),
    { key: 'docs', icon: <BookOutlined />, label: t('navDocs') },
  ];
  return <Layout style={{ minHeight: '100vh' }}>
    <Layout.Sider collapsible collapsed={collapsed} trigger={null} breakpoint="lg" width={240}>
      <div className="brand">{collapsed ? 'zk' : t('appName')}</div>
      <Menu theme="dark" mode="inline" selectedKeys={[page]} items={items} onClick={(e) => setPage(e.key as Page)} />
    </Layout.Sider>
    <Layout>
      <Layout.Header className="app-header">
        <Space>
          <Button type="text" icon={collapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />} onClick={() => setCollapsed(!collapsed)} />
          <Typography.Text strong>{t('tagline')}</Typography.Text>
        </Space>
        <Space wrap>
          <Segmented value={theme} onChange={(v) => setTheme(v as ThemeMode)}
            options={[{ value: 'system', label: tc('system') }, { value: 'light', label: tc('light') }, { value: 'dark', label: tc('dark') }]} />
          <Select value={lang} onChange={(v: Lang) => setLang(v)} style={{ width: 140 }}
            options={[{ value: 'vi', label: 'Tiếng Việt' }, { value: 'en', label: 'English' }, { value: 'zh-CN', label: '简体中文' }, { value: 'zh-TW', label: '繁體中文' }]} />
          {auth.me && <><Typography.Text>{auth.me.user?.username || auth.me.actor} ({auth.me.role})</Typography.Text>
            <Button icon={<LogoutOutlined />} onClick={() => void auth.logout()}>{t('logout')}</Button></>}
        </Space>
      </Layout.Header>
      <Layout.Content className="app-content">{children}</Layout.Content>
    </Layout></Layout>;
}
