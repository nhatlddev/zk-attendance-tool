import { useState, type ReactNode } from 'react';
import { Button, Layout, Menu, Space, Typography, theme as antTheme } from 'antd';
import { BookOutlined, ClockCircleFilled, DashboardOutlined, DesktopOutlined, MenuFoldOutlined, MenuUnfoldOutlined, ScheduleOutlined, SettingOutlined, TeamOutlined, ThunderboltOutlined } from '@ant-design/icons';
import { useAuth } from '../auth/AuthContext'; import { useI18n } from '../i18n';
import { LanguageMenu, ThemeMenu, UserMenu } from './HeaderControls';
export type Page = 'overview' | 'devices' | 'live' | 'attendance' | 'employees' | 'admin' | 'docs';
export type ThemeMode = 'system' | 'light' | 'dark';
interface Props { page: Page; setPage: (p: Page) => void; prefetch: (p: Page) => void; theme: ThemeMode; setTheme: (t: ThemeMode) => void; children: ReactNode }
export default function AppLayout({ page, setPage, prefetch, theme, setTheme, children }: Props) {
  const { t } = useI18n(); const auth = useAuth(); const [collapsed, setCollapsed] = useState(false);
  const { token } = antTheme.useToken();
  const item = (key: Page, icon: ReactNode, label: string) => ({
    key, icon, label: <span onMouseEnter={() => prefetch(key)} onFocus={() => prefetch(key)}>{label}</span>,
  });
  const items = [
    item('overview', <DashboardOutlined />, t('navOverview')),
    item('devices', <DesktopOutlined />, t('navDevices')),
    item('live', <ThunderboltOutlined />, t('navLive')),
    item('attendance', <ScheduleOutlined />, t('navAttendance')),
    item('employees', <TeamOutlined />, t('navEmployees')),
    ...(auth.me?.role === 'admin' ? [item('admin', <SettingOutlined />, t('navAdmin'))] : []),
    item('docs', <BookOutlined />, t('navDocs')),
  ];
  return <Layout className="app-shell">
    <Layout.Sider collapsible collapsed={collapsed} trigger={null} breakpoint="lg" width={240} className="app-sider">
      <div className="brand">
        <span className="brand-mark"><ClockCircleFilled /></span>
        {!collapsed && <span className="brand-text">{t('appName')}<small>{t('tagline')}</small></span>}
      </div>
      <Menu theme="dark" mode="inline" selectedKeys={[page]} items={items} onClick={(e) => setPage(e.key as Page)} />
    </Layout.Sider>
    <Layout className="app-main">
      <Layout.Header className="app-header" style={{ background: token.colorBgContainer }}>
        <Space>
          <Button type="text" icon={collapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />} onClick={() => setCollapsed(!collapsed)} />
          <Typography.Text strong className="header-title">{t(`nav${page[0].toUpperCase()}${page.slice(1)}`)}</Typography.Text>
        </Space>
        <Space size={4}><LanguageMenu /><ThemeMenu theme={theme} setTheme={setTheme} /><UserMenu /></Space>
      </Layout.Header>
      <Layout.Content className="app-content">{children}</Layout.Content>
    </Layout></Layout>;
}
