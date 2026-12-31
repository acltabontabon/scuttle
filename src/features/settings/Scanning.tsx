import { useCallback, useEffect, useState } from 'react'

import { Button, Link, Notice } from '@/components/ui'
import controls from '@/components/ui.module.css'
import { bytes, shortPath } from '@/lib/format'
import { api } from '@/lib/ipc'
import type { RootDescription } from '@/lib/types'

import { DryRun } from './DryRun'
import { AddFolder, Choice, Folders, Group, Row, type SectionProps } from './parts'

import styles from './Settings.module.css'

const NOWHERE = 'Scuttle needs at least one place to scan.'

export function Scanning({ settings, patch, say }: SectionProps) {
  const [usual, setUsual] = useState<RootDescription[] | null>(null)
  const [failed, setFailed] = useState(false)
  const [diagnostics, setDiagnostics] = useState(false)

  const load = useCallback(() => {
    void api
      .suggestedRoots()
      .then((next) => {
        setUsual(next)
        setFailed(false)
      })
      .catch(() => setFailed(true))
  }, [])
  useEffect(load, [load])

  const roots = usual ?? []
  const isUsual = (path: string) => roots.some((root) => root.path === path)
  // No list at all means every usual place, here as in the core. So the only
  // thing ever stored is a list with something left out.
  const scans = (path: string) =>
    settings.scan_roots.length === 0 || settings.scan_roots.includes(path)

  const toggle = (path: string) =>
    void patch((latest) => {
      const now =
        latest.scan_roots.length === 0 ? roots.map((root) => root.path) : latest.scan_roots
      const next = now.includes(path) ? now.filter((each) => each !== path) : [...now, path]
      if (next.length === 0) {
        say(NOWHERE, { tone: 'warn' })
        return {}
      }
      const all = next.length === roots.length && roots.every((root) => next.includes(root.path))
      return { scan_roots: all ? [] : next }
    })

  // Folders of one's own, and any that used to be a usual place.
  const added = [
    ...(usual ? settings.scan_roots.filter((path) => !isUsual(path)) : []),
    ...settings.added_roots,
  ]
  const add = (path: string) => {
    if (isUsual(path)) {
      if (!scans(path)) toggle(path)
      return
    }
    void patch((latest) => ({ added_roots: [...new Set([...latest.added_roots, path])] }))
  }
  const remove = (path: string) =>
    void patch((latest) => {
      const chosen = latest.scan_roots.filter((each) => each !== path)
      if (latest.scan_roots.length > 0 && chosen.length === 0) {
        say(NOWHERE, { tone: 'warn' })
        return {}
      }
      return {
        scan_roots: chosen,
        added_roots: latest.added_roots.filter((each) => each !== path),
      }
    })

  return (
    <>
      <Group
        title="Locations"
        about="Folders every scan goes through, on any drive. Projects have folders of their own, under Developer. Changes apply to the next scan."
      >
        <ul className={styles.rows}>
          {roots.map((root) => (
            <li key={root.path} className={styles.folder}>
              <label>
                <input
                  type="checkbox"
                  className={controls.tick}
                  checked={scans(root.path)}
                  onChange={() => toggle(root.path)}
                />
                {root.label}
              </label>
              <span className={styles.path} style={{ flex: '0 1 auto' }} title={root.path}>
                {shortPath(root.path)}
              </span>
            </li>
          ))}
          <Folders paths={added} onRemove={remove} />
        </ul>
        {failed && (
          <div className={styles.notice}>
            <Notice tone="warn" role="alert">
              Could not load the usual locations. <Link onClick={load}>Try again</Link>
            </Notice>
          </div>
        )}
        <div className={styles.actions}>
          <AddFolder onChosen={add} say={say}>
            Add folder…
          </AddFolder>
          <p>To always leave something out, exclude it from its menu in a list.</p>
        </div>
      </Group>

      <Group title="Thresholds">
        <div className={styles.rows}>
          <Choice
            label="Large files start at"
            hint="Files this size or larger are listed for you to look at. Being large is not a reason to remove something, and Scuttle never recommends it."
            options={[512, 1024, 4096, 10240].map((mb) => ({
              value: mb * 1024 * 1024,
              label: bytes(mb * 1024 * 1024),
            }))}
            current={settings.heavy_threshold}
            onPick={(value) => void patch({ heavy_threshold: value })}
          />
        </div>
      </Group>

      <Group title="Diagnostics">
        <div className={styles.rows}>
          <Row
            label="Dry run"
            hint="Goes through everything a scan would, and shows how each thing was classified and why. It changes nothing, and does not replace the results you have."
          >
            <Button aria-expanded={diagnostics} onClick={() => setDiagnostics(!diagnostics)}>
              {diagnostics ? 'Close' : 'Open'}
            </Button>
          </Row>
        </div>
        {diagnostics && <DryRun />}
      </Group>
    </>
  )
}
