import { useState } from 'react';
import { Button, Card, Form, Input, Space, Typography, App } from 'antd';
import { ClockCircleFilled, LockOutlined, LoginOutlined, UserOutlined } from '@ant-design/icons';
import { useAuth } from '../auth/AuthContext';
import { useI18n } from '../i18n';
import { LanguageMenu, ThemeMenu } from '../components/HeaderControls';
import type { ThemeMode } from '../components/AppLayout';

// Plain login. First run never lands here: when no account exists
// the setup wizard (pages/Setup) is shown instead, driven by
// GET /api/v1/auth/setup-status.
export default function Login({ theme, setTheme }: { theme: ThemeMode; setTheme: (t: ThemeMode) => void }) {
  const { t } = useI18n(); const auth = useAuth(); const { message } = App.useApp();
  const [busy, setBusy] = useState(false);
  const submit = async (v: { username: string; password: string }) => {
    setBusy(true);
    try { await auth.login(v.username, v.password); }
    catch (e) { void message.error((e as Error).message); } finally { setBusy(false); }
  };
  return <div className="login-wrap">
    <Space className="login-controls"><LanguageMenu /><ThemeMenu theme={theme} setTheme={setTheme} /></Space>
    <Card className="login-card">
      <div className="login-brand">
        <span className="brand-mark"><ClockCircleFilled /></span>
        <Typography.Title level={2} style={{ margin: 0 }}>{t('welcomeBack')}</Typography.Title>
        <Typography.Text type="secondary">{t('appName')} · {t('tagline')}</Typography.Text>
        <Typography.Paragraph type="secondary" style={{ marginTop: 8 }}>{t('loginHint')}</Typography.Paragraph>
      </div>
      <Form layout="vertical" onFinish={(v) => void submit(v)}>
        <Form.Item name="username" label={t('username')} rules={[{ required: true }]}><Input prefix={<UserOutlined />} autoComplete="username" size="large" /></Form.Item>
        <Form.Item name="password" label={t('password')} rules={[{ required: true }]}>
          <Input.Password prefix={<LockOutlined />} autoComplete="current-password" size="large" /></Form.Item>
        <Button type="primary" htmlType="submit" block size="large" loading={busy}
          icon={<LoginOutlined />}>{t('login')}</Button>
      </Form>
    </Card></div>;
}
