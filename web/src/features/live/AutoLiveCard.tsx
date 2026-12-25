import { App, Card, Space, Switch, Tag, Tooltip, Typography } from 'antd';
import { LockOutlined, SyncOutlined } from '@ant-design/icons';
import { useI18n } from '../../i18n';
import { useAuth } from '../auth/AuthContext';
import { useAutoLiveStatus, useSetAutoLive } from './hooks';

export default function AutoLiveCard() {
  const { t } = useI18n();
  const { message } = App.useApp();
  const { me } = useAuth();
  const isAdmin = me?.role === 'admin';
  const status = useAutoLiveStatus();
  const setAutoLive = useSetAutoLive();

  const data = status.data;
  const locked = data?.locked ?? false;
  const enabled = data?.enabled ?? false;
  const disabled = !isAdmin || locked || status.isLoading || status.isError;
  const tooltip = locked ? t('autoLiveLockedEnv') : !isAdmin ? t('autoLiveAdminOnly') : undefined;

  const onToggle = (checked: boolean) => {
    setAutoLive.mutate(checked, {
      onSuccess: (next) => {
        void message.success(t(next.enabled ? 'autoLiveUpdatedOn' : 'autoLiveUpdatedOff'));
      },
      onError: (err) => {
        void message.error(err.message);
      },
    });
  };

  return (
    <Card
      size="small"
      style={{ marginBottom: 16 }}
      title={(
        <Space>
          <SyncOutlined spin={enabled && (data?.active_captures ?? 0) > 0} />
          <span>{t('autoLiveTitle')}</span>
          {data && (
            <Tag color={enabled ? 'green' : 'default'}>
              {enabled
                ? `${t('autoLiveOn')} · ${data.active_captures} ${t('autoLiveActive')}`
                : t('autoLiveOff')}
            </Tag>
          )}
          {locked && (
            <Tooltip title={t('autoLiveLockedEnv')}>
              <Tag icon={<LockOutlined />} color="orange">{t('autoLiveLockedEnv')}</Tag>
            </Tooltip>
          )}
        </Space>
      )}
      extra={(
        <Tooltip title={tooltip}>
          <Switch
            checked={enabled}
            loading={setAutoLive.isPending}
            disabled={disabled}
            onChange={onToggle}
          />
        </Tooltip>
      )}
    >
      <Typography.Text type="secondary">{t('autoLiveHint')}</Typography.Text>
    </Card>
  );
}
