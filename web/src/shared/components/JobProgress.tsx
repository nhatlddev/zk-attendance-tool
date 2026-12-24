import { useEffect, useState } from 'react';
import { Progress, Space, Typography } from 'antd';
import { useI18n } from '../../i18n';
import {
  formatJobCount,
  formatJobDuration,
  jobDisplayPercent,
  jobElapsedMs,
  jobKindKey,
  jobPhaseKey,
  type Job,
} from '../lib/job';

/**
 * Progress panel for one background job (probe/scan/sync/backfill/
 * attendance). Shows kind + device, localized phase, a determinate
 * antd Progress when the server reports a percent, an honest
 * indeterminate animated bar when it does not, processed/total and
 * stored counts, and an elapsed counter that ticks between polls.
 */
export default function JobProgress({ job }: { job: Job }) {
  const { t, lang } = useI18n();
  const running = job.state === 'running';
  const percent = jobDisplayPercent(job);

  // Anchor the ticking elapsed counter to the moment this snapshot
  // arrived; each poll refreshes elapsed_ms and re-anchors it.
  const snapshotKey = `${job.id}:${job.elapsed_ms}:${job.state}`;
  const [now, setNow] = useState(() => Date.now());
  const [anchor, setAnchor] = useState(() => ({ key: snapshotKey, at: now }));
  // Re-anchor on each poll snapshot; `now` ticks every 250ms, so the
  // anchor is at most one tick stale — invisible at second precision.
  if (anchor.key !== snapshotKey) setAnchor({ key: snapshotKey, at: now });
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(timer);
  }, [running]);

  const elapsed = formatJobDuration(jobElapsedMs(job, anchor.at, now));
  const title = job.device
    ? `${t(jobKindKey(job.kind))} · ${job.device.ip}:${job.device.port}`
    : t(jobKindKey(job.kind));

  const counts: string[] = [];
  if (job.processed !== null && job.total !== null) {
    counts.push(`${formatJobCount(job.processed, lang)} / ${formatJobCount(job.total, lang)}`);
  } else if (job.processed !== null) {
    counts.push(formatJobCount(job.processed, lang));
  }
  if (job.stored !== null) {
    counts.push(t('jobStored', { n: formatJobCount(job.stored, lang) }));
  }

  return (
    <div
      className="job-progress"
      role="progressbar"
      aria-label={title}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent ?? undefined}
    >
      <Space direction="vertical" size={4} style={{ width: '100%' }}>
        <Space wrap style={{ justifyContent: 'space-between', width: '100%' }}>
          <Typography.Text strong>{title}</Typography.Text>
          <Typography.Text type="secondary">
            {t(jobPhaseKey(job.phase))} · {t('jobElapsed', { time: elapsed })}
          </Typography.Text>
        </Space>
        {percent !== null ? (
          <Progress
            percent={percent}
            status={job.state === 'done' ? 'success' : job.state === 'failed' ? 'exception' : 'active'}
            format={(p) => `${p}%`}
          />
        ) : (
          <div className="job-progress-track">
            <div className={running ? 'job-progress-bar' : 'job-progress-bar job-progress-bar-failed'} />
          </div>
        )}
        {(counts.length > 0 || job.message) && (
          <Space wrap size="middle">
            {counts.length > 0 && <Typography.Text>{counts.join(' · ')}</Typography.Text>}
            {job.message && <Typography.Text type="secondary">{job.message}</Typography.Text>}
          </Space>
        )}
      </Space>
    </div>
  );
}
