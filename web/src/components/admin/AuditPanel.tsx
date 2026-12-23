import { useCallback, useEffect, useState } from 'react';
import { Card, Table } from 'antd';
import { AuditOutlined } from '@ant-design/icons';
import { api, qs } from '../../api/client'; import type { AuditEntry } from '../../api/types'; import { useI18n } from '../../i18n';
export default function AuditPanel() {
  const { t } = useI18n(); const [rows, setRows] = useState<AuditEntry[]>([]); const [total, setTotal] = useState(0); const [page, setPage] = useState(1);
  const load = useCallback(async () => { const d = await api<{ entries: AuditEntry[]; total: number }>(`/api/v1/audit-log${qs({ limit: 50, offset: (page - 1) * 50 })}`); setRows(d.entries); setTotal(d.total); }, [page]);
  useEffect(() => { void load().catch(() => undefined); }, [load]);
  return <Card title={<><AuditOutlined className="card-title-icon" />{t('auditLog')}</>}><Table rowKey="id" dataSource={rows} size="small"
    pagination={{ current: page, pageSize: 50, total, onChange: setPage }}
    columns={[{ title: t('colTime'), dataIndex: 'ts' }, { title: t('colActor'), dataIndex: 'actor' },
      { title: t('colAction'), dataIndex: 'action' }, { title: t('colDetail'), dataIndex: 'detail', ellipsis: true }]} /></Card>;
}
