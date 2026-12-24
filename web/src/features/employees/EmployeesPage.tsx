import { useState } from 'react';
import { Card, Input, Space, Table } from 'antd';
import { TeamOutlined } from '@ant-design/icons';
import { useI18n } from '../../i18n';
import PageHeader from '../../shared/components/PageHeader';
import { useEmployees } from './hooks';
import type { Employee } from './types';

export default function EmployeesPage() {
  const { t } = useI18n();
  // Filters/page are local state; they key the server query.
  const [search, setSearch] = useState('');
  const [page, setPage] = useState(1);
  const employees = useEmployees(search, page);

  return (
    <>
      <PageHeader icon={<TeamOutlined />} title={t('navEmployees')} subtitle={t('employeesSub')} />
      <Card>
        <Space direction="vertical" style={{ width: '100%' }}>
          <Input.Search
            placeholder={t('searchNameId')}
            allowClear
            style={{ maxWidth: 360 }}
            onSearch={(value) => {
              setSearch(value);
              setPage(1);
            }}
          />
          <Table<Employee>
            rowKey={(r) => `${r.device_ip}-${r.user_id_on_device}`}
            loading={employees.isFetching}
            dataSource={employees.data?.employees ?? []}
            locale={{ emptyText: t('noData') }}
            pagination={{
              current: page,
              pageSize: 50,
              total: employees.data?.total ?? 0,
              onChange: setPage,
              showTotal: (n) => `${n}`,
            }}
            columns={[
              { title: t('colUserId'), dataIndex: 'user_id_on_device' },
              { title: t('colName'), dataIndex: 'name' },
              { title: t('colDevice'), render: (_, r) => `${r.device_ip}:${r.device_port}` },
              { title: t('colPrivilege'), dataIndex: 'privilege' },
              { title: t('colUpdated'), dataIndex: 'modified_at' },
            ]}
          />
        </Space>
      </Card>
    </>
  );
}
