import { useEffect, useState } from 'react';
import { Alert, Button, Card, Form, Input, Space, Typography, App } from 'antd';
import { KeyOutlined, LockOutlined, LogoutOutlined, UserAddOutlined, UserOutlined } from '@ant-design/icons';
import { api, getApiKey, setApiKey } from '../../api/client';
import { useAuth } from '../../auth/AuthContext'; import { useI18n } from '../../i18n';
export default function DocsAuth() {
  const { td, tc } = useI18n(); const auth = useAuth(); const { message } = App.useApp();
  const [health, setHealth] = useState(''); const [key, setKey] = useState(getApiKey());
  const check = async () => { try { const d = await api<{ status: string; version: string }>('/health'); setHealth(`${td('healthOk')} · v${d.version}`); }
    catch (e) { setHealth((e as Error).message); } };
  useEffect(() => { void check(); }, [auth.me, key]);
  const submit = async (v: { username: string; password: string }, setup: boolean) => {
    try { await (setup ? auth.setup(v.username, v.password) : auth.login(v.username, v.password)); void message.success(tc('copied') === 'Copied' ? 'OK' : 'OK'); }
    catch (e) { void message.error((e as Error).message); } };
  return <Card title={td('account')}><Space direction="vertical" style={{ width: '100%' }}>
    <Typography.Text type="secondary">{td('baseUrl')}: {location.origin} · {health}</Typography.Text>
    {auth.me ? <Space wrap><Typography.Text>{td('loggedInAs').replace('{user}', auth.me.user?.username || auth.me.actor).replace('{role}', auth.me.role)}</Typography.Text>
      <Button icon={<LogoutOutlined />} onClick={() => void auth.logout()}>{td('logout')}</Button></Space>
    : <><Typography.Paragraph type="secondary">{td('accountHint')}</Typography.Paragraph>
      <Form layout="inline" onFinish={(v) => void submit(v, false)}>
        <Form.Item name="username" rules={[{ required: true }]}><Input prefix={<UserOutlined />} placeholder={td('username')} /></Form.Item>
        <Form.Item name="password" rules={[{ required: true }]}><Input.Password prefix={<LockOutlined />} placeholder={td('password')} /></Form.Item>
        <Space><Button type="primary" htmlType="submit">{td('login')}</Button>
        <Button icon={<UserAddOutlined />} onClick={(e) => { const f = (e.target as HTMLElement).closest('form'); if (f) { const fd = new FormData(f); void submit({ username: String(fd.get('username') || ''), password: String(fd.get('password') || '') }, true); } }}>{td('setupAdmin')}</Button></Space>
      </Form></>}
    <div><Typography.Text strong>{tc('apiKey')}</Typography.Text>
      <Input.Password prefix={<KeyOutlined />} value={key} placeholder={td('apiKeyPlaceholder')} onChange={(e) => { setKey(e.target.value); setApiKey(e.target.value); }} />
      <div className="guide-html" dangerouslySetInnerHTML={{ __html: td('apiKeyHint') }} /></div>
    <Alert type="info" showIcon message={<a href="/openapi.json" target="_blank" rel="noreferrer">{tc('openApi')}</a>} />
  </Space></Card>;
}
