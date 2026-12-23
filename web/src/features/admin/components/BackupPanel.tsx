import { useState } from 'react';
import { App, Button, Card, Popconfirm, Space, Typography, Upload } from 'antd';
import { CloudDownloadOutlined, CloudUploadOutlined, DatabaseOutlined, UploadOutlined } from '@ant-design/icons';
import { useQueryClient } from '@tanstack/react-query';
import { useI18n } from '../../../i18n';
import { useAuth } from '../../auth/AuthContext';
import { useDownloadBackup, useRestoreBackup } from '../hooks';

export default function BackupPanel() {
  const { t } = useI18n();
  const { message } = App.useApp();
  const auth = useAuth();
  const queryClient = useQueryClient();
  const downloadBackup = useDownloadBackup();
  const restoreBackup = useRestoreBackup();
  const [file, setFile] = useState<File | null>(null);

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
        <Typography.Paragraph type="secondary">{t('backupHint')}</Typography.Paragraph>
        <Button
          icon={<CloudDownloadOutlined />}
          loading={downloadBackup.isPending}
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
          >
            <Button icon={<UploadOutlined />}>{t('restoreSelectFile')}</Button>
          </Upload>
          <Popconfirm title={t('restoreConfirm')} onConfirm={onRestore} okButtonProps={{ danger: true }}>
            <Button danger icon={<CloudUploadOutlined />} disabled={!file} loading={restoreBackup.isPending}>
              {t('restoreDatabase')}
            </Button>
          </Popconfirm>
        </Space>
      </Space>
    </Card>
  );
}
