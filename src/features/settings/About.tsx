import { useEffect, useState } from 'react'

import { Button } from '@/components/ui'
import { AUTO_CHECK_HINT, AUTO_CHECK_LABEL, installedLine } from '@/features/updates/phrasing'
import { UpdateDetails } from '@/features/updates/UpdateChip'
import { useUpdates } from '@/features/updates/UpdateProvider'
import { describe } from '@/features/updates/view'
import { api, type WebPage } from '@/lib/ipc'
import { Mark } from '@/visuals/Mark'

import { Group, Row, Toggle, type SectionProps } from './parts'

import styles from './Settings.module.css'
import updates from '@/features/updates/Updates.module.css'

const PAGES: { page: WebPage; label: string; hint: string }[] = [
  { page: 'website', label: 'Website', hint: 'scuttle.aclt.dev' },
  { page: 'source', label: 'Source code', hint: 'github.com/acltabontabon/scuttle' },
  { page: 'issues', label: 'Report a problem', hint: 'GitHub issues. Paths in a report are up to you.' },
  { page: 'license', label: 'License', hint: 'Apache License 2.0' },
]

export function About({ settings, patch, say }: SectionProps) {
  const { snapshot } = useUpdates()
  const [about, setAbout] = useState<{ version: string; platform: string } | null>(null)
  useEffect(() => {
    void api
      .about()
      .then(setAbout)
      .catch(() => undefined)
  }, [])

  return (
    <>
      <div className={styles.brand}>
        <Mark size={48} />
        <div>
          <h2>Scuttle</h2>
          <p>
            Build more. Leave less.
            {about && ` Version ${about.version}, ${about.platform}.`}
          </p>
        </div>
      </div>
      <Group title="Updates">
        <div className={styles.rows}>
          <Toggle
            label={AUTO_CHECK_LABEL}
            hint={AUTO_CHECK_HINT}
            checked={settings.auto_check_updates}
            onChange={(value) => void patch({ auto_check_updates: value })}
          />
          {snapshot && (
            <div className={styles.row} data-wide>
              <div className={`${styles.about} ${updates.about}`}>
                <div role="status">
                  <p>{describe(snapshot).headline}</p>
                  <p className={styles.hint}>
                    {installedLine(snapshot.current_version, snapshot.channel)} is installed.
                  </p>
                </div>
                <UpdateDetails snapshot={snapshot} />
              </div>
            </div>
          )}
        </div>
      </Group>
      <Group title="Project">
        <div className={styles.rows}>
          {PAGES.map(({ page, label, hint }) => (
            <Row key={page} label={label} hint={hint}>
              <Button
                icon="external"
                aria-label={`Open ${label.toLowerCase()} in the browser`}
                onClick={() =>
                  void api
                    .openPage(page)
                    .catch(() => say(`Could not open ${hint}.`, { tone: 'warn' }))
                }
              >
                Open
              </Button>
            </Row>
          ))}
          <Row
            label="Credits"
            hint="Made by Alvin Cris Tabontabon. Built with Rust, Tauri, React and SQLite."
          />
        </div>
      </Group>
    </>
  )
}
