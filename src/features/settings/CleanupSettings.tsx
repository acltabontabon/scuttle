import type { ReactNode } from 'react'

import { useStore } from '@/app/store'
import { Button } from '@/components/ui'
import controls from '@/components/ui.module.css'
import { expiryHint } from '@/features/background/phrasing'
import { count } from '@/lib/format'
import type { ProfileScope } from '@/lib/types'
import { CATEGORIES, CATEGORY } from '@/visuals/categories'

import { Choice, Group, type SectionProps } from './parts'

import styles from './Settings.module.css'

export function CleanupSettings({ settings, patch, say }: SectionProps) {
  return (
    <>
      <Group title="Quarantine">
        <div className={styles.rows}>
          {/* A date is set on each item as it is moved, so changing this does
              not touch anything that is in quarantine already. */}
          <Choice
            label="Remove rebuildable items after"
            hint={`Only caches, build output and installers that can be downloaded again ever expire. Your own files, application data and anything moved past a caution stay until you remove them. Applies to items moved from now on. ${expiryHint(settings.background_mode)}`}
            options={[7, 14, 30].map((days) => ({ value: days, label: `${days} days` }))}
            current={settings.quarantine_retention_days}
            onPick={(value) => void patch({ quarantine_retention_days: value })}
          />
        </div>
      </Group>
      <Group title="Confirmation">
        <div className={styles.rows}>
          <Choice
            label="Review before moving"
            hint="“When needed” skips the review only if everything selected is recommended and nothing needs to be acknowledged. Removing something permanently always asks."
            options={[
              { value: 'always', label: 'Always' },
              { value: 'when_needed', label: 'When needed' },
            ]}
            current={settings.confirm_moves}
            onPick={(value) => void patch({ confirm_moves: value })}
          />
        </div>
      </Group>
      <CustomProfile settings={settings} patch={patch} say={say} />
    </>
  )
}

/**
 * What the Custom profile takes in. A list with everything in it is stored as
 * an empty one, which is what "all of them" is to the core, so that something
 * found for the first time tomorrow is part of it too.
 */
function CustomProfile({ settings, patch }: SectionProps) {
  const { findings, drives, go, setProfile } = useStore()
  const scope = settings.custom_profile
  const change = (next: (now: ProfileScope) => Partial<ProfileScope>) =>
    void patch((latest) => ({
      custom_profile: { ...latest.custom_profile, ...next(latest.custom_profile) },
    }))
  const flip = <T extends string>(list: readonly T[], all: readonly T[], value: T): T[] => {
    const now = list.length === 0 ? all : list
    const next = now.includes(value) ? now.filter((each) => each !== value) : [...now, value]
    return all.every((each) => next.includes(each)) ? [] : next
  }
  const projects = findings?.projects ?? []
  const driveIds = (drives ?? []).map((drive) => drive.id)

  return (
    <Group
      title="Custom profile"
      about="What the Custom profile shows. It narrows the list and changes nothing about what is recommended, what is protected, or what is checked before a move."
    >
      <div className={styles.rows}>
        <Checks label="Categories">
          {CATEGORIES.map((category) => {
            const on = scope.categories.length === 0 || scope.categories.includes(category)
            return (
              <Check
                key={category}
                label={CATEGORY[category].title}
                checked={on}
                // Nothing chosen would mean everything, so the last one stays.
                disabled={on && scope.categories.length === 1}
                onChange={() =>
                  change((now) => ({ categories: flip(now.categories, CATEGORIES, category) }))
                }
              />
            )
          })}
        </Checks>
        {drives && drives.length > 1 && (
          <Checks label="Drives">
            {drives.map((drive) => {
              const on = scope.drives.length === 0 || scope.drives.includes(drive.id)
              return (
                <Check
                  key={drive.id}
                  label={drive.name}
                  checked={on}
                  disabled={on && scope.drives.length === 1}
                  onChange={() =>
                    change((now) => ({ drives: flip(now.drives, driveIds, drive.id) }))
                  }
                />
              )
            })}
          </Checks>
        )}
        {projects.length > 0 && (
          <Checks
            label="Projects"
            hint={
              scope.without_projects.length > 0
                ? `${count(scope.without_projects.length, 'project')} left out.`
                : undefined
            }
          >
            {[...projects]
              .sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }))
              .map((project) => (
                <Check
                  key={project.id}
                  label={project.name}
                  title={project.path}
                  checked={!scope.without_projects.includes(project.id)}
                  onChange={() =>
                    change((now) => ({
                      without_projects: now.without_projects.includes(project.id)
                        ? now.without_projects.filter((id) => id !== project.id)
                        : [...now.without_projects, project.id],
                    }))
                  }
                />
              ))}
          </Checks>
        )}
      </div>
      <div className={styles.actions}>
        <Button
          onClick={() => {
            setProfile('custom')
            go({ name: 'cleanup' })
          }}
        >
          Open with this profile
        </Button>
        <Button
          kind="plain"
          onClick={() =>
            change(() => ({ categories: [], drives: [], projects: [], without_projects: [] }))
          }
        >
          Include everything
        </Button>
      </div>
    </Group>
  )
}

function Checks({
  label,
  hint,
  children,
}: {
  label: string
  hint?: string | undefined
  children: ReactNode
}) {
  return (
    <fieldset className={styles.row} data-wide>
      <legend className="visually-hidden">{label}</legend>
      <p aria-hidden="true">{label}</p>
      {hint && <p className={styles.hint}>{hint}</p>}
      <div className={styles.checks}>{children}</div>
    </fieldset>
  )
}

function Check({
  label,
  title,
  checked,
  disabled = false,
  onChange,
}: {
  label: string
  title?: string
  checked: boolean
  disabled?: boolean
  onChange: () => void
}) {
  return (
    <label title={title}>
      <input
        type="checkbox"
        className={controls.tick}
        checked={checked}
        disabled={disabled}
        onChange={onChange}
      />
      <span>{label}</span>
    </label>
  )
}
