import { useState } from 'react';
import { Alert, App, Button, Card, Form, Input, Popconfirm, Select, Space, Table, Tag, Typography } from 'antd';
import { DeleteOutlined, KeyOutlined, PlusOutlined } from '@ant-design/icons';
import { useI18n } from '../../../i18n';
import TimestampText from '../../../shared/components/TimestampText';
import { useTablePagination } from '../../../shared/lib/pagination';
import type { Role } from '../../auth/types';
import { useApiKeys, useCreateApiKey, useRevokeApiKey } from '../hooks';
import type { ApiKey } from '../types';

export default function ApiKeysPanel() {
  const { t } = useI18n();
  const { message } = App.useApp();
  const apiKeys = useApiKeys();
  const pagination = useTablePagination(t);
  const createKey = useCreateApiKey();
  const revokeKey = useRevokeApiKey();
  // The plaintext key is shown once; it is local UI state, never cached.
  const [shownKey, setShownKey] = useState('');

  const onCreate = (values: { name: string; role: Role }) =>
    createKey.mutate(values, {
      onSuccess: setShownKey,
      onError: (error) => void message.error(error.message),
    });
  const onRevoke = (id: number) =>
    revokeKey.mutate(id, { onError: (error) => void message.error(error.message) });

  return (
    <Card title={<><KeyOutlined className="card-title-icon" />{t('apiKeys')}</>}>
      <Space direction="vertical" style={{ width: '100%' }}>
        {shownKey && (
          <Alert
            type="warning"
            showIcon
            message={t('keyShownOnce')}
            description={
              <Typography.Text code copyable>
                {shownKey}
              </Typography.Text>
            }
            closable
            onClose={() => setShownKey('')}
          />
        )}
        <Form layout="inline" onFinish={onCreate}>
          <Form.Item name="name" rules={[{ required: true }]}>
            <Input prefix={<KeyOutlined />} placeholder={t('keyName')} />
          </Form.Item>
          <Form.Item name="role" initialValue="viewer">
            <Select
              style={{ width: 120 }}
              options={[
                { value: 'viewer', label: t('roleViewer') },
                { value: 'admin', label: t('roleAdmin') },
              ]}
            />
          </Form.Item>
          <Button type="primary" htmlType="submit" icon={<PlusOutlined />} loading={createKey.isPending}>
            {t('createKey')}
          </Button>
        </Form>
        <Table<ApiKey>
          rowKey="id"
          loading={apiKeys.isPending}
          dataSource={apiKeys.data ?? []}
          pagination={pagination.paginationProps()}
          columns={[
            { title: t('colName'), dataIndex: 'name' },
            { title: t('role'), dataIndex: 'role' },
            { title: t('createdAt'), render: (_, r) => <TimestampText value={r.created_at} /> },
            { title: t('lastUsed'), render: (_, r) => <TimestampText value={r.last_used_at} /> },
            {
              title: t('colStatus'),
              render: (_, r) =>
                r.revoked ? <Tag color="red">{t('revoked')}</Tag> : <Tag color="green">{t('active')}</Tag>,
            },
            {
              title: t('colActions'),
              render: (_, r) =>
                !r.revoked && (
                  <Popconfirm title={t('confirmDelete')} onConfirm={() => onRevoke(r.id)}>
                    <Button danger size="small" icon={<DeleteOutlined />}>
                      {t('revoke')}
                    </Button>
                  </Popconfirm>
                ),
            },
          ]}
        />
      </Space>
    </Card>
  );
}
