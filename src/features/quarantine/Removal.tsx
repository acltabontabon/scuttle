import { useStore } from '@/app/store'
import { Sheet } from '@/components/Sheet'
import sheet from '@/components/Sheet.module.css'
import { Button, Notice, Track } from '@/components/ui'
import { allOf, bytes, count, shortPath } from '@/lib/format'
import { platform } from '@/lib/platform'

import { sum } from './held'

/**
 * The only irreversible step in the application.
 *
 * It names everything that would go, says what comes back, and does nothing
 * until it is told to. What it removes is what it showed: anything that
 * reaches quarantine while this is open is not part of it.
 */
export function Removal() {
  const { removal, confirmRemoval, closeRemoval } = useStore()
  if (!removal) return null

  const { items, running, progress } = removal
  const own = items.filter((item) => item.keep !== false).length

  return (
    <Sheet
      about="removal"
      alert
      title={
        items.length === 1
          ? `Permanently remove ${items[0]!.display_name}?`
          : `Permanently remove ${items.length} items?`
      }
      summary={
        <>
          This frees {bytes(sum(items))}. It cannot be undone: nothing goes to the{' '}
          {platform() === 'windows' ? 'Recycle Bin' : 'Trash'}, and nothing can be restored
          afterwards.
        </>
      }
      onClose={closeRemoval}
      footer={
        <>
          {running && (
            <div className={sheet.progress} role="status">
              <span>
                {progress
                  ? `${progress.done} of ${progress.total} removed · ${bytes(progress.bytes)} freed`
                  : 'Removing…'}
              </span>
              <Track
                label="Removing permanently"
                fraction={progress ? progress.done / Math.max(1, progress.total) : null}
              />
            </div>
          )}
          <Button data-autofocus disabled={running} onClick={closeRemoval}>
            Cancel
          </Button>
          <Button kind="danger" disabled={running} onClick={() => void confirmRemoval()}>
            {running
              ? 'Removing…'
              : items.length === 1
                ? 'Remove permanently'
                : `Remove ${allOf(items.length)} permanently`}
          </Button>
        </>
      }
    >
      {own > 0 && (
        <Notice tone="danger">
          {own === items.length
            ? own === 1
              ? 'It may not be possible to get this again.'
              : 'It may not be possible to get these again.'
            : `It may not be possible to get ${count(own, 'of these', 'of these')} again.`}
        </Notice>
      )}
      <ul className={sheet.items}>
        {items.map((item) => (
          <li key={item.id}>
            <p className={sheet.line}>
              <span>{item.display_name}</span>
              <span>{bytes(item.size)}</span>
            </p>
            <p className={sheet.small} title={item.original_path}>
              {shortPath(item.original_path)}
              {own > 0 && own < items.length && item.keep !== false && ' · may not be replaceable'}
            </p>
          </li>
        ))}
      </ul>
    </Sheet>
  )
}
