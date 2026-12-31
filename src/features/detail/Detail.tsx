import { useState } from 'react'

import { useStore } from '@/app/store'
import { useModal } from '@/components/useModal'
import { LEVEL_MEANING, LEVEL_NAME, levelOf } from '@/features/findings/levels'
import { allOf, bytes, capital, findingBytes, shortPath, whenish } from '@/lib/format'
import { platform } from '@/lib/platform'
import type { Candidate } from '@/lib/types'
import { CONFIDENCE_WORD, RISK_MEANING, RISK_WORD } from '@/visuals/CategoryMeta'
import { Glyph } from '@/visuals/Glyph'

import styles from './Detail.module.css'

/** How many pieces of a finding are named before the rest are only counted. */
const PIECES = 40

/**
 * One finding, in full.
 *
 * This is the screen where the product either earns trust or does not, so it
 * is allowed to be more conventional than the rest: the reader is deciding
 * something, and composition should not get in the way of that.
 *
 * Everything shown here comes from the core. The interface does not compute a
 * verdict, soften a warning or invent a reason.
 */
export function Detail() {
  const { detail } = useStore()
  // Every opening is a sheet of its own, so nothing left open in one is open
  // in the next.
  return detail && <Sheet key={detail.id} detail={detail} />
}

function Sheet({ detail }: { detail: Candidate }) {
  const { openDetail, quarantine, keep, ignore, reveal, moving } = useStore()
  const [menuOpen, setMenuOpen] = useState(false)
  const sheet = useModal<HTMLElement>(detail.id, () =>
    menuOpen ? setMenuOpen(false) : openDetail(null),
  )

  const level = levelOf(detail)
  const { eligibility, cautions, blocked } = detail.assessment
  const { origin, cost, parts, disk } = detail.details
  // Anything not blocked can be chosen from here. An application folder can
  // too — this is the one place a single item is chosen on its own — but it
  // says what it is, and the review that follows says it again.
  const actionable = level !== 'protected'
  const application = eligibility === 'explicit_only'
  const positive = detail.evidence.filter((e) => !e.negative)
  const negative = detail.evidence.filter((e) => e.negative)

  return (
    <>
      <div className={styles.scrim} onClick={() => openDetail(null)} />
      <aside
        ref={sheet}
        className={styles.sheet}
        role="dialog"
        aria-modal="true"
        aria-label={detail.display_name}
      >
        <header className={styles.head}>
          <span className={styles.headGlyph}>
            <Glyph category={detail.category} size={30} />
          </span>
          <div className={styles.headText}>
            <h2 className={styles.name}>{detail.display_name}</h2>
            <p className={styles.category}>
              {[SHAPE[detail.target_kind], origin?.detail ?? detail.associated_app]
                .filter(Boolean)
                .join(' · ')}
            </p>
          </div>
          <button
            data-autofocus
            className={styles.close}
            onClick={() => openDetail(null)}
            aria-label="Close"
          >
            ×
          </button>
        </header>

        <div className={styles.body}>
          <div className={styles.verdict}>
            <div className={styles.verdictItem}>
              <span className={styles.verdictValue} data-level={level}>
                {LEVEL_NAME[level]}
              </span>
              <span className={styles.verdictMeaning}>{LEVEL_MEANING[level]}</span>
            </div>
            <div className={styles.verdictItem}>
              <span className={styles.verdictSize}>{findingBytes(detail)}</span>
              <span className={styles.verdictMeaning}>
                {actionable ? 'would come back' : 'on the disk'}
              </span>
            </div>
          </div>

          {/*
            Safety copy. Plain, serious, and never funny — this is the point
            where a joke would cost someone their files.
          */}
          {!actionable && (
            <p className={styles.notice}>
              {blocked ??
                'This is in a location Scuttle will not touch. It is shown here so you know it exists.'}
            </p>
          )}
          {application && (
            <p className={styles.notice}>
              This is part of an installed application, not something left over. Scuttle will
              never suggest moving it or include it in a batch. If you move it anyway, the
              application will probably stop working until you put it back.
            </p>
          )}
          {actionable && !application && cautions.length > 0 && (
            <ul className={styles.cautionList}>
              {cautions.map((caution) => (
                <li key={caution.kind}>{caution.detail}</li>
              ))}
            </ul>
          )}

          {detail.remark && <p className={styles.remark}>{detail.remark}</p>}

          {cost && actionable && (
            <section className={styles.section}>
              <h3 className={styles.sectionTitle}>If it goes</h3>
              <p className={styles.cost}>{cost}</p>
            </section>
          )}

          <section className={styles.section}>
            <h3 className={styles.sectionTitle}>Why Scuttle noticed</h3>
            <Reasons of={positive} mark="✓" />
          </section>

          {negative.length > 0 && (
            <section className={styles.section}>
              <h3 className={styles.sectionTitle}>Reasons to leave it alone</h3>
              <Reasons of={negative} mark="✗" />
            </section>
          )}

          {parts.length > 0 && (
            <section className={styles.section}>
              <h3 className={styles.sectionTitle}>
                What goes: {parts.length.toLocaleString('en-US')}{' '}
                {parts.length === 1 ? 'piece' : 'pieces'}
              </h3>
              <ul className={`${styles.pieces} selectable`}>
                {parts.slice(0, PIECES).map((part) => (
                  <li key={part.rel}>
                    <span className={styles.pieceName}>{part.rel}</span>
                    <span>{bytes(part.size)}</span>
                  </li>
                ))}
              </ul>
              {parts.length > PIECES && (
                <p className={styles.pieceNote}>
                  And {(parts.length - PIECES).toLocaleString('en-US')} more like these.
                </p>
              )}
              <p className={styles.pieceNote}>The folder they are in stays where it is.</p>
            </section>
          )}

          {detail.group.length > 1 && <Members candidate={detail} />}

          <section className={styles.section}>
            <h3 className={styles.sectionTitle}>Facts</h3>
            <dl className={styles.facts}>
              <Fact name="Changed">{whenish(detail.modified_unix)}</Fact>
              {origin && <Fact name="Part of">{origin.name}</Fact>}
              <Fact name="Where">
                <span className={`${styles.path} selectable`} title={detail.path}>
                  {shortPath(detail.path)}
                </span>
              </Fact>
            </dl>
            <details className={styles.technical}>
              <summary>Technical details</summary>
              <dl className={styles.facts}>
                <Fact name="Full path">
                  <span className={`${styles.path} selectable`}>{detail.path}</span>
                </Fact>
                <Fact name="Confidence">{CONFIDENCE_WORD[detail.confidence]}</Fact>
                <Fact name="Risk">
                  {RISK_WORD[detail.risk]}. {RISK_MEANING[detail.risk]}
                </Fact>
                {disk && (
                  <>
                    <Fact name="In the files">{bytes(disk.logical)}</Fact>
                    <Fact name="On the disk">{bytes(disk.allocated)}</Fact>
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
                  {detail.evidence
                    .map((e) => `${e.kind.kind.toLowerCase()} ${e.negative ? '−' : '+'}${Math.abs(e.weight)}`)
                    .join(', ')}
                </Fact>
              </dl>
            </details>
          </section>
        </div>

        <footer className={styles.actions}>
          <button className={styles.action} onClick={() => void reveal(detail)}>
            Show in {platform() === 'windows' ? 'Explorer' : 'Finder'}
          </button>

          <div className={styles.ignoreWrap}>
            <button
              className={styles.action}
              onClick={() => setMenuOpen(!menuOpen)}
              aria-expanded={menuOpen}
              aria-haspopup="menu"
            >
              Keep
            </button>
            {menuOpen && (
              <div className={styles.menu} role="menu">
                <MenuItem onPick={() => void keep([detail])}>
                  Keep it, unless something about it changes
                </MenuItem>
                <MenuItem onPick={() => void ignore(detail, 'path')}>
                  Never mention this again
                </MenuItem>
                {origin?.path && (
                  <MenuItem onPick={() => void ignore(detail, 'origin')}>
                    Never mention anything in {origin.name}
                  </MenuItem>
                )}
                {!origin?.path && detail.associated_app && (
                  <MenuItem onPick={() => void ignore(detail, 'app')}>
                    Never mention {detail.associated_app}
                  </MenuItem>
                )}
                <MenuItem onPick={() => void ignore(detail, 'category')}>
                  Never look for this kind of thing
                </MenuItem>
              </div>
            )}
          </div>

          <button
            className={`${styles.action} ${application ? '' : styles.primary}`}
            disabled={!actionable || moving}
            onClick={() => void quarantine(detail)}
            title={
              !actionable
                ? 'Scuttle will not act on this one.'
                : application
                  ? 'Review moving this application folder. Nothing moves until you confirm.'
                  : 'Review what would move. Nothing moves until you confirm.'
            }
          >
            {application ? 'Move this application folder…' : 'Put in the Drawer…'}
          </button>
        </footer>
      </aside>
    </>
  )
}

const SHAPE: Record<Candidate['target_kind'], string> = {
  file: 'File',
  directory: 'Folder',
  set: 'Pieces of a folder',
}

function MenuItem({ onPick, children }: { onPick: () => void; children: React.ReactNode }) {
  return (
    <button className={styles.menuItem} role="menuitem" onClick={onPick}>
      {children}
    </button>
  )
}

function Fact({ name, children }: { name: string; children: React.ReactNode }) {
  return (
    <>
      <dt className={styles.factKey}>{name}</dt>
      <dd className={styles.factValue}>{children}</dd>
    </>
  )
}

function Reasons({ of, mark }: { of: Candidate['evidence']; mark: '✓' | '✗' }) {
  return (
    <ul className={styles.evidence}>
      {of.map((reason, index) => (
        <li
          key={`${reason.summary}-${index}`}
          className={styles.reason}
          data-negative={reason.negative}
        >
          <span className={styles.mark} aria-hidden="true">
            {mark}
          </span>
          <span className={styles.reasonText}>{reason.summary}</span>
        </li>
      ))}
    </ul>
  )
}

/**
 * The members of a group finding.
 *
 * Scuttle marks the copy it would keep and lets you act on any of them. It
 * does not pre-select anything, because which duplicate matters is a question
 * only the person who made them can answer.
 */
function Members({ candidate }: { candidate: Candidate }) {
  const { quarantine, quarantineGroup } = useStore()
  // Copies are a person's own files: theirs to choose among, with any caution
  // shown in the review. Only application files are held back from this.
  const actionable =
    levelOf(candidate) !== 'protected' && candidate.assessment.eligibility !== 'explicit_only'

  return (
    <section className={styles.section}>
      <h3 className={styles.sectionTitle}>{capital(allOf(candidate.group.length))} of them</h3>

      {/*
        The bulk choices. Scuttle decides *which* copy survives from the dates
        it recorded; the button only names the intent.
      */}
      {actionable && (
        <div className={styles.groupActions}>
          <button
            className={styles.groupAction}
            onClick={() => void quarantineGroup(candidate, 'newest')}
          >
            Keep the newest
          </button>
          <button
            className={styles.groupAction}
            onClick={() => void quarantineGroup(candidate, 'oldest')}
          >
            Keep the oldest
          </button>
          <span className={styles.groupHint}>
            The rest go to the Drawer, where you can still get them back.
          </span>
        </div>
      )}
      <ul className={styles.members}>
        {candidate.group.map((member, index) => (
          <li key={member.path} className={styles.member}>
            <span className={styles.memberPath} title={member.path}>
              {shortPath(member.path)}
            </span>
            {member.suggested_keep ? (
              <span className={styles.memberKeep}>newest</span>
            ) : (
              <span />
            )}
            {actionable ? (
              <button
                className={styles.memberAction}
                onClick={() => void quarantine(candidate, index)}
                aria-label={`Put ${shortPath(member.path)} in the Drawer`}
              >
                Drawer
              </button>
            ) : (
              <span />
            )}
          </li>
        ))}
      </ul>
    </section>
  )
}
