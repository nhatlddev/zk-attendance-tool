import { Avatar, Button, Dropdown, Space, Tag, Tooltip } from 'antd';
import { BulbOutlined, CheckOutlined, DownOutlined, GlobalOutlined, LogoutOutlined, MoonOutlined, SunOutlined, UserOutlined } from '@ant-design/icons';
import { useAuth } from '../auth/AuthContext';
import { useI18n, type Lang } from '../i18n';
import type { ThemeMode } from './AppLayout';

const LANGS: { value: Lang; label: string }[] = [
  { value: 'vi', label: 'Tiếng Việt' }, { value: 'en', label: 'English' },
  { value: 'zh-CN', label: '简体中文' }, { value: 'zh-TW', label: '繁體中文' },
];

export function LanguageMenu() {
  const { t, lang, setLang } = useI18n();
  const current = LANGS.find((l) => l.value === lang);
  return <Dropdown trigger={['click']} menu={{
    selectable: true, selectedKeys: [lang],
    items: LANGS.map((l) => ({ key: l.value, label: l.label, icon: l.value === lang ? <CheckOutlined /> : <span style={{ width: 14 }} /> })),
    onClick: (e) => setLang(e.key as Lang),
  }}>
    <Tooltip title={t('language')}><Button type="text" icon={<GlobalOutlined />} aria-label={t('language')}>
      <span className="header-lang-label">{current?.label}</span><DownOutlined style={{ fontSize: 10 }} />
    </Button></Tooltip>
  </Dropdown>;
}

export function ThemeMenu({ theme, setTheme }: { theme: ThemeMode; setTheme: (t: ThemeMode) => void }) {
  const { tc } = useI18n();
  const icon = theme === 'dark' ? <MoonOutlined /> : theme === 'light' ? <SunOutlined /> : <BulbOutlined />;
  return <Dropdown trigger={['click']} menu={{
    selectable: true, selectedKeys: [theme],
    items: [
      { key: 'system', icon: <BulbOutlined />, label: tc('system') },
      { key: 'light', icon: <SunOutlined />, label: tc('light') },
      { key: 'dark', icon: <MoonOutlined />, label: tc('dark') },
    ],
    onClick: (e) => setTheme(e.key as ThemeMode),
  }}>
    <Tooltip title={tc('theme')}><Button type="text" icon={icon} aria-label={tc('theme')} /></Tooltip>
  </Dropdown>;
}

export function UserMenu() {
  const { t } = useI18n(); const auth = useAuth();
  if (!auth.me) return null;
  const name = auth.me.user?.username || auth.me.actor;
  return <Dropdown trigger={['click']} menu={{
    items: [
      { key: 'who', disabled: true, icon: <UserOutlined />, label: <Space>{name}<Tag color={auth.me.role === 'admin' ? 'blue' : 'default'}>{auth.me.role}</Tag></Space> },
      { type: 'divider' },
      { key: 'logout', icon: <LogoutOutlined />, label: t('logout'), onClick: () => void auth.logout() },
    ],
  }}>
    <Button type="text" className="user-menu-btn" aria-label={name}>
      <Avatar size="small" className="user-avatar">{name.slice(0, 1).toUpperCase()}</Avatar>
      <span className="header-user-name">{name}</span>
      <Tag color={auth.me.role === 'admin' ? 'blue' : 'default'} style={{ marginInlineEnd: 0 }}>{auth.me.role}</Tag>
      <DownOutlined style={{ fontSize: 10 }} />
    </Button>
  </Dropdown>;
}
