import LiveFeed from './LiveFeed';

export default function LivePage({ initialIp = '' }: { initialIp?: string }) {
  return <LiveFeed initialIp={initialIp} />;
}
