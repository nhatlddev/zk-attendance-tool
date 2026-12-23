import { Button, App } from 'antd';
import { CopyOutlined } from '@ant-design/icons';
import { useI18n } from '../../i18n';
export default function CodeBlock({ code, copyText }: { code: string; copyText?: string }) {
  const { tc } = useI18n(); const { message } = App.useApp();
  return <div className="codeblock"><Button size="small" icon={<CopyOutlined />} className="copy-btn"
    onClick={() => { void navigator.clipboard.writeText(copyText ?? code); void message.success(tc('copied')); }}>{tc('copy')}</Button>
    <pre>{code}</pre></div>;
}
