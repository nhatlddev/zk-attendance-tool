import { useState } from 'react';
import {
  Alert, Button, Col, Form, Input, InputNumber, Radio, Row, Select, Space, Spin, Typography,
} from 'antd';
import { ApiOutlined, ArrowLeftOutlined, ArrowRightOutlined, DatabaseOutlined } from '@ant-design/icons';
import { useI18n } from '../../../i18n';
import { backendLabel, sourceLabel } from '../../../shared/lib/database';
import { useSelectDatabase, useTestDatabase } from '../hooks';
import type {
  DatabaseBackend, DatabaseChoiceInput, DatabaseStatus, SslMode,
} from '../types';

export interface DatabaseSelection {
  backend: DatabaseBackend;
  describe?: string;
}

interface Props {
  /** Current selection from setup-status; undefined until loaded/on error. */
  database?: DatabaseStatus;
  statusLoading: boolean;
  statusError: boolean;
  onBack: () => void;
  onSelected: (selection: DatabaseSelection) => void;
  /** Chosen database already has an admin: leave the wizard for login. */
  onAlreadySetup: () => void;
}

interface FormValues {
  path?: string;
  host?: string;
  port?: number;
  database?: string;
  username?: string;
  password?: string;
  sslmode?: SslMode;
}

interface Notice {
  type: 'success' | 'error';
  message: string;
  description?: string;
}

/**
 * Setup wizard step 2: choose SQLite (default) or PostgreSQL.
 * Test probes without saving; Next persists via
 * POST /api/v1/setup/database. When an env var locks the backend
 * the step is read-only and Next just proceeds. The PostgreSQL
 * password lives only in form state: it is cleared after a
 * successful select and never persisted or logged.
 */
export default function DatabaseStep(props: Props) {
  const { tc } = useI18n();
  if (props.statusLoading) {
    return (
      <Space direction="vertical" align="center" style={{ width: '100%', padding: 32 }}>
        <Spin size="large" />
        <Typography.Text type="secondary">{tc('loading')}</Typography.Text>
      </Space>
    );
  }
  // Keyed by the preselected backend so form state starts from it.
  return <DatabaseForm key={props.database?.backend ?? 'sqlite'} {...props} />;
}

function DatabaseForm({ database, statusError, onBack, onSelected, onAlreadySetup }: Props) {
  const { t } = useI18n();
  const [form] = Form.useForm<FormValues>();
  const [backend, setBackend] = useState<DatabaseBackend>(database?.backend ?? 'sqlite');
  const [notice, setNotice] = useState<Notice | null>(null);
  const [alreadySetup, setAlreadySetup] = useState(false);
  const test = useTestDatabase();
  const select = useSelectDatabase();
  const locked = database?.locked ?? false;
  const busy = test.isPending || select.isPending;

  const buildInput = (v: FormValues): DatabaseChoiceInput =>
    backend === 'sqlite'
      ? { backend, path: v.path?.trim() || undefined }
      : {
          backend,
          host: v.host?.trim(),
          port: v.port || 5432,
          database: v.database?.trim(),
          username: v.username?.trim(),
          password: v.password || undefined,
          sslmode: v.sslmode ?? 'prefer',
        };

  const clearFeedback = () => {
    setNotice(null);
    setAlreadySetup(false);
  };

  const onTest = async () => {
    const values = await form.validateFields().catch(() => null);
    if (!values) return;
    clearFeedback();
    try {
      const result = await test.mutateAsync(buildInput(values));
      setNotice({ type: 'success', message: t('setupDbTestOk'), description: result.describe });
    } catch (e) {
      setNotice({
        type: 'error',
        message: t('setupDbTestFail'),
        description: (e as Error).message,
      });
    } finally {
      test.reset(); // drop the submitted password from the mutation cache
    }
  };

  const onNext = async () => {
    if (locked) {
      onSelected({ backend });
      return;
    }
    const values = await form.validateFields().catch(() => null);
    if (!values) return;
    clearFeedback();
    try {
      const result = await select.mutateAsync(buildInput(values));
      form.setFieldValue('password', '');
      if (!result.needs_setup) {
        // That database already has an admin: no wizard needed.
        setAlreadySetup(true);
        return;
      }
      onSelected({ backend: result.backend, describe: result.describe });
    } catch (e) {
      setNotice({ type: 'error', message: (e as Error).message });
    } finally {
      select.reset();
    }
  };

  const required = [{ required: true, message: t('setupDbFieldRequired') }];
  const option = (value: DatabaseBackend, hint: string) => (
    <div
      className={`db-option${backend === value ? ' db-option-selected' : ''}`}
      onClick={locked ? undefined : () => { setBackend(value); clearFeedback(); }}
    >
      <Radio checked={backend === value} disabled={locked}
        onChange={() => { setBackend(value); clearFeedback(); }}>
        <Typography.Text strong>
          <DatabaseOutlined /> {backendLabel(t, value)}
        </Typography.Text>
      </Radio>
      <Typography.Paragraph type="secondary" style={{ margin: '4px 0 0 24px' }}>
        {hint}
      </Typography.Paragraph>
    </div>
  );

  return (
    <div>
      <Typography.Title level={4}>{t('setupDbTitle')}</Typography.Title>
      <Typography.Paragraph type="secondary">{t('setupDbHint')}</Typography.Paragraph>
      <Space direction="vertical" size="middle" style={{ width: '100%' }}>
        {statusError && <Alert type="warning" showIcon message={t('setupDbStatusError')} />}
        {locked && database && (
          <Alert type="info" showIcon message={t('setupDbLockedTitle')}
            description={t('setupDbLockedHint', { backend: backendLabel(t, database.backend) })} />
        )}
        {database && !locked && (
          <Typography.Text type="secondary">
            {t('setupDbCurrent', {
              backend: backendLabel(t, database.backend),
              source: sourceLabel(t, database.source),
            })}
          </Typography.Text>
        )}
        {locked
          ? option(backend, backend === 'postgres' ? t('setupDbPostgresHint') : t('setupDbSqliteHint'))
          : (
            <>
              {option('sqlite', t('setupDbSqliteHint'))}
              {option('postgres', t('setupDbPostgresHint'))}
              <Form form={form} layout="vertical" onValuesChange={clearFeedback}
                initialValues={{ port: 5432, sslmode: 'prefer' }}>
                {backend === 'sqlite' && (
                  <Form.Item name="path" label={t('setupDbPath')} extra={t('setupDbPathHint')}>
                    <Input placeholder="./zk-attendance.db" size="large" autoComplete="off" />
                  </Form.Item>
                )}
                {backend === 'postgres' && (
                  <>
                    <Row gutter={16}>
                      <Col xs={24} sm={16}>
                        <Form.Item name="host" label={t('setupDbHost')} rules={required}>
                          <Input placeholder="localhost" size="large" autoComplete="off" />
                        </Form.Item>
                      </Col>
                      <Col xs={24} sm={8}>
                        <Form.Item name="port" label={t('port')} rules={required}>
                          <InputNumber min={1} max={65535} size="large" style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                    </Row>
                    <Row gutter={16}>
                      <Col xs={24} sm={12}>
                        <Form.Item name="database" label={t('setupDbName')} rules={required}>
                          <Input placeholder="zk_attendance" size="large" autoComplete="off" />
                        </Form.Item>
                      </Col>
                      <Col xs={24} sm={12}>
                        <Form.Item name="username" label={t('username')} rules={required}>
                          <Input size="large" autoComplete="off" />
                        </Form.Item>
                      </Col>
                    </Row>
                    <Row gutter={16}>
                      <Col xs={24} sm={12}>
                        <Form.Item name="password" label={t('password')}>
                          <Input.Password size="large" autoComplete="off" />
                        </Form.Item>
                      </Col>
                      <Col xs={24} sm={12}>
                        <Form.Item name="sslmode" label={t('setupDbSslMode')}>
                          <Select size="large" options={[
                            { value: 'disable', label: `${t('setupDbSslDisable')} (disable)` },
                            { value: 'prefer', label: `${t('setupDbSslPrefer')} (prefer)` },
                            { value: 'require', label: `${t('setupDbSslRequire')} (require)` },
                          ]} />
                        </Form.Item>
                      </Col>
                    </Row>
                  </>
                )}
              </Form>
            </>
          )}
        {notice && (
          <Alert type={notice.type} showIcon message={notice.message}
            description={notice.description} closable onClose={() => setNotice(null)} />
        )}
        {alreadySetup && (
          <Alert type="warning" showIcon message={t('setupDbAlreadySetup')}
            action={<Button size="small" onClick={onAlreadySetup}>{t('login')}</Button>} />
        )}
        <Space style={{ width: '100%', justifyContent: 'space-between' }}>
          <Button icon={<ArrowLeftOutlined />} onClick={onBack} disabled={busy}>
            {t('setupBack')}
          </Button>
          <Space>
            {!locked && (
              <Button icon={<ApiOutlined />} loading={test.isPending} disabled={select.isPending}
                onClick={() => void onTest()}>
                {t('setupDbTest')}
              </Button>
            )}
            <Button type="primary" size="large" icon={<ArrowRightOutlined />}
              loading={select.isPending} disabled={test.isPending}
              onClick={() => void onNext()}>
              {t('setupNext')}
            </Button>
          </Space>
        </Space>
      </Space>
    </div>
  );
}
