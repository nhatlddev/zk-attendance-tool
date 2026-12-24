import { Card, Table } from 'antd';
import { AuditOutlined } from '@ant-design/icons';
import { useI18n } from '../../../i18n';
import TimestampText from '../../../shared/components/TimestampText';
import { useTablePagination } from '../../../shared/lib/pagination';
import { useAuditLog } from '../hooks';
import type { AuditEntry } from '../types';

export default function AuditPanel() {
  const { t } = useI18n();
  const pagination = useTablePagination(t, 50);
  const audit = useAuditLog(pagination.page, pagination.pageSize);

  return (
    <Card title={<><AuditOutlined className="card-title-icon" />{t('auditLog')}</>}>
      <Table<AuditEntry>
        rowKey="id"
        loading={audit.isFetching}
        dataSource={audit.data?.entries ?? []}
        size="small"
        pagination={pagination.paginationProps(audit.data?.total ?? 0)}
        columns={[
          { title: t('colTime'), render: (_, r) => <TimestampText value={r.ts} /> },
          { title: t('colActor'), dataIndex: 'actor' },
          { title: t('colAction'), dataIndex: 'action' },
          { title: t('colDetail'), dataIndex: 'detail', ellipsis: true },
        ]}
      />
    </Card>
  );
}
