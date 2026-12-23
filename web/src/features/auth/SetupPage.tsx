import { useState } from 'react';
import { App, Button, Card, Descriptions, Form, Input, Progress, Result, Segmented, Space, Steps, Typography } from 'antd';
import {
  ArrowLeftOutlined, ArrowRightOutlined, BulbOutlined, CheckCircleOutlined, ClockCircleFilled,
  DatabaseOutlined, GlobalOutlined, LockOutlined, MoonOutlined, RocketOutlined, SunOutlined,
  UserAddOutlined, UserOutlined,
} from '@ant-design/icons';
import { ApiError } from '../../shared/api/http';
import { backendLabel } from '../../shared/lib/database';
import { useAuth } from './AuthContext';
import DatabaseStep, { type DatabaseSelection } from './components/DatabaseStep';
import { useSetupStatus } from './hooks';
import { useI18n, type Lang, type ThemeMode } from '../../i18n';

// First-run setup wizard, shown instead of login while no account
// exists (GET /api/v1/auth/setup-status). Steps: welcome +
// language/theme, choose database, create the first admin,
// done -> dashboard.
const LANG_OPTIONS: { value: Lang; label: string }[] = [
  { value: 'vi', label: 'Tiếng Việt' }, { value: 'en', label: 'English' },
  { value: 'zh-CN', label: '简体中文' }, { value: 'zh-TW', label: '繁體中文' },
];

function strength(password: string): number {
  let score = 0;
  if (password.length >= 8) score += 1;
  if (password.length >= 12) score += 1;
  if (/[a-z]/.test(password) && /[A-Z]/.test(password)) score += 1;
  if (/\d/.test(password)) score += 1;
  if (/[^A-Za-z0-9]/.test(password)) score += 1;
  return score; // 0..5
}

export default function SetupPage() {
  const { t, tc, lang, setLang, themeMode: theme, setThemeMode: setTheme } = useI18n(); const auth = useAuth(); const { message } = App.useApp();
  const [step, setStep] = useState(0);
  const [busy, setBusy] = useState(false);
  const [username, setUsername] = useState('');
  const [database, setDatabase] = useState<DatabaseSelection | null>(null);
  const setupStatus = useSetupStatus();
  const [form] = Form.useForm<{ username: string; password: string; confirm: string }>();
  const password = Form.useWatch('password', form) || '';
  const score = strength(password);
  const strengthLabel = score <= 2 ? t('setupStrengthWeak') : score <= 3 ? t('setupStrengthMedium') : t('setupStrengthStrong');
  const strengthColor = score <= 2 ? '#ff4d4f' : score <= 3 ? '#faad14' : '#52c41a';

  const createAdmin = async (v: { username: string; password: string }) => {
    setBusy(true);
    try {
      // deferEnter: keep the wizard mounted for the "done" step;
      // the session token is already stored.
      await auth.setup(v.username.trim(), v.password, true);
      setUsername(v.username.trim());
      setStep(3);
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        // Someone finished setup first (race): fall back to login.
        void message.warning(t('setupAlreadyDone'));
        await auth.refresh();
      } else {
        void message.error((e as Error).message);
      }
    } finally { setBusy(false); }
  };

  return <div className="login-wrap">
    <Card className="setup-card">
      <div className="login-brand">
        <span className="brand-mark"><ClockCircleFilled /></span>
        <Typography.Title level={2} style={{ margin: 0 }}>{t('appName')}</Typography.Title>
        <Typography.Text type="secondary">{t('tagline')}</Typography.Text>
      </div>
      <Steps className="setup-steps" current={step} responsive={false} items={[
        { title: t('setupStepWelcome'), icon: <RocketOutlined /> },
        { title: t('setupStepDatabase'), icon: <DatabaseOutlined /> },
        { title: t('setupStepAdmin'), icon: <UserAddOutlined /> },
        { title: t('setupStepDone'), icon: <CheckCircleOutlined /> },
      ]} />
      {step === 0 && <>
        <Typography.Title level={4}>{t('setupWelcomeTitle')}</Typography.Title>
        <Typography.Paragraph type="secondary">{t('setupWelcomeHint')}</Typography.Paragraph>
        <Space direction="vertical" size="middle" style={{ width: '100%' }}>
          <div>
            <Typography.Text strong><GlobalOutlined /> {t('language')}</Typography.Text>
            <div style={{ marginTop: 8 }}>
              <Segmented value={lang} onChange={(v) => setLang(v as Lang)} options={LANG_OPTIONS} />
            </div>
          </div>
          <div>
            <Typography.Text strong><BulbOutlined /> {tc('theme')}</Typography.Text>
            <div style={{ marginTop: 8 }}>
              <Segmented value={theme} onChange={(v) => setTheme(v as ThemeMode)} options={[
                { value: 'system', icon: <BulbOutlined />, label: tc('system') },
                { value: 'light', icon: <SunOutlined />, label: tc('light') },
                { value: 'dark', icon: <MoonOutlined />, label: tc('dark') },
              ]} />
            </div>
          </div>
          <Button type="primary" size="large" block icon={<ArrowRightOutlined />} onClick={() => setStep(1)}>
            {t('setupNext')}
          </Button>
        </Space>
      </>}
      {step === 1 && <DatabaseStep
        database={setupStatus.data?.database}
        statusLoading={setupStatus.isLoading}
        statusError={setupStatus.isError}
        onBack={() => setStep(0)}
        onSelected={(selection) => { setDatabase(selection); setStep(2); }}
        onAlreadySetup={() => void auth.refresh()}
      />}
      {step === 2 && <Form form={form} layout="vertical" onFinish={(v) => void createAdmin(v)}>
        <Typography.Title level={4}>{t('setup')}</Typography.Title>
        <Typography.Paragraph type="secondary">{t('setupHint')}</Typography.Paragraph>
        <Form.Item name="username" label={t('username')}
          rules={[{ required: true }, { pattern: /^[A-Za-z0-9_.-]+$/, message: t('setupUsernameHint') }]}>
          <Input prefix={<UserOutlined />} autoComplete="username" size="large" autoFocus />
        </Form.Item>
        <Form.Item name="password" label={t('password')} extra={t('setupPasswordHint')}
          rules={[{ required: true }, { min: 8, message: t('setupPasswordHint') }]}>
          <Input.Password prefix={<LockOutlined />} autoComplete="new-password" size="large" />
        </Form.Item>
        {password && <div style={{ marginTop: -12, marginBottom: 16 }}>
          <Progress percent={score * 20} showInfo={false} size="small" strokeColor={strengthColor} />
          <Typography.Text type="secondary">{strengthLabel}</Typography.Text>
        </div>}
        <Form.Item name="confirm" label={t('setupConfirmPassword')} dependencies={['password']}
          rules={[
            { required: true },
            ({ getFieldValue }) => ({
              validator: (_, value) => !value || getFieldValue('password') === value
                ? Promise.resolve() : Promise.reject(new Error(t('setupPasswordMismatch'))),
            }),
          ]}>
          <Input.Password prefix={<LockOutlined />} autoComplete="new-password" size="large" />
        </Form.Item>
        <Space style={{ width: '100%', justifyContent: 'space-between' }}>
          <Button icon={<ArrowLeftOutlined />} onClick={() => setStep(1)}>{t('setupBack')}</Button>
          <Button type="primary" htmlType="submit" size="large" loading={busy} icon={<UserAddOutlined />}>
            {t('setup')}
          </Button>
        </Space>
      </Form>}
      {step === 3 && <Result
        status="success"
        title={t('setupDoneTitle')}
        subTitle={t('setupDoneHint')}
        extra={[
          <Descriptions key="summary" bordered size="small" column={1} style={{ textAlign: 'left', marginBottom: 16 }}>
            <Descriptions.Item label={t('username')}>{username}</Descriptions.Item>
            <Descriptions.Item label={t('colPrivilege')}>{t('roleAdmin')}</Descriptions.Item>
            {database && <Descriptions.Item label={t('databaseBackend')}>
              {backendLabel(t, database.backend)}{database.describe ? ` — ${database.describe}` : ''}
            </Descriptions.Item>}
            <Descriptions.Item label={t('language')}>{LANG_OPTIONS.find((l) => l.value === lang)?.label}</Descriptions.Item>
          </Descriptions>,
          <Button key="enter" type="primary" size="large" icon={<RocketOutlined />}
            onClick={() => void auth.refresh()}>{t('setupEnter')}</Button>,
        ]}
      />}
    </Card>
  </div>;
}
