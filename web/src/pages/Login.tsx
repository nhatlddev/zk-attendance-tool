import { useState } from 'react';
import { Button, Card, Form, Input, Space, Typography, App } from 'antd';
import { LockOutlined, UserOutlined } from '@ant-design/icons';
import { useAuth } from '../auth/AuthContext';
import { useI18n } from '../i18n';
export default function Login() {
  const { t } = useI18n(); const auth = useAuth(); const { message } = App.useApp();
  const [setupMode, setSetupMode] = useState(false); const [busy, setBusy] = useState(false);
  const submit = async (v: { username: string; password: string }) => {
    setBusy(true);
    try { await (setupMode ? auth.setup(v.username, v.password) : auth.login(v.username, v.password)); }
    catch (e) { void message.error((e as Error).message); } finally { setBusy(false); }
  };
  return <div className="login-wrap"><Card className="login-card">
    <Typography.Title level={2} style={{ marginBottom: 0 }}>{t('appName')}</Typography.Title>
    <Typography.Paragraph type="secondary">{setupMode ? t('setupHint') : t('loginHint')}</Typography.Paragraph>
    <Form layout="vertical" onFinish={(v) => void submit(v)}>
      <Form.Item name="username" label={t('username')} rules={[{ required: true }]}><Input prefix={<UserOutlined />} autoComplete="username" /></Form.Item>
      <Form.Item name="password" label={t('password')} rules={[{ required: true, min: setupMode ? 8 : undefined }]}>
        <Input.Password prefix={<LockOutlined />} autoComplete={setupMode ? 'new-password' : 'current-password'} /></Form.Item>
      <Button type="primary" htmlType="submit" block loading={busy}>{setupMode ? t('setup') : t('login')}</Button>
    </Form>
    <Space style={{ marginTop: 16 }}><Button type="link" onClick={() => setSetupMode(!setupMode)}>{setupMode ? t('haveAccount') : t('firstRun')}</Button></Space>
  </Card></div>;
}
