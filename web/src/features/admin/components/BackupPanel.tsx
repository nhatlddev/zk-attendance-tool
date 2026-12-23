import { useState } from 'react';
import {
  Alert, App, Button, Card, Descriptions, Popconfirm, Space, Spin, Typography, Upload,
} from 'antd';
import { CloudDownloadOutlined, CloudUploadOutlined, DatabaseOutlined, UploadOutlined } from '@ant-design/icons';
import { useQueryClient } from '@tanstack/react-query';
import { useI18n } from '../../../i18n';
import { backendLabel, sourceLabel } from '../../../shared/lib/database';
import { useAuth } from '../../auth/AuthContext';
import { useDownloadBackup, useRestoreBackup, useSystemInfo } from '../hooks';

/**
 * Backup & restore. In-app backup is SQLite-only: on PostgreSQL
 * the panel shows the backend info plus pg_dump guidance instead
 * of controls (the endpoints return 501 there). If system info
 * fails to load, controls stay available and any server error
 * surfaces on use.
 */
export default function BackupPanel() {
  const { t, tc } = useI18n();
  const { message } = App.useApp();
  const auth = useAuth();
  const queryClient = useQueryClient();
  const system = useSystemInfo();
  const downloadBackup = useDownloadBackup();
  const restoreBackup = useRestoreBackup();
  const [file, setFile] = useState<File | null>(null);
  const isPostgres = system.data?.database_backend === 'postgres';

  const onRestore = () => {
    if (!file) {
      void message.warning(t('restoreSelectFile'));
      return;
    }
    restoreBackup.mutate(file, {
      onSuccess: () => {
        void message.success(t('restoreDone'));
        // Restored DB replaces accounts/sessions: drop every cached
        // server response and force a fresh login.
        queryClient.clear();
        auth.clearLocal();
      },
      onError: (error) => void message.error(error.message),
    });
  };

  return (
    <Card title={<><DatabaseOutlined className="card-title-icon" />{t('backupRestore')}</>}>
      <Space direction="vertical" style={{ width: '100%' }}>
        {system.isLoading && (
          <Space>
            <Spin size="small" />
            <Typography.Text type="secondary">{tc('loading')}</Typography.Text>
          </Space>
        )}
        {system.isError && <Alert type="warning" showIcon message={t('backupSystemError')} />}
        {system.data && (
          <Descriptions bordered size="small" column={{ xs: 1, sm: 2 }}>
            <Descriptions.Item label={t('databaseBackend')}>
              {backendLabel(t, system.data.database_backend)}
            </Descriptions.Item>
            <Descriptions.Item label={t('databaseSource')}>
              {sourceLabel(t, system.data.database_source)}
            </Descriptions.Item>
            <Descriptions.Item label={t('systemVersion')}>{system.data.version}</Descriptions.Item>
            <Descriptions.Item label={t('systemSchemaVersion')}>
              {system.data.schema_version}
            </Descriptions.Item>
          </Descriptions>
        )}
        {isPostgres ? (
          <Alert type="info" showIcon message={t('backupPostgresHint')} />
        ) : (
          <>
            <Typography.Paragraph type="secondary">{t('backupHint')}</Typography.Paragraph>
            <Button
              icon={<CloudDownloadOutlined />}
              loading={downloadBackup.isPending}
              disabled={system.isLoading}
              onClick={() =>
                downloadBackup.mutate(undefined, {
                  onError: (error) => void message.error(error.message),
                })
              }
            >
              {t('backupDownload')}
            </Button>
            <Typography.Paragraph type="secondary">{t('restoreHint')}</Typography.Paragraph>
            <Space wrap>
              <Upload
                beforeUpload={(selected) => {
                  setFile(selected);
                  return false;
                }}
                maxCount={1}
                onRemove={() => setFile(null)}
                disabled={system.isLoading}
              >
                <Button icon={<UploadOutlined />} disabled={system.isLoading}>
                  {t('restoreSelectFile')}
                </Button>
              </Upload>
              <Popconfirm title={t('restoreConfirm')} onConfirm={onRestore} okButtonProps={{ danger: true }}>
                <Button danger icon={<CloudUploadOutlined />} disabled={!file || system.isLoading} loading={restoreBackup.isPending}>
                  {t('restoreDatabase')}
                </Button>
              </Popconfirm>
            </Space>
          </>
        )}
      </Space>
    </Card>
  );
}
