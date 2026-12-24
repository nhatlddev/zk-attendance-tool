import { App, Button, Card, Form, Input, Popconfirm, Select, Space, Table, Tag } from 'antd';
import { DeleteOutlined, LockOutlined, TeamOutlined, UserAddOutlined, UserOutlined } from '@ant-design/icons';
import { useI18n } from '../../../i18n';
import TimestampText from '../../../shared/components/TimestampText';
import { useTablePagination } from '../../../shared/lib/pagination';
import type { Account, Role } from '../../auth/types';
import { useCreateUser, useDeleteUser, useUsers } from '../hooks';

interface CreateUserValues {
  username: string;
  password: string;
  role: Role;
}

export default function UsersPanel() {
  const { t } = useI18n();
  const { message } = App.useApp();
  const users = useUsers();
  const pagination = useTablePagination(t);
  const createUser = useCreateUser();
  const deleteUser = useDeleteUser();

  const onCreate = (values: CreateUserValues) =>
    createUser.mutate(values, {
      onSuccess: () => void message.success(t('done')),
      onError: (error) => void message.error(error.message),
    });
  const onDelete = (id: number) =>
    deleteUser.mutate(id, { onError: (error) => void message.error(error.message) });

  return (
    <Card title={<><TeamOutlined className="card-title-icon" />{t('users')}</>}>
      <Space direction="vertical" style={{ width: '100%' }}>
        <Form layout="inline" onFinish={onCreate}>
          <Form.Item name="username" rules={[{ required: true }]}>
            <Input prefix={<UserOutlined />} placeholder={t('username')} />
          </Form.Item>
          <Form.Item name="password" rules={[{ required: true, min: 8 }]}>
            <Input.Password prefix={<LockOutlined />} placeholder={t('password')} />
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
          <Button type="primary" htmlType="submit" icon={<UserAddOutlined />} loading={createUser.isPending}>
            {t('createUser')}
          </Button>
        </Form>
        <Table<Account>
          rowKey="id"
          loading={users.isPending}
          dataSource={users.data ?? []}
          pagination={pagination.paginationProps()}
          columns={[
            { title: t('username'), dataIndex: 'username' },
            {
              title: t('role'),
              render: (_, r) => <Tag color={r.role === 'admin' ? 'blue' : 'default'}>{r.role}</Tag>,
            },
            { title: t('createdAt'), render: (_, r) => <TimestampText value={r.created_at} /> },
            { title: t('modifiedBy'), dataIndex: 'modified_by' },
            {
              title: t('colActions'),
              render: (_, r) => (
                <Popconfirm title={t('confirmDelete')} onConfirm={() => onDelete(r.id)}>
                  <Button danger size="small" icon={<DeleteOutlined />}>
                    {t('delete')}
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
