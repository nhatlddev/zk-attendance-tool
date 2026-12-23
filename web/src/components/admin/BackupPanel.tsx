import { useState } from 'react';
import { Button, Card, Popconfirm, Space, Typography, Upload, App } from 'antd';
import { CloudDownloadOutlined, CloudUploadOutlined, DatabaseOutlined, UploadOutlined } from '@ant-design/icons';
import { api, authHeaders, download } from '../../api/client'; import { useI18n } from '../../i18n'; import { useAuth } from '../../auth/AuthContext';
export default function BackupPanel() {
  const { t } = useI18n(); const { message } = App.useApp(); const auth = useAuth(); const [file, setFile] = useState<File | null>(null);
  const restore = async () => {
    if (!file) { void message.warning(t('restoreSelectFile')); return; }
    try { const res = await fetch('/api/v1/admin/restore?confirm=true', { method: 'POST', headers: authHeaders({ 'Content-Type': 'application/octet-stream' }), body: file });
      if (!res.ok) throw new Error((await res.json().catch(() => null))?.error || res.statusText);
      void message.success(t('restoreDone')); auth.clearLocal();
    } catch (e) { void message.error((e as Error).message); } };
  void api;
  return <Card title={<><DatabaseOutlined className="card-title-icon" />{t('backupRestore')}</>}><Space direction="vertical" style={{ width: '100%' }}>
    <Typography.Paragraph type="secondary">{t('backupHint')}</Typography.Paragraph>
    <Button icon={<CloudDownloadOutlined />} onClick={() => void download('/api/v1/admin/backup', 'zk-attendance-backup.db').catch((e: Error) => message.error(e.message))}>{t('backupDownload')}</Button>
    <Typography.Paragraph type="secondary">{t('restoreHint')}</Typography.Paragraph>
    <Space wrap><Upload beforeUpload={(f) => { setFile(f); return false; }} maxCount={1} onRemove={() => setFile(null)}>
      <Button icon={<UploadOutlined />}>{t('restoreSelectFile')}</Button></Upload>
      <Popconfirm title={t('restoreConfirm')} onConfirm={() => void restore()} okButtonProps={{ danger: true }}>
        <Button danger icon={<CloudUploadOutlined />} disabled={!file}>{t('restoreDatabase')}</Button></Popconfirm></Space>
  </Space></Card>;
}
