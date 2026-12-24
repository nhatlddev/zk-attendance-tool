import { useEffect } from 'react';
import { App, Button, Descriptions, Drawer, Space, Table, Typography } from 'antd';
import { CopyOutlined } from '@ant-design/icons';
import { useI18n } from '../../../i18n';
import type { Translate } from '../../../i18n/locales';
import StatusTag from '../../../shared/components/StatusTag';
import TimestampText from '../../../shared/components/TimestampText';
import { useTablePagination } from '../../../shared/lib/pagination';
import { formatTimestamp } from '../../../shared/lib/timestamp';
import { useStatusHistory } from '../hooks';
import type { StatusEvent, StoredDevice } from '../types';

const orDash = (value: string | number | null | undefined) =>
  value === null || value === undefined || value === '' ? '—' : value;

/** Plain-text summary for pasting into a ticket or chat. */
function deviceSummary(t: Translate, d: StoredDevice): string {
  const lines: Array<[string, string | number | null | undefined]> = [
    [t('colDevice'), `${d.ip}:${d.port}`],
    [t('colName'), d.name],
    [t('colModel'), d.model],
    [t('colFirmware'), d.firmware],
    [t('colSerial'), d.serial],
    [t('colStatus'), d.status],
    [t('colUsersCount'), d.users_count],
    [t('colRecordsCount'), d.records_count],
    [t('colFirstSeen'), formatTimestamp(d.first_seen)],
    [t('colLastSeen'), formatTimestamp(d.last_seen)],
    [t('colLastSync'), formatTimestamp(d.last_sync_at)],
    [t('colLastError'), d.last_error],
  ];
  return lines.map(([label, value]) => `${label}: ${orDash(value)}`).join('\n');
}

async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // Clipboard API needs a secure context; fall back to the legacy
    // selection-based copy so plain-HTTP LAN deployments still work.
    const textarea = document.createElement('textarea');
    textarea.value = text;
    textarea.style.position = 'fixed';
    textarea.style.opacity = '0';
    document.body.appendChild(textarea);
    textarea.select();
    try {
      return document.execCommand('copy');
    } catch {
      return false;
    } finally {
      textarea.remove();
    }
  }
}

export default function DeviceDetailsDrawer({
  device,
  onClose,
}: {
  device: StoredDevice | null;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const { message } = App.useApp();
  const history = useStatusHistory(device);
  const historyPagination = useTablePagination(t, 10);
  const { resetPage: resetHistoryPage } = historyPagination;

  // Start on the first history page for each device opened.
  useEffect(() => {
    resetHistoryPage();
  }, [device?.ip, device?.port, resetHistoryPage]);

  const onCopy = async () => {
    if (!device) return;
    if (await copyText(deviceSummary(t, device))) {
      void message.success(t('copied'));
    } else {
      void message.error(t('copyFailed'));
    }
  };

  return (
    <Drawer
      open={device !== null}
      onClose={onClose}
      width={680}
      title={
        device
          ? `${t('deviceDetails')} — ${device.name || device.ip} (${device.ip}:${device.port})`
          : t('deviceDetails')
      }
      extra={
        <Button icon={<CopyOutlined />} onClick={() => void onCopy()}>
          {t('copyDetails')}
        </Button>
      }
    >
      {device && (
        <Space direction="vertical" style={{ width: '100%' }} size="large">
          <Descriptions bordered size="small" column={{ xs: 1, sm: 2 }}>
            <Descriptions.Item label={t('ip')}>{device.ip}</Descriptions.Item>
            <Descriptions.Item label={t('port')}>{device.port}</Descriptions.Item>
            <Descriptions.Item label={t('colName')}>{orDash(device.name)}</Descriptions.Item>
            <Descriptions.Item label={t('colModel')}>{orDash(device.model)}</Descriptions.Item>
            <Descriptions.Item label={t('colSerial')}>{orDash(device.serial)}</Descriptions.Item>
            <Descriptions.Item label={t('colFirmware')}>
              {orDash(device.firmware)}
            </Descriptions.Item>
            <Descriptions.Item label={t('colUsersCount')}>
              {orDash(device.users_count)}
            </Descriptions.Item>
            <Descriptions.Item label={t('colRecordsCount')}>
              {orDash(device.records_count)}
            </Descriptions.Item>
            <Descriptions.Item label={t('colStatus')}>
              <StatusTag status={device.status} />
            </Descriptions.Item>
            <Descriptions.Item label={t('colFirstSeen')}>
              <TimestampText value={device.first_seen} />
            </Descriptions.Item>
            <Descriptions.Item label={t('colLastSeen')}>
              <TimestampText value={device.last_seen} />
            </Descriptions.Item>
            <Descriptions.Item label={t('colLastSync')}>
              <TimestampText value={device.last_sync_at} />
            </Descriptions.Item>
            <Descriptions.Item label={t('colLastError')} span={2}>
              {orDash(device.last_error)}
            </Descriptions.Item>
            <Descriptions.Item label={t('createdAt')}>
              <TimestampText value={device.created_at} />
            </Descriptions.Item>
            <Descriptions.Item label={t('createdBy')}>{device.created_by}</Descriptions.Item>
            <Descriptions.Item label={t('colUpdated')}>
              <TimestampText value={device.modified_at} />
            </Descriptions.Item>
            <Descriptions.Item label={t('modifiedBy')}>{device.modified_by}</Descriptions.Item>
          </Descriptions>

          <div>
            <Typography.Title level={5}>{t('history')}</Typography.Title>
            <Table<StatusEvent>
              rowKey="id"
              dataSource={history.data ?? []}
              loading={history.isPending}
              pagination={historyPagination.paginationProps()}
              size="small"
              locale={{ emptyText: t('noData') }}
              columns={[
                {
                  title: t('colTime'),
                  render: (_, r) => <TimestampText value={r.ts} />,
                },
                { title: t('colStatus'), render: (_, r) => <StatusTag status={r.status} /> },
                { title: t('colDetail'), dataIndex: 'detail' },
              ]}
            />
          </div>
        </Space>
      )}
    </Drawer>
  );
}
