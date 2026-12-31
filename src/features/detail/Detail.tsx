import { useEffect, useRef, useState } from 'react'

import { useStore } from '@/app/store'
import { Menu, type MenuAt } from '@/components/Menu'
import { Button, IconButton, LevelTag, Link, Notice, Prose } from '@/components/ui'
import { LEVEL_MEANING, levelOf } from '@/features/cleanup/levels'
import { revealLabel } from '@/features/cleanup/menus'
import { allOf, bytes, capital, findingBytes, shortPath, whenish } from '@/lib/format'
import type { Candidate } from '@/lib/types'
import {
  CATEGORY,
  CONFIDENCE_WORD,
  IMPACT_SHORT,
  RISK_MEANING,
  RISK_WORD,
} from '@/visuals/categories'

import styles from './Detail.module.css'

/** How many pieces of a finding are named before the rest are only counted. */
const PIECES = 40

/**
 * One finding, in full: what it is, why Scuttle noticed it, what speaks
 * against touching it, and what happens if it goes.
 *
 * Everything shown here comes from the core. The interface does not compute a
 * verdict, soften a warning or invent a reason.
 */
export function Detail() {
  const { detail } = useStore()
  // Every opening is a panel of its own, so nothing left open in one is open
  // in the next.
  return detail && <Panel key={detail.id} detail={detail} />
}

function Panel({ detail }: { detail: Candidate }) {
  const { openDetail, quarantine, keep, ignore, reveal, moving } = useStore()
  const [menu, setMenu] = useState<MenuAt | null>(null)
  const panel = useRef<HTMLElement>(null)

  // It opens beside what was pressed, and the focus stays there: whoever goes
  // through a list with the keyboard goes on from the same row. Escape closes
  // it from either side.
  const close = useRef(() => openDetail(null))
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) close.current()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const level = levelOf(detail)
  const { eligibility, cautions, blocked, impact } = detail.assessment
  const { origin, cost, parts, disk } = detail.details
  // Anything not protected can be chosen from here. An application folder can
  // too: this is the one place a single item is chosen on its own. It says
  // what it is, and the review that follows says it again.
  const actionable = level !== 'protected'
  const application = eligibility === 'explicit_only'
  const positive = detail.evidence.filter((e) => !e.negative)
  const negative = detail.evidence.filter((e) => e.negative)

  const exclusions: MenuAt['items'] = [
    { label: 'Exclude this from scans', run: () => void ignore(detail, 'path') },
    ...(origin?.path
      ? [{ label: `Exclude everything in ${origin.name}`, run: () => void ignore(detail, 'origin') }]
      : detail.associated_app
        ? [
            {
              label: `Exclude everything of ${detail.associated_app}`,
              run: () => void ignore(detail, 'app'),
            },
          ]
        : []),
    {
      label: `Exclude all of “${CATEGORY[detail.category].title}”`,
      run: () => void ignore(detail, 'category'),
    },
  ]

  return (
    <aside ref={panel} className={styles.panel} aria-label={`Details of ${detail.display_name}`}>
      <header className={styles.head}>
        <div>
          <h2 className={`${styles.name} selectable`}>{detail.display_name}</h2>
          <p className={styles.kind}>
            {[SHAPE[detail.target_kind], origin?.detail ?? detail.associated_app]
              .filter(Boolean)
              .join(' · ')}
          </p>
        </div>
        <IconButton icon="close" label="Close details" onClick={() => openDetail(null)} />
      </header>

      <div className={styles.body}>
        <div>
          <div className={styles.verdict}>
            <LevelTag level={level} />
            <span className={styles.size}>{findingBytes(detail)}</span>
          </div>
          <p className={styles.meaning}>{LEVEL_MEANING[level]}</p>
        </div>

        {!actionable && (
          <Notice icon="lock">
            <Prose>
              {blocked ??
                'This is in a location Scuttle does not touch. It is listed so that you know it exists.'}
            </Prose>
          </Notice>
        )}
        {application && (
          <Notice tone="warn">
            This is part of an installed application, not something left over. Scuttle never suggests
            it and never includes it in a selection. The application will probably stop working until
            you restore it.
          </Notice>
        )}
        {actionable &&
          !application &&
          cautions.map((caution) => (
            <Notice key={caution.kind} tone="warn">
              <Prose>{caution.detail}</Prose>
            </Notice>
          ))}

        {detail.remark && (
          <div className={styles.section}>
            {detail.remark.split('\n\n').map((line) => (
              <p key={line}>
                <Prose>{line}</Prose>
              </p>
            ))}
          </div>
        )}

        {actionable && (
          <section className={styles.section}>
            <h3>If it goes</h3>
            <p>
              <Prose>{cost ?? `${IMPACT_SHORT[impact]}.`}</Prose>
            </p>
          </section>
        )}

        {positive.length > 0 && (
          <section className={styles.section}>
            <h3>Why it is listed</h3>
            <Reasons of={positive} />
          </section>
        )}
        {negative.length > 0 && (
          <section className={styles.section}>
            <h3>Reasons to leave it</h3>
            <Reasons of={negative} />
          </section>
        )}

        {parts.length > 0 && (
          <section className={styles.section}>
            <h3>
              What goes: {parts.length.toLocaleString('en-US')}{' '}
              {parts.length === 1 ? 'piece' : 'pieces'} of this folder
            </h3>
            <ul className={`${styles.pieces} selectable`}>
              {parts.slice(0, PIECES).map((part) => (
                <li key={part.rel}>
                  <span>{part.rel}</span>
                  <span>{bytes(part.size)}</span>
                </li>
              ))}
            </ul>
            <p className={styles.small}>
              {parts.length > PIECES &&
                `And ${(parts.length - PIECES).toLocaleString('en-US')} more like these. `}
              The folder itself stays where it is.
            </p>
          </section>
        )}

        {detail.group.length > 1 && <Members candidate={detail} />}

        <section className={styles.section}>
          <h3>Facts</h3>
          <dl className={styles.facts}>
            {origin && <Fact name="Belongs to">{origin.name}</Fact>}
            <Fact name="Last changed">
              {detail.modified_unix === null ? 'unknown' : whenish(detail.modified_unix)}
            </Fact>
            <Fact name="Location">
              <span className={`${styles.path} selectable`}>{detail.path}</span>
            </Fact>
          </dl>
        </section>
        <details className={styles.technical}>
          <summary>Technical details</summary>
          <dl className={styles.facts}>
            <Fact name="Confidence">{CONFIDENCE_WORD[detail.confidence]}</Fact>
            <Fact name="Risk">
              {RISK_WORD[detail.risk]}. {RISK_MEANING[detail.risk]}
            </Fact>
            {disk && (
              <>
                <Fact name="File sizes">{bytes(disk.logical)}</Fact>
                <Fact name="On disk">{bytes(disk.allocated)}</Fact>
                <Fact name="Comes back">
                  {bytes(disk.reclaimable)}
                  {disk.reclaimable < disk.allocated && ', the rest is shared with files elsewhere'}
                  {disk.partial && ', at least: some of it could not be read'}
                </Fact>
              </>
            )}
            {detail.created_unix !== null && (
              <Fact name="Created">{whenish(detail.created_unix)}</Fact>
            )}
            <Fact name="Found by">{detail.detector}</Fact>
            <Fact name="Evidence">
              <span className="selectable">
                {detail.evidence
                  .map((e) => `${e.kind.kind.toLowerCase()} ${e.negative ? '−' : '+'}${Math.abs(e.weight)}`)
                  .join(', ')}
              </span>
            </Fact>
          </dl>
        </details>
      </div>

      <footer className={styles.foot}>
        <IconButton icon="external" label={revealLabel()} onClick={() => void reveal(detail)} />
        <Button onClick={() => void keep([detail])} title="Do not list it again unless it changes">
          Keep
        </Button>
        <IconButton
          icon="more"
          label="Exclude…"
          aria-haspopup="menu"
          aria-expanded={menu !== null}
          onClick={(event) => {
            const box = event.currentTarget.getBoundingClientRect()
            setMenu({ x: box.left, y: box.top - 4, items: exclusions })
          }}
        />
        <Button
          {...(application ? {} : { kind: 'primary' as const })}
          disabled={!actionable || moving}
          onClick={() => void quarantine(detail)}
        >
          {application ? 'Move application folder…' : 'Move to quarantine…'}
        </Button>
      </footer>
      {menu && <Menu at={menu} onClose={() => setMenu(null)} />}
    </aside>
  )
}

const SHAPE: Record<Candidate['target_kind'], string> = {
  file: 'File',
  directory: 'Folder',
  set: 'Parts of a folder',
}

function Fact({ name, children }: { name: string; children: React.ReactNode }) {
  return (
    <>
      <dt>{name}</dt>
      <dd>{children}</dd>
    </>
  )
}

function Reasons({ of }: { of: Candidate['evidence'] }) {
  return (
    <ul className={styles.reasons}>
      {of.map((reason, index) => (
        <li key={`${reason.summary}-${index}`} data-negative={reason.negative}>
          <Prose>{reason.summary}</Prose>
        </li>
      ))}
    </ul>
  )
}

/**
 * The copies of one file, or the shots of one burst.
 *
 * Scuttle marks the one it would keep and lets you act on any of them. It
 * selects nothing, because which copy matters is a question only the person
 * who made them can answer.
 */
function Members({ candidate }: { candidate: Candidate }) {
  const { quarantine, quarantineGroup } = useStore()
  const actionable =
    levelOf(candidate) !== 'protected' && candidate.assessment.eligibility !== 'explicit_only'

  return (
    <section className={styles.section}>
      <h3>{capital(allOf(candidate.group.length))} of them</h3>
      {actionable && (
        <div className={styles.pair}>
          <Button onClick={() => void quarantineGroup(candidate, 'newest')}>Keep the newest…</Button>
          <Button onClick={() => void quarantineGroup(candidate, 'oldest')}>Keep the oldest…</Button>
        </div>
      )}
      <ul className={styles.members}>
        {candidate.group.map((member, index) => (
          <li key={member.path}>
            <span title={member.path}>{shortPath(member.path)}</span>
            {member.suggested_keep && <em>newest</em>}
            {actionable && (
              <Link
                tone="quiet"
                onClick={() => void quarantine(candidate, index)}
                aria-label={`Move ${shortPath(member.path)} to quarantine`}
              >
                Move…
              </Link>
            )}
          </li>
        ))}
      </ul>
    </section>
  )
}
