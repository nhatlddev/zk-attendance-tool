import { useCallback, useEffect, useState } from 'react';
import { Alert, Button, Card, Form, Input, Popconfirm, Select, Space, Table, Tag, Typography, App } from 'antd';
import { DeleteOutlined, KeyOutlined, PlusOutlined } from '@ant-design/icons';
import { api } from '../../api/client'; import type { ApiKey, Role } from '../../api/types'; import { useI18n } from '../../i18n';
export default function ApiKeysPanel() {
  const { t } = useI18n(); const { message } = App.useApp(); const [rows, setRows] = useState<ApiKey[]>([]); const [shown, setShown] = useState('');
  const load = useCallback(async () => setRows((await api<{ api_keys: ApiKey[] }>('/api/v1/api-keys')).api_keys), []);
  useEffect(() => { void load().catch((e: Error) => message.error(e.message)); }, [load, message]);
  const create = async (v: { name: string; role: Role }) => {
    try { const d = await api<{ key: string }>('/api/v1/api-keys', { method: 'POST', body: JSON.stringify(v) }); setShown(d.key); await load(); }
    catch (e) { void message.error((e as Error).message); } };
  const revoke = async (id: number) => { try { await api(`/api/v1/api-keys/${id}`, { method: 'DELETE' }); await load(); } catch (e) { void message.error((e as Error).message); } };
  return <Card title={<><KeyOutlined className="card-title-icon" />{t('apiKeys')}</>}><Space direction="vertical" style={{ width: '100%' }}>
    {shown && <Alert type="warning" showIcon message={t('keyShownOnce')} description={<Typography.Text code copyable>{shown}</Typography.Text>} closable onClose={() => setShown('')} />}
    <Form layout="inline" onFinish={(v) => void create(v)}>
      <Form.Item name="name" rules={[{ required: true }]}><Input prefix={<KeyOutlined />} placeholder={t('keyName')} /></Form.Item>
      <Form.Item name="role" initialValue="viewer"><Select style={{ width: 120 }} options={[{ value: 'viewer', label: t('roleViewer') }, { value: 'admin', label: t('roleAdmin') }]} /></Form.Item>
      <Button type="primary" htmlType="submit" icon={<PlusOutlined />}>{t('createKey')}</Button></Form>
    <Table rowKey="id" dataSource={rows} pagination={false} columns={[
      { title: t('colName'), dataIndex: 'name' }, { title: t('role'), dataIndex: 'role' },
      { title: t('createdAt'), dataIndex: 'created_at' }, { title: t('lastUsed'), dataIndex: 'last_used_at' },
      { title: t('colStatus'), render: (_: unknown, r: ApiKey) => r.revoked ? <Tag color="red">{t('revoked')}</Tag> : <Tag color="green">{t('active')}</Tag> },
      { title: t('colActions'), render: (_: unknown, r: ApiKey) => !r.revoked && <Popconfirm title={t('confirmDelete')} onConfirm={() => void revoke(r.id)}><Button danger size="small" icon={<DeleteOutlined />}>{t('revoke')}</Button></Popconfirm> }]} />
  </Space></Card>;
}
