import { useState } from 'react';
import { Alert, App, Button, Card, Form, Input, Space, Typography } from 'antd';
import { KeyOutlined, LockOutlined, LogoutOutlined, UserAddOutlined, UserOutlined } from '@ant-design/icons';
import { useI18n } from '../../../i18n';
import { getApiKey, setApiKey } from '../../../shared/api/http';
import { useAuth } from '../../auth/AuthContext';
import { useHealth } from '../hooks';

export default function DocsAuth() {
  const { td, tc } = useI18n();
  const auth = useAuth();
  const { message } = App.useApp();
  const [key, setKey] = useState(getApiKey());
  const health = useHealth(auth.me?.actor ?? '', key);
  const healthText = health.data
    ? `${td('healthOk')} · v${health.data.version}`
    : health.error
      ? health.error.message
      : '';

  const submit = async (values: { username: string; password: string }, setup: boolean) => {
    try {
      await (setup
        ? auth.setup(values.username, values.password)
        : auth.login(values.username, values.password));
      void message.success('OK');
    } catch (error) {
      void message.error((error as Error).message);
    }
  };

  return (
    <Card title={td('account')}>
      <Space direction="vertical" style={{ width: '100%' }}>
        <Typography.Text type="secondary">
          {td('baseUrl')}: {location.origin} · {healthText}
        </Typography.Text>
        {auth.me ? (
          <Space wrap>
            <Typography.Text>
              {td('loggedInAs')
                .replace('{user}', auth.me.user?.username || auth.me.actor)
                .replace('{role}', auth.me.role)}
            </Typography.Text>
            <Button icon={<LogoutOutlined />} onClick={() => void auth.logout()}>
              {td('logout')}
            </Button>
          </Space>
        ) : (
          <>
            <Typography.Paragraph type="secondary">{td('accountHint')}</Typography.Paragraph>
            <Form layout="inline" onFinish={(values) => void submit(values, false)}>
              <Form.Item name="username" rules={[{ required: true }]}>
                <Input prefix={<UserOutlined />} placeholder={td('username')} />
              </Form.Item>
              <Form.Item name="password" rules={[{ required: true }]}>
                <Input.Password prefix={<LockOutlined />} placeholder={td('password')} />
              </Form.Item>
              <Space>
                <Button type="primary" htmlType="submit">
                  {td('login')}
                </Button>
                <Button
                  icon={<UserAddOutlined />}
                  onClick={(event) => {
                    const form = (event.target as HTMLElement).closest('form');
                    if (form) {
                      const data = new FormData(form);
                      void submit(
                        {
                          username: String(data.get('username') || ''),
                          password: String(data.get('password') || ''),
                        },
                        true,
                      );
                    }
                  }}
                >
                  {td('setupAdmin')}
                </Button>
              </Space>
            </Form>
          </>
        )}
        <div>
          <Typography.Text strong>{tc('apiKey')}</Typography.Text>
          <Input.Password
            prefix={<KeyOutlined />}
            value={key}
            placeholder={td('apiKeyPlaceholder')}
            onChange={(event) => {
              setKey(event.target.value);
              setApiKey(event.target.value);
            }}
          />
          <div className="guide-html" dangerouslySetInnerHTML={{ __html: td('apiKeyHint') }} />
        </div>
        <Alert
          type="info"
          showIcon
          message={
            <a href="/openapi.json" target="_blank" rel="noreferrer">
              {tc('openApi')}
            </a>
          }
        />
      </Space>
    </Card>
  );
}
