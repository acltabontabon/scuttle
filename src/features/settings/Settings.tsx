import { useState, type ComponentType } from 'react'

import { useStore, type SettingsChange, type SettingsSection } from '@/app/store'
import { Page, Unavailable } from '@/components/ui'

import { About } from './About'
import { CleanupSettings } from './CleanupSettings'
import { DeveloperSettings } from './DeveloperSettings'
import { General } from './General'
import type { SectionProps } from './parts'
import { Privacy } from './Privacy'
import { Scanning } from './Scanning'

import styles from './Settings.module.css'

const SECTIONS: { name: SettingsSection; label: string; Shown: ComponentType<SectionProps> }[] = [
  { name: 'general', label: 'General', Shown: General },
  { name: 'scanning', label: 'Scanning', Shown: Scanning },
  { name: 'developer', label: 'Developer', Shown: DeveloperSettings },
  { name: 'cleanup', label: 'Cleanup', Shown: CleanupSettings },
  { name: 'privacy', label: 'Privacy', Shown: Privacy },
  { name: 'about', label: 'About', Shown: About },
]

/**
 * Every change is written as it is made, so there is nothing to save and
 * nothing to lose. One that did not land is said here, next to it.
 */
export function Settings({ section: asked = 'general' }: { section?: SettingsSection }) {
  const { settings, updateSettings, say } = useStore()
  const [section, setSection] = useState<SettingsSection>(asked)
  const [failed, setFailed] = useState(false)

  if (!settings) {
    return (
      <Page title="Settings">
        <Unavailable what="your settings" onRetry={() => window.location.reload()} />
      </Page>
    )
  }

  const patch = async (changes: SettingsChange) => {
    const ok = await updateSettings(changes)
    setFailed(!ok)
    return ok
  }
  const { Shown } = SECTIONS.find(({ name }) => name === section)!

  return (
    <Page
      title="Settings"
      aside={
        <span role="status">
          {failed
            ? 'That was not saved. The previous setting is still in effect.'
            : 'Changes are saved as you make them'}
        </span>
      }
    >
      <div className={styles.layout}>
        <nav className={styles.sections} aria-label="Settings">
          {SECTIONS.map(({ name, label }) => (
            <button
              type="button"
              key={name}
              aria-current={name === section ? 'true' : undefined}
              onClick={() => setSection(name)}
            >
              {label}
            </button>
          ))}
        </nav>
        <div className={styles.pane} key={section}>
          <div className={styles.inner}>
            <Shown settings={settings} patch={patch} say={say} />
          </div>
        </div>
      </div>
    </Page>
  )
}
