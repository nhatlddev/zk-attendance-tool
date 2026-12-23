import { useCallback, useEffect, useState } from 'react';
import { Button, Card, Form, Input, Popconfirm, Select, Space, Table, Tag, App } from 'antd';
import { DeleteOutlined, LockOutlined, TeamOutlined, UserAddOutlined, UserOutlined } from '@ant-design/icons';
import { api } from '../../api/client'; import type { Account, Role } from '../../api/types'; import { useI18n } from '../../i18n';
export default function UsersPanel() {
  const { t } = useI18n(); const { message } = App.useApp(); const [rows, setRows] = useState<Account[]>([]);
  const load = useCallback(async () => setRows((await api<{ users: Account[] }>('/api/v1/users')).users), []);
  useEffect(() => { void load().catch((e: Error) => message.error(e.message)); }, [load, message]);
  const create = async (v: { username: string; password: string; role: Role }) => {
    try { await api('/api/v1/users', { method: 'POST', body: JSON.stringify(v) }); void message.success(t('done')); await load(); }
    catch (e) { void message.error((e as Error).message); } };
  const del = async (id: number) => { try { await api(`/api/v1/users/${id}`, { method: 'DELETE' }); await load(); } catch (e) { void message.error((e as Error).message); } };
  return <Card title={<><TeamOutlined className="card-title-icon" />{t('users')}</>}><Space direction="vertical" style={{ width: '100%' }}>
    <Form layout="inline" onFinish={(v) => void create(v)}>
      <Form.Item name="username" rules={[{ required: true }]}><Input prefix={<UserOutlined />} placeholder={t('username')} /></Form.Item>
      <Form.Item name="password" rules={[{ required: true, min: 8 }]}><Input.Password prefix={<LockOutlined />} placeholder={t('password')} /></Form.Item>
      <Form.Item name="role" initialValue="viewer"><Select style={{ width: 120 }} options={[{ value: 'viewer', label: t('roleViewer') }, { value: 'admin', label: t('roleAdmin') }]} /></Form.Item>
      <Button type="primary" htmlType="submit" icon={<UserAddOutlined />}>{t('createUser')}</Button></Form>
    <Table rowKey="id" dataSource={rows} pagination={false} columns={[
      { title: t('username'), dataIndex: 'username' },
      { title: t('role'), render: (_: unknown, r: Account) => <Tag color={r.role === 'admin' ? 'blue' : 'default'}>{r.role}</Tag> },
      { title: t('createdAt'), dataIndex: 'created_at' },
      { title: t('colActions'), render: (_: unknown, r: Account) => <Popconfirm title={t('confirmDelete')} onConfirm={() => void del(r.id)}><Button danger size="small" icon={<DeleteOutlined />}>{t('delete')}</Button></Popconfirm> }]} />
  </Space></Card>;
}
