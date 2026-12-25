import AutoLiveCard from './AutoLiveCard';
import LiveFeed from './LiveFeed';

export default function LivePage({ initialIp = '' }: { initialIp?: string }) {
  return (
    <>
      <AutoLiveCard />
      <LiveFeed initialIp={initialIp} />
    </>
  );
}
