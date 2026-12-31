import { useState } from 'react'

import { useStore } from '@/app/store'
import { useModal } from '@/components/useModal'
import { atLeast, bytes } from '@/lib/format'
import type { CautionKind, MovePlan, MoveRequest, PlannedItem } from '@/lib/types'

import {
  IMPACT_WORDS,
  canConfirm,
  confirmLabel,
  restoreLines,
  shapeLine,
  worthAnotherLook,
} from './reviewing'
import styles from './Review.module.css'

/**
 * What a move will do, before it does it.
 *
 * Every way of moving something opens this: a hand-picked batch, one item from
 * its detail sheet, a group, Scuttle's own suggestions. It shows the exact
 * path of each thing, whether it is a file or a whole folder, why Scuttle
 * noticed it, what it is unsure of, where it goes and how it comes back.
 * Cautions are accepted here once each, for the whole move — never file by
 * file — and the core refuses anything whose caution was not accepted,
 * whatever this screen does.
 */
export function Review() {
  const { review, closeReview, confirmReview, reviewAgain } = useStore()
  // Keyed by the request it was given for, so a new review starts with
  // nothing accepted by construction rather than by an effect resetting it.
  const [accepted, setAccepted] = useState<{ for: MoveRequest | null; kinds: Set<CautionKind> }>({
    for: null,
    kinds: new Set(),
  })
  const sheet = useModal<HTMLElement>(review ? 'review' : null, closeReview)
  const plan = review?.plan ?? null
  const again = plan ? worthAnotherLook(plan) : []

  if (!review) return null

  const acknowledged: ReadonlySet<CautionKind> =
    accepted.for === review.request ? accepted.kinds : new Set()
  const toggle = (kind: CautionKind) => {
    const next = new Set(acknowledged)
    if (next.has(kind)) next.delete(kind)
    else next.add(kind)
    setAccepted({ for: review.request, kinds: next })
  }

  return (
    <>
      <div className={styles.scrim} onClick={closeReview} />
      <section
        ref={sheet}
        className={styles.sheet}
        role="dialog"
        aria-modal="true"
        aria-labelledby="review-title"
      >
        <header className={styles.head}>
          <h2 id="review-title" className={styles.title}>
            Before anything moves
          </h2>
          {plan && <p className={styles.summary}>{summary(plan)}</p>}
        </header>

        <div className={styles.body}>
          {!plan && <p className={styles.loading}>Checking exactly what would move…</p>}

          {plan && (
            <>
              <ul className={styles.items}>
                {/* What will not move, and why, comes first: it is the part
                    that differs from what was asked for. */}
                {[...plan.items.filter(stays), ...plan.items.filter((i) => !stays(i))].map((item) => (
                  <Item
                    key={`${item.finding_id}-${item.path}`}
                    item={item}
                    brief={plan.items.length > 3}
                  />
                ))}
              </ul>

              {plan.cautions.length > 0 && (
                <fieldset className={styles.cautions}>
                  <legend className={styles.sectionTitle}>Worth knowing first</legend>
                  {plan.cautions.map((group) => (
                    <label key={group.kind} className={styles.caution}>
                      <input
                        type="checkbox"
                        checked={acknowledged.has(group.kind)}
                        onChange={() => toggle(group.kind)}
                      />
                      <span>
                        <span className={styles.cautionHead}>{group.headline}</span>
                        {plan.ready > 1 && (
                          <span className={styles.cautionCount}>
                            {' '}
                            Applies to {group.count} of {plan.ready}.
                          </span>
                        )}
                        <span className={styles.cautionAccept}> I understand, move it anyway.</span>
                      </span>
                    </label>
                  ))}
                </fieldset>
              )}

              <section className={styles.where}>
                <h3 className={styles.sectionTitle}>Where it goes</h3>
                {plan.drawers.map((drawer) => (
                  <p key={drawer} className={`${styles.path} selectable`}>
                    {drawer}
                  </p>
                ))}
                {plan.drawers.length > 1 && (
                  <p className={styles.restore}>
                    Everything stays on the drive it is on, so nothing is copied from one to another.
                  </p>
                )}
                {restoreLines(plan).map((line) => (
                  <p key={line} className={styles.restore}>
                    {line}
                  </p>
                ))}
              </section>
            </>
          )}
        </div>

        <footer className={styles.actions}>
          <button data-autofocus className={styles.action} onClick={closeReview}>
            {plan && plan.ready === 0 ? 'Close' : 'Cancel'}
          </button>
          {again.length > 0 && (
            <button className={styles.action} onClick={() => void reviewAgain(again)}>
              Look again
            </button>
          )}
          {plan && plan.ready > 0 && (
            <button
              className={`${styles.action} ${styles.primary}`}
              data-application={plan.items.some(
                (i) => i.status === 'ready' && i.impact === 'application_install',
              )}
              disabled={!canConfirm(plan, acknowledged)}
              onClick={() => void confirmReview([...acknowledged])}
            >
              {confirmLabel(plan)}
            </button>
          )}
        </footer>
      </section>
    </>
  )
}

function summary(plan: MovePlan): string {
  const refused = plan.items.filter((i) => i.status === 'refused').length
  if (plan.ready === 0) {
    return refused === 1 ? 'This one cannot move. Here is why.' : 'None of these can move. Here is why.'
  }
  const what = plan.ready === 1 ? 'One thing' : `${plan.ready} things`
  const tail = refused > 0 ? ` ${refused} will stay where ${refused === 1 ? 'it is' : 'they are'}.` : ''
  return `${what}, ${bytes(plan.ready_bytes)}, would go to the Drawer.${tail}`
}

const stays = (item: PlannedItem) => item.status !== 'ready'

/**
 * One thing that would move. In a long list only what it is and what it costs
 * are on the page; the exact place and the reasons are one click away.
 */
function Item({ item, brief }: { item: PlannedItem; brief: boolean }) {
  const why = (
    <>
      {item.path && <p className={`${styles.path} selectable`}>{item.path}</p>}
      {item.pieces.length > 0 && (
        <p className={`${styles.path} selectable`}>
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
    <li className={styles.item} data-status={item.status}>
      <div className={styles.itemHead}>
        <span className={styles.itemName}>{item.display_name}</span>
        <span className={styles.itemSize}>{atLeast(item.size, item.size_is_lower_bound === true)}</span>
      </div>
      {stays(item) && item.note && <p className={styles.note}>{item.note}</p>}
      <p className={styles.shape}>
        {shapeLine(item)} {item.cost ?? `${IMPACT_WORDS[item.impact]}.`}
      </p>
      {item.status === 'ready' && item.cautions.length > 0 && (
        <p className={styles.itemCautions}>{item.cautions.map((c) => c.detail).join(' ')}</p>
      )}
      {brief ? (
        <details className={styles.more}>
          <summary>Where and why</summary>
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
    <ul className={styles.reasons}>
      {shown.map((r) => (
        <li key={r.summary} data-negative={r.negative}>
          <span aria-hidden="true">{r.negative ? '✗' : '✓'}</span> {r.summary}
        </li>
      ))}
    </ul>
  )
}
