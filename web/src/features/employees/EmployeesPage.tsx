import { useState } from 'react';
import { Card, Input, Space, Table } from 'antd';
import { TeamOutlined } from '@ant-design/icons';
import { useI18n } from '../../i18n';
import EmployeeCode from '../../shared/components/EmployeeCode';
import PageHeader from '../../shared/components/PageHeader';
import TimestampText from '../../shared/components/TimestampText';
import { useTablePagination } from '../../shared/lib/pagination';
import { useEmployees } from './hooks';
import type { Employee } from './types';

export default function EmployeesPage() {
  const { t } = useI18n();
  // Filters/page are local state; they key the server query.
  const [search, setSearch] = useState('');
  const pagination = useTablePagination(t, 50);
  const employees = useEmployees(search, pagination.page, pagination.pageSize);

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
              pagination.resetPage();
            }}
          />
          <Table<Employee>
            rowKey={(r) => `${r.device_ip}-${r.user_id_on_device}`}
            loading={employees.isFetching}
            dataSource={employees.data?.employees ?? []}
            locale={{ emptyText: t('noData') }}
            pagination={pagination.paginationProps(employees.data?.total ?? 0)}
            columns={[
              { title: t('colUserId'), render: (_, r) => <EmployeeCode code={r.user_id_on_device} /> },
              { title: t('colName'), dataIndex: 'name' },
              { title: t('colDevice'), render: (_, r) => `${r.device_ip}:${r.device_port}` },
              { title: t('colPrivilege'), dataIndex: 'privilege' },
              { title: t('colUpdated'), render: (_, r) => <TimestampText value={r.modified_at} /> },
            ]}
          />
        </Space>
      </Card>
    </>
  );
}
