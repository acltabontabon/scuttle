import { useEffect, useState } from 'react'

import { Button, Notice } from '@/components/ui'
import { api } from '@/lib/ipc'

import { DependencyCaches } from './DependencyCaches'
import { AddFolder, Choice, Folders, Group, Toggle, type SectionProps } from './parts'

import styles from './Settings.module.css'

export function DeveloperSettings({ settings, patch, say }: SectionProps) {
  const [common, setCommon] = useState<string[]>([])
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    void api
      .developerRoots()
      .then(setCommon)
      .catch(() => setFailed(true))
  }, [])

  const chosen = settings.developer_roots.length > 0
  const folders = chosen ? settings.developer_roots : common

  return (
    <>
      <Group title="Projects" about="Changes apply to the next scan.">
        <div className={styles.rows}>
          <Toggle
            label="Scan projects"
            hint="Finds build output, caches, installed packages, worktrees and what coding agents left behind. Source, settings, prompts and anything Git tracks are never part of it."
            checked={settings.look_in_projects}
            onChange={(value) => void patch({ look_in_projects: value })}
          />
          {settings.look_in_projects && (
            <Choice
              label="Recommend a build once unused for"
              hint="Counted for each build by itself, so an old one is found even in a project you work on every day. Installed packages wait until the whole project is inactive."
              options={[14, 30, 60].map((days) => ({ value: days, label: `${days} days` }))}
              current={settings.developer_stale_days}
              onPick={(days) => void patch({ developer_stale_days: days as 14 | 30 | 60 })}
            />
          )}
        </div>
      </Group>

      {(settings.look_in_projects || settings.dependency_caches.enabled) && (
        <Group
          title="Project folders"
          about={
            chosen
              ? 'Repositories, monorepos and worktrees are discovered inside these, on any drive.'
              : 'Repositories, monorepos and worktrees are discovered inside these. These were found automatically; add a folder to choose your own.'
          }
        >
          {failed && (
            <div className={styles.notice}>
              <Notice tone="warn" role="alert">
                Could not look for common project folders. You can still add one.
              </Notice>
            </div>
          )}
          <ul className={styles.rows}>
            <Folders
              paths={folders}
              onRemove={(path) =>
                void patch((latest) => {
                  const now = latest.developer_roots.length ? latest.developer_roots : common
                  if (now.length === 1) {
                    say('Turn off “Scan projects” to leave out the last folder.', { tone: 'warn' })
                    return {}
                  }
                  return { developer_roots: now.filter((root) => root !== path) }
                })
              }
            />
          </ul>
          <div className={styles.actions}>
            <AddFolder
              say={say}
              onChosen={(path) =>
                void patch((latest) => ({
                  developer_roots: [
                    ...new Set([
                      ...(latest.developer_roots.length ? latest.developer_roots : common),
                      path,
                    ]),
                  ],
                }))
              }
            >
              Add project folder…
            </AddFolder>
            {chosen && (
              <Button kind="plain" onClick={() => void patch({ developer_roots: [] })}>
                Use common folders
              </Button>
            )}
            {folders.length === 0 && !failed && <p>No common project folders were found.</p>}
          </div>
        </Group>
      )}

      <DependencyCaches settings={settings} patch={patch} commonProjects={common} />
    </>
  )
}
