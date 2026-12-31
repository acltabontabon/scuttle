import { Track } from '@/components/ui'
import type { MoveSnapshot } from '@/lib/types'

import { describeReport } from './phrasing'
import { announcement, isTerminal, trackFor } from './progress'

const CHECKING = 'Checking the selection'

/**
 * How far a move has come. Work of unknown size gets no percentage, and
 * nothing looks full until quarantine's records are written.
 */
export function MoveTrack({ snapshot }: { snapshot: MoveSnapshot | null }) {
  const track = snapshot ? trackFor(snapshot) : null
  const unknown = !track || track.mode === 'indeterminate'
  const counted = track?.mode === 'determinate' && snapshot !== null && (snapshot.total ?? 0) > 0
  return (
    <>
      <Track
        fraction={unknown ? null : track.fraction}
        label="Moving to quarantine"
        text={track?.valueText ?? CHECKING}
        now={counted ? snapshot.processed : undefined}
        max={counted ? snapshot.total! : undefined}
      />
      {/* The phase is announced, and only when it changes. The counts move
          many times a second and are left to the progress bar. */}
      <span className="visually-hidden" role="status">
        {announcement(snapshot, true)}
      </span>
    </>
  )
}

/** What is happening, in words, and the real counts beside it. */
export function MoveLine({ snapshot }: { snapshot: MoveSnapshot | null }) {
  const track = snapshot ? trackFor(snapshot) : null
  return <>{[track?.label ?? CHECKING, track?.detail].filter(Boolean).join(' · ')}</>
}

/** A few words for a finished move that left something to look at. */
export function chipText(snapshot: MoveSnapshot): string | null {
  if (!isTerminal(snapshot.phase) || !snapshot.report) return null
  const report = snapshot.report
  if (report.notice) return 'Needs attention'
  if (report.outcome === 'cancelled') return 'Stopped'
  if (report.failed > 0) return `${report.failed.toLocaleString('en-US')} not moved`
  if (report.skipped > 0) return `${report.skipped.toLocaleString('en-US')} skipped`
  return describeReport(report).hasDetails ? 'See details' : null
}
