import { useState } from 'react'

import { useStore } from '@/app/store'
import { Sheet } from '@/components/Sheet'
import sheet from '@/components/Sheet.module.css'
import { Button, Prose } from '@/components/ui'
import controls from '@/components/ui.module.css'
import { atLeast, bytes, count } from '@/lib/format'
import type { CautionKind, MovePlan, MoveRequest, PlannedItem } from '@/lib/types'

import {
  IMPACT_WORDS,
  canConfirm,
  confirmLabel,
  restoreLines,
  shapeLine,
  worthAnotherLook,
} from './reviewing'

/**
 * What a move will do, before it does it.
 *
 * Every way of moving something opens this. It shows the exact path of each
 * thing, whether it is a file or a whole folder, why Scuttle noticed it, what
 * it is unsure of, where it goes and how it comes back. Cautions are accepted
 * here once each, for the whole move, never file by file; and the core refuses
 * anything whose caution was not accepted, whatever this screen does.
 */
export function Review() {
  const { review, closeReview, confirmReview, reviewAgain } = useStore()
  // Keyed by the request it was given for, so a new review starts with
  // nothing accepted by construction rather than by an effect resetting it.
  const [accepted, setAccepted] = useState<{ for: MoveRequest | null; kinds: Set<CautionKind> }>({
    for: null,
    kinds: new Set(),
  })
  if (!review) return null

  const { plan } = review
  const again = plan ? worthAnotherLook(plan) : []
  const acknowledged: ReadonlySet<CautionKind> =
    accepted.for === review.request ? accepted.kinds : new Set()
  const toggle = (kind: CautionKind) => {
    const next = new Set(acknowledged)
    if (!next.delete(kind)) next.add(kind)
    setAccepted({ for: review.request, kinds: next })
  }

  return (
    <Sheet
      about="review"
      title="Review this cleanup"
      summary={plan ? summary(plan) : 'Checking exactly what would move…'}
      onClose={closeReview}
      footer={
        <>
          <Button data-autofocus onClick={closeReview}>
            {plan && plan.ready === 0 ? 'Close' : 'Cancel'}
          </Button>
          {again.length > 0 && (
            <Button onClick={() => void reviewAgain(again)}>Check again</Button>
          )}
          {plan && plan.ready > 0 && (
            <Button
              kind="primary"
              disabled={!canConfirm(plan, acknowledged)}
              onClick={() => void confirmReview([...acknowledged])}
            >
              {confirmLabel(plan)}
            </Button>
          )}
        </>
      }
    >
      {plan && (
        <>
          <ul className={sheet.items}>
            {/* What will not move, and why, comes first: it is the part that
                differs from what was asked for. */}
            {[...plan.items.filter(stays), ...plan.items.filter((i) => !stays(i))].map((item) => (
              <Item
                key={`${item.finding_id}-${item.path}`}
                item={item}
                brief={plan.items.length > 3}
              />
            ))}
          </ul>

          {plan.cautions.length > 0 && (
            <fieldset className={sheet.group}>
              <legend>Confirm before moving</legend>
              {plan.cautions.map((group) => (
                <label key={group.kind} className={sheet.accept}>
                  <input
                    type="checkbox"
                    className={controls.tick}
                    checked={acknowledged.has(group.kind)}
                    onChange={() => toggle(group.kind)}
                  />
                  <span>
                    {group.headline}{' '}
                    <span>
                      {plan.ready > 1 && `Applies to ${group.count} of ${plan.ready}. `}I understand,
                      move it anyway.
                    </span>
                  </span>
                </label>
              ))}
            </fieldset>
          )}

          <section className={sheet.group}>
            <h3>Where it goes</h3>
            {plan.drawers.map((folder) => (
              <p key={folder} className={`${sheet.path} selectable`}>
                {folder}
              </p>
            ))}
            {plan.drawers.length > 1 && (
              <p>Everything stays on its own drive, so nothing is copied from one to another.</p>
            )}
            {restoreLines(plan).map((line) => (
              <p key={line}>{line}</p>
            ))}
          </section>
        </>
      )}
    </Sheet>
  )
}

function summary(plan: MovePlan): string {
  const refused = plan.items.filter((i) => i.status === 'refused').length
  if (plan.ready === 0) {
    return refused === 1
      ? 'This cannot be moved. The reason is below.'
      : 'None of these can be moved. The reasons are below.'
  }
  const tail =
    refused > 0 ? ` ${refused} will stay where ${refused === 1 ? 'it is' : 'they are'}.` : ''
  return `${count(plan.ready, 'item')}, ${bytes(plan.ready_bytes)}, will move to quarantine.${tail}`
}

const stays = (item: PlannedItem) => item.status !== 'ready'

/**
 * One thing that would move. In a long list only what it is and what it costs
 * are in sight; the exact place and the reasons are one click away.
 */
function Item({ item, brief }: { item: PlannedItem; brief: boolean }) {
  const why = (
    <>
      {item.path && <p className={`${sheet.path} selectable`}>{item.path}</p>}
      {item.pieces.length > 0 && (
        <p className={`${sheet.path} selectable`}>
          {item.pieces.join(', ')}
          {item.contains !== null &&
            item.contains > item.pieces.length &&
            ` and ${(item.contains - item.pieces.length).toLocaleString('en-US')} more`}
        </p>
      )}
      {item.status === 'ready' && <Reasons item={item} />}
    </>
  )
  return (
    <li data-stays={stays(item) || undefined}>
      <p className={sheet.line}>
        <span>{item.display_name}</span>
        <span>{atLeast(item.size, item.size_is_lower_bound === true)}</span>
      </p>
      {stays(item) && item.note && (
        <p className={sheet.why}>
          <Prose>{item.note}</Prose>
        </p>
      )}
      <p className={sheet.small}>
        {shapeLine(item)} <Prose>{item.cost ?? `${IMPACT_WORDS[item.impact]}.`}</Prose>
      </p>
      {item.status === 'ready' && item.cautions.length > 0 && (
        <p className={sheet.warn}>
          <Prose>{item.cautions.map((c) => c.detail).join(' ')}</Prose>
        </p>
      )}
      {brief ? (
        <details className={sheet.more}>
          <summary>Location and reasons</summary>
          {why}
        </details>
      ) : (
        why
      )}
    </li>
  )
}

function Reasons({ item }: { item: PlannedItem }) {
  const shown = [
    ...item.reasons.filter((r) => !r.negative).slice(0, 3),
    ...item.reasons.filter((r) => r.negative).slice(0, 3),
  ]
  if (shown.length === 0) return null
  return (
    <ul className={sheet.reasons}>
      {shown.map((r) => (
        <li key={r.summary} data-negative={r.negative}>
          <Prose>{r.summary}</Prose>
        </li>
      ))}
    </ul>
  )
}
