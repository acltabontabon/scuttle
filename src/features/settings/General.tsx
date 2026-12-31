import { shortcuts } from '@/app/shortcuts'
import { useStore } from '@/app/store'
import { Button, Keys, Notice } from '@/components/ui'
import {
  CHECKS_HINT,
  keepInTrayHint,
  keepInTrayLabel,
  launchAtLoginHint,
  launchAtLoginTrouble,
  NEEDS_CHECKS,
  needsTray,
  NOTIFY_HINT,
  pauseState,
  standing,
  trouble,
} from '@/features/background/phrasing'
import { api } from '@/lib/ipc'
import { platform } from '@/lib/platform'

import { Choice, Group, Row, Toggle, type SectionProps } from './parts'

import styles from './Settings.module.css'

export function General({ settings, patch, say }: SectionProps) {
  return (
    <>
      <Group title="Appearance">
        <div className={styles.rows}>
          <Choice
            label="Theme"
            options={[
              { value: 'system', label: 'System' },
              { value: 'light', label: 'Light' },
              { value: 'dark', label: 'Dark' },
            ]}
            current={settings.appearance}
            onPick={(appearance) => void patch({ appearance })}
          />
          <Toggle
            label="Reduce motion"
            hint="Scuttle follows the setting of your system. This turns motion off here whatever that says."
            checked={settings.reduced_motion === true}
            onChange={(value) => void patch({ reduced_motion: value ? true : null })}
          />
        </div>
      </Group>
      <Background settings={settings} patch={patch} say={say} />
      <Group title="Keyboard">
        <dl className={styles.keys}>
          {shortcuts().map(({ keys, does }) => (
            <div key={does}>
              <dt>{does}</dt>
              <dd>
                <Keys>{keys}</Keys>
              </dd>
            </div>
          ))}
        </dl>
      </Group>
    </>
  )
}

/**
 * Staying in the menu bar, and what may follow from it.
 *
 * Each step needs the one above it: nothing can check if closing the window
 * quits, and there is nothing to say if nothing checks. The core holds to the
 * same order. Starting with the computer is a decision of its own.
 */
function Background({ settings, patch, say }: SectionProps) {
  const { background: status, pauseBackground, setLaunchAtLogin } = useStore()
  const os = platform()
  // The core sends its own clock along, so both sides agree on the time.
  const now = status?.now_unix ?? 0
  const pause = pauseState(status?.paused_until_unix ?? 0, now)
  const wrong = status ? trouble(status, os) : null
  const loginTrouble = status ? launchAtLoginTrouble(status) : null

  // Said once, when it is decided. After the first close it would be too late.
  const onMode = async (value: boolean) => {
    const first = value && !settings.background_intro_seen
    const saved = await patch({
      background_mode: value,
      ...(first ? { background_intro_seen: true } : {}),
    })
    if (saved && first) {
      say(
        `Closing the window now leaves Scuttle in the ${
          os === 'windows' ? 'system tray' : 'menu bar'
        }. Quit it from there.`,
      )
    }
  }

  const onNotify = async (value: boolean) => {
    if (!value) {
      await patch({ background_notify: false })
      return
    }
    try {
      const allowed = await api.requestNotificationPermission()
      await patch({ background_notify: allowed })
      if (!allowed) {
        say('Your system does not allow Scuttle to send notifications, so this stays off.', {
          tone: 'warn',
        })
      }
    } catch {
      say('Could not ask for permission. Notifications stay off.', { tone: 'warn' })
    }
  }

  return (
    <Group
      title="Startup and background"
      about={status ? standing(status, now) : 'Off. Closing the window quits Scuttle.'}
    >
      <div className={styles.rows}>
        <Toggle
          label="Launch at login"
          hint={launchAtLoginHint(os)}
          checked={status?.launch_at_login ?? settings.launch_at_login}
          disabled={status !== null && !status.launch_at_login_available}
          disabledHint={loginTrouble ?? 'Not available on this system.'}
          onChange={(value) => void setLaunchAtLogin(value)}
        />
        <Toggle
          label={keepInTrayLabel(os)}
          hint={keepInTrayHint(os)}
          checked={settings.background_mode}
          onChange={(value) => void onMode(value)}
        />
        <Toggle
          label="Check in the background"
          hint={CHECKS_HINT}
          checked={settings.background_checks}
          disabled={!settings.background_mode}
          disabledHint={needsTray(os)}
          onChange={(value) => void patch({ background_checks: value })}
        />
        {settings.background_checks && (
          <Row
            label={pause.paused ? 'Paused until tomorrow' : 'Pause checks'}
            hint={pause.paused ? undefined : 'Until tomorrow, without turning them off.'}
          >
            <Button onClick={() => void pauseBackground(!pause.paused)}>{pause.label}</Button>
          </Row>
        )}
        <Toggle
          label="Notify me about new findings"
          hint={NOTIFY_HINT}
          checked={settings.background_notify}
          disabled={!settings.background_checks}
          disabledHint={NEEDS_CHECKS}
          onChange={(value) => void onNotify(value)}
        />
      </div>
      {wrong && (
        <div className={styles.notice}>
          <Notice tone="warn">{wrong}</Notice>
        </div>
      )}
    </Group>
  )
}
