import { useEffect, useRef, useState } from 'react'

import { useStore } from '@/app/store'
import {
  Button,
  Empty,
  Link,
  Notice,
  Page,
  PageBody,
  Segmented,
  Select,
  Tick,
  Track,
  Waiting,
} from '@/components/ui'
import { api } from '@/lib/ipc'
import { bytes, count } from '@/lib/format'
import { Icon } from '@/visuals/Icon'

import type {
  Opportunity,
  OrganizationBatch,
  OrganizationInventory,
  OrganizationKind,
  OrganizationPlan,
  OrganizationPreference,
} from './types'

import styles from './Organization.module.css'

/** As many as one operation takes. */
const MOST = 200

const readError = (error: unknown) =>
  typeof error === 'object' && error !== null && 'message' in error
    ? String(error.message)
    : String(error)
const noun = (kind: OrganizationKind, n: number) => (n === 1 ? kind.slice(0, -1) : kind)
const nameOf = (path: string) => path.split(/[/\\]/).pop() ?? path
const folderOf = (path: string) => path.slice(0, path.length - nameOf(path).length - 1)
const these = (inventory: OrganizationInventory, kind: OrganizationKind) =>
  inventory.items.filter((item) => item.kind === kind)

/** A small picture of a screenshot, once it is in sight. */
function Thumbnail({ opportunity }: { opportunity: Opportunity }) {
  const [src, setSrc] = useState<string | null>(null)
  const host = useRef<HTMLSpanElement>(null)
  useEffect(() => {
    if (opportunity.kind !== 'screenshots') return
    let live = true
    const load = () => {
      void api.organizationThumbnail(opportunity.id).then(
        (image) => {
          if (live) setSrc(image)
        },
        () => undefined,
      )
    }
    let observer: IntersectionObserver | undefined
    if (typeof IntersectionObserver === 'undefined') load()
    else {
      observer = new IntersectionObserver(
        (entries) => {
          if (!entries.some((entry) => entry.isIntersecting)) return
          observer?.disconnect()
          load()
        },
        { rootMargin: '100px' },
      )
      if (host.current) observer.observe(host.current)
    }
    return () => {
      live = false
      observer?.disconnect()
    }
  }, [opportunity.id, opportunity.kind])
  return (
    <span className={styles.thumbnail} ref={host}>
      {src ? (
        <img src={src} alt={`Preview of ${nameOf(opportunity.path)}`} />
      ) : (
        <Icon name={opportunity.kind === 'screenshots' ? 'image' : 'installer'} />
      )}
    </span>
  )
}

function HistoryButton() {
  const { go } = useStore()
  return <Button onClick={() => go({ name: 'organization_history' })}>Past moves</Button>
}

/**
 * Loose screenshots and installers, moved into an ordinary folder. This is not
 * cleanup: it frees nothing, and nothing is ever taken away.
 */
export function Organization({ kind: asked }: { kind?: OrganizationKind }) {
  const { refreshFindings } = useStore()
  const [kind, setKind] = useState<OrganizationKind>(asked ?? 'screenshots')
  const [inventory, setInventory] = useState<OrganizationInventory | null>(null)
  const [preference, setPreference] = useState<OrganizationPreference | null>(null)
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set())
  const [plan, setPlan] = useState<OrganizationPlan | null>(null)
  const [batch, setBatch] = useState<OrganizationBatch | null>(null)
  const [pending, setPending] = useState(false)
  const [error, setError] = useState<string | null>(null)
  // An answer to a question that has changed in the meantime is dropped.
  const generation = useRef(0)
  const mounted = useRef(true)
  const lead = useRef<HTMLParagraphElement>(null)

  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
      generation.current += 1
    }
  }, [])

  useEffect(() => {
    let live = true
    void Promise.all([
      api.organizationInventory().then((next) => {
        if (!live) return
        setInventory(next)
        setPicked(new Set(these(next, kind).slice(0, MOST).map((item) => item.id)))
      }),
      api.organizationPreference(kind).then((next) => {
        if (live) setPreference(next)
      }),
    ]).catch((caught) => {
      if (live) setError(readError(caught))
    })
    return () => {
      live = false
    }
  }, [kind])

  const invalidate = () => {
    generation.current += 1
    setPlan(null)
  }
  const show = (next: OrganizationKind) => {
    invalidate()
    setKind(next)
    setPreference(null)
    setError(null)
  }

  const work = async (doing: () => Promise<void>) => {
    setPending(true)
    setError(null)
    try {
      await doing()
    } catch (caught) {
      if (mounted.current) setError(readError(caught))
    } finally {
      if (mounted.current) setPending(false)
    }
  }

  const review = () => {
    if (!preference) return
    const revision = ++generation.current
    setPlan(null)
    void work(async () => {
      const { destination, grouping } = preference
      try {
        const next = await api.planOrganization(kind, [...picked], destination.id, grouping)
        if (!mounted.current || generation.current !== revision) return
        setPlan(next)
        lead.current?.focus()
      } catch (caught) {
        if (generation.current === revision) throw caught
      }
    })
  }
  const choose = () => {
    invalidate()
    void work(async () => {
      const destination = await api.chooseOrganizationDestination()
      if (!mounted.current || !destination) return
      setPreference(
        (now) =>
          now
            ? { ...now, destination }
            : { destination, grouping: kind === 'screenshots' ? 'month' : 'together' },
      )
    })
  }
  const start = () => {
    if (!plan || pending) return
    void work(async () => {
      try {
        const next = await api.startOrganization(plan.id)
        if (mounted.current) setBatch(next)
      } finally {
        if (mounted.current) setPlan(null)
      }
    })
  }

  if (batch) {
    return (
      <Page title="Organize files" actions={<HistoryButton />}>
        <PageBody>
          <div className={styles.content}>
            {error && (
              <Notice tone="warn" role="alert">
                {error}
              </Notice>
            )}
            <Batch
              initial={batch}
              focusOnMount
              onFinished={() => void refreshFindings()}
              onReviewRemaining={() =>
                void work(async () => {
                  const next = await api.organizationInventory()
                  setInventory(next)
                  setPicked(new Set(these(next, kind).slice(0, MOST).map((item) => item.id)))
                  setBatch(null)
                })
              }
            />
          </div>
        </PageBody>
      </Page>
    )
  }

  const all = inventory ? these(inventory, kind) : []
  const items = all.slice(0, MOST)
  const ready = plan?.items.filter((item) => !item.note).length ?? 0
  const partial = inventory && (inventory.partial || inventory.skipped_locations > 0)

  return (
    <Page
      title="Organize files"
      actions={
        <>
          <Segmented
            label="Show"
            value={kind}
            options={(['screenshots', 'installers'] as const).map((value) => ({
              value,
              label: value === 'screenshots' ? 'Screenshots' : 'Installers',
              count: inventory ? these(inventory, value).length : undefined,
            }))}
            onPick={show}
          />
          <HistoryButton />
        </>
      }
    >
      <PageBody>
        {error && (
          <div className={styles.content}>
            <Notice tone="warn" role="alert">
              {error}
            </Notice>
            {!preference && <Button onClick={choose}>Choose another folder</Button>}
          </div>
        )}
        {!inventory && !error && <Waiting what="Loading the last scan…" />}
        {inventory && items.length === 0 && (
          <Empty icon="organize" title={`No loose ${kind}`}>
            The last scan found no {kind} lying around on the Desktop, in Downloads or in Documents.
          </Empty>
        )}
        {items.length > 0 && (
          <div className={styles.content}>
            <p className={styles.lead} tabIndex={-1} ref={lead}>
              {plan
                ? 'This is where each file would go. Nothing has moved yet.'
                : `Move loose ${kind} from the Desktop, Downloads and Documents into one folder. This frees no space, and every move can be undone.`}
            </p>
            {preference && (
              <div className={styles.destination}>
                <div>
                  <span>Destination</span>
                  <p className={`${styles.path} selectable`}>{preference.destination.path}</p>
                </div>
                {kind === 'screenshots' && (
                  <span className={styles.grouping}>
                    Folders
                    <Select
                      label="Folders"
                      value={preference.grouping}
                      disabled={pending}
                      options={[
                        { value: 'month', label: 'One for each month' },
                        { value: 'together', label: 'None, all together' },
                      ]}
                      onPick={(grouping) => {
                        invalidate()
                        setPreference({ ...preference, grouping })
                      }}
                    />
                  </span>
                )}
                <Button disabled={pending} onClick={choose}>
                  Change folder
                </Button>
              </div>
            )}
            {partial && <Notice>The last scan did not see everything, so there may be more.</Notice>}
            <div>
              <div className={styles.all}>
                <Tick
                  checked={items.every((item) => picked.has(item.id))}
                  some={picked.size > 0}
                  disabled={pending}
                  label={`Select all ${items.length}`}
                  onClick={() => {
                    invalidate()
                    setPicked(
                      new Set(
                        items.every((item) => picked.has(item.id))
                          ? []
                          : items.map((item) => item.id),
                      ),
                    )
                  }}
                />
                {all.length > MOST
                  ? `The first ${MOST} of ${all.length.toLocaleString('en-US')}. The rest comes after these.`
                  : count(items.length, 'file')}
              </div>
              <ul className={styles.files}>
                {items.map((item) => {
                  const planned = plan?.items.find((each) => each.opportunity.id === item.id)
                  return (
                    <li key={item.id} className={styles.file}>
                      <Tick
                        checked={picked.has(item.id)}
                        disabled={pending}
                        label={`Organize ${nameOf(item.path)}`}
                        onClick={() => {
                          invalidate()
                          const next = new Set(picked)
                          if (!next.delete(item.id)) next.add(item.id)
                          setPicked(next)
                        }}
                      />
                      <Thumbnail opportunity={item} />
                      <div className={`${styles.text} selectable`}>
                        <strong>{nameOf(item.path)}</strong>
                        {planned ? (
                          <p className={styles.target}>→ {planned.destination}</p>
                        ) : (
                          <p className={styles.from}>{folderOf(item.path)}</p>
                        )}
                        {planned?.note && <p className={styles.caution}>{planned.note}</p>}
                      </div>
                      <span className={styles.size}>{bytes(item.identity.size)}</span>
                    </li>
                  )
                })}
              </ul>
            </div>
          </div>
        )}
      </PageBody>
      {items.length > 0 && (
        <div className={styles.bar} role="region" aria-label="Selected">
          <div>
            <p role="status">
              {plan
                ? `${count(ready, 'file')} ready to move`
                : `${count(picked.size, 'file')} selected`}
            </p>
            {plan?.items.some((item) => item.cross_volume && !item.note) && (
              <p className={styles.muted}>
                These go to another drive: the contents are verified before the originals are
                removed. Extended attributes, alternate data streams and custom access rules are not
                carried over.
              </p>
            )}
          </div>
          {plan && (
            <Button kind="plain" disabled={pending} onClick={invalidate}>
              Back
            </Button>
          )}
          <Button
            kind="primary"
            disabled={pending || !preference || (plan ? ready === 0 : picked.size === 0)}
            onClick={plan ? start : review}
          >
            {pending ? 'Checking…' : plan ? `Move ${ready} ${noun(kind, ready)}` : 'Review move…'}
          </Button>
        </div>
      )}
    </Page>
  )
}

/** One move into a folder: how far it is, or what came of it. */
function Batch({
  initial,
  onFinished,
  onReviewRemaining,
  focusOnMount = false,
}: {
  initial: OrganizationBatch
  onFinished?: () => void
  onReviewRemaining?: () => void
  focusOnMount?: boolean
}) {
  const { go } = useStore()
  const [batch, setBatch] = useState(initial)
  const [error, setError] = useState<string | null>(null)
  const [pending, setPending] = useState(false)
  const finished = useRef(onFinished)
  const title = useRef<HTMLHeadingElement>(null)
  const wasRunning = useRef(initial.running)

  useEffect(() => {
    finished.current = onFinished
  }, [onFinished])
  useEffect(() => {
    if (focusOnMount) title.current?.focus()
  }, [focusOnMount])
  useEffect(() => {
    if (!batch.running) return
    let live = true
    let timer: ReturnType<typeof setTimeout>
    const poll = async () => {
      try {
        const next = await api.organizationStatus(batch.id)
        if (live) {
          setBatch((now) => (next.revision > now.revision ? next : now))
          setError(null)
          if (!next.running) return
        }
      } catch (caught) {
        if (live) setError(readError(caught))
      }
      if (live) timer = setTimeout(() => void poll(), 500)
    }
    timer = setTimeout(() => void poll(), 250)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [batch.id, batch.running])
  useEffect(() => {
    if (wasRunning.current && !batch.running) {
      finished.current?.()
      title.current?.focus()
    }
    wasRunning.current = batch.running
  }, [batch.running])

  const act = async (doing: () => Promise<void>) => {
    if (pending) return
    setPending(true)
    setError(null)
    try {
      await doing()
    } catch (caught) {
      setError(readError(caught))
    } finally {
      setPending(false)
    }
  }

  const tally = (...status: OrganizationBatch['items'][number]['status'][]) =>
    batch.items.filter((item) => status.includes(item.status)).length
  const moved = tally('moved')
  const undone = tally('undone')
  const left = tally('failed', 'cancelled', 'pending')
  const attention = tally('attention')
  const settled = batch.items.length - tally('pending', 'moving', 'undoing')

  return (
    <section className={styles.batch}>
      <div>
        <h2 ref={title} tabIndex={-1}>
          {batch.running
            ? batch.undoing
              ? 'Putting files back…'
              : 'Moving files…'
            : batch.undoing
              ? `${count(undone, 'file')} moved back`
              : `${moved.toLocaleString('en-US')} ${noun(batch.kind, moved)} moved`}
        </h2>
        <p className={styles.muted}>{new Date(batch.created_unix * 1000).toLocaleString()}</p>
      </div>
      <p className={`${styles.path} selectable`}>{batch.preference.destination.path}</p>
      {batch.running && (
        <Track
          label="Progress"
          fraction={(batch.undoing ? undone : settled) / Math.max(1, batch.items.length)}
        />
      )}
      <p className={styles.muted} role="status">
        {[
          `${moved} moved`,
          undone > 0 && `${undone} moved back`,
          left > 0 && `${left} left in place`,
          attention > 0 && `${attention} to look at`,
        ]
          .filter(Boolean)
          .join(' · ')}
      </p>
      {(error || batch.error) && (
        <Notice tone="warn" role="alert">
          {error ?? batch.error}
        </Notice>
      )}
      <div className={styles.actions}>
        {batch.running ? (
          <Button
            disabled={pending}
            onClick={() => void act(() => api.cancelOrganization(batch.id))}
          >
            Stop after this file
          </Button>
        ) : (
          <>
            <Button
              icon="restore"
              title="Files edited since, and places where something else is now, are left alone"
              disabled={pending || moved === 0}
              onClick={() =>
                void act(async () => setBatch(await api.undoOrganization(batch.id)))
              }
            >
              Undo
            </Button>
            <Button
              disabled={pending}
              onClick={() => void act(() => api.revealOrganization(batch.id))}
            >
              Open folder
            </Button>
            {left > 0 && (
              <Button
                disabled={pending}
                onClick={onReviewRemaining ?? (() => go({ name: 'organize', kind: batch.kind }))}
              >
                Review the remaining files
              </Button>
            )}
          </>
        )}
      </div>
      <details>
        <summary>{count(batch.items.length, 'file')} in detail</summary>
        <ul className="selectable">
          {batch.items.map((record) => (
            <li key={record.file.opportunity.id}>
              <strong>{nameOf(record.file.opportunity.path)}</strong>, {record.status}
              <p className={styles.from}>{record.file.opportunity.path}</p>
              <p className={styles.target}>→ {record.file.destination}</p>
              {record.note && <p className={styles.caution}>{record.note}</p>}
            </li>
          ))}
        </ul>
      </details>
    </section>
  )
}

export function OrganizationHistory() {
  const { go, refreshFindings } = useStore()
  const [batches, setBatches] = useState<OrganizationBatch[]>([])
  const [page, setPage] = useState(0)
  const [pending, setPending] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [retry, setRetry] = useState(0)
  useEffect(() => {
    let live = true
    void api.organizationHistory(page * 20).then(
      (next) => {
        if (!live) return
        setBatches(next)
        setError(null)
        setPending(false)
      },
      (caught) => {
        if (!live) return
        setError(readError(caught))
        setPending(false)
      },
    )
    return () => {
      live = false
    }
  }, [page, retry])
  const turn = (to: number) => {
    setPending(true)
    setPage(to)
  }

  return (
    <Page
      title="Past moves"
      actions={<Button onClick={() => go({ name: 'organize' })}>Organize files</Button>}
    >
      <PageBody>
        {pending && <Waiting what="Loading past moves…" />}
        {!pending && !error && batches.length === 0 && (
          <Empty icon="organize" title="No moves yet">
            Files you organize are listed here, and each move can be undone.
          </Empty>
        )}
        <div className={styles.content}>
          {error && (
            <Notice tone="warn" role="alert">
              {error}{' '}
              <Link
                onClick={() => {
                  setPending(true)
                  setRetry((n) => n + 1)
                }}
              >
                Try again
              </Link>
            </Notice>
          )}
          {!pending &&
            !error &&
            batches.map((batch) => (
              <Batch
                key={`${batch.id}-${retry}`}
                initial={batch}
                onFinished={() => void refreshFindings()}
              />
            ))}
          {(page > 0 || batches.length === 20) && (
            <div className={styles.actions}>
              <Button disabled={page === 0 || pending} onClick={() => turn(page - 1)}>
                Newer
              </Button>
              <Button disabled={batches.length < 20 || pending} onClick={() => turn(page + 1)}>
                Older
              </Button>
            </div>
          )}
        </div>
      </PageBody>
    </Page>
  )
}
