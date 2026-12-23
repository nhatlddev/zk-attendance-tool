import { useState } from 'react';
import { Card, Table } from 'antd';
import { AuditOutlined } from '@ant-design/icons';
import { useI18n } from '../../../i18n';
import { useAuditLog } from '../hooks';
import type { AuditEntry } from '../types';

export default function AuditPanel() {
  const { t } = useI18n();
  const [page, setPage] = useState(1);
  const audit = useAuditLog(page);

  return (
    <Card title={<><AuditOutlined className="card-title-icon" />{t('auditLog')}</>}>
      <Table<AuditEntry>
        rowKey="id"
        loading={audit.isFetching}
        dataSource={audit.data?.entries ?? []}
        size="small"
        pagination={{ current: page, pageSize: 50, total: audit.data?.total ?? 0, onChange: setPage }}
        columns={[
          { title: t('colTime'), dataIndex: 'ts' },
          { title: t('colActor'), dataIndex: 'actor' },
          { title: t('colAction'), dataIndex: 'action' },
          { title: t('colDetail'), dataIndex: 'detail', ellipsis: true },
        ]}
      />
    </Card>
  );
}
