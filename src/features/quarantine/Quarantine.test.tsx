import { act, useState } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import { StoreContext, type Store } from '@/app/store'
import { HELD, REMOVAL_SCENES } from '@/dev/fixtures'
import { control, key, press, show } from '@/test/dom'

import { Quarantine } from './Quarantine'
import { Removal } from './Removal'

const store = {
  held: HELD,
  background: null,
  moving: false,
  refreshHeld: vi.fn(async () => true),
  restore: vi.fn(async () => true),
  askRemoval: vi.fn(async () => {}),
  confirmRemoval: vi.fn(async () => {}),
  closeRemoval: vi.fn(),
  removal: null as Store['removal'],
  go: vi.fn(),
  say: vi.fn(),
}

const row = (page: HTMLElement, name: string) =>
  [...page.querySelectorAll('[data-row]')].find((each) => each.textContent?.includes(name))!

beforeEach(() => vi.clearAllMocks())

describe('quarantine', () => {
  it('keeps what is held apart from what was freed', async () => {
    const page = await show(<Quarantine />, store)
    expect(page.textContent).toContain('Held in quarantine24.6 GB')
    expect(page.textContent).toContain('Freed by removing permanently61.3 GB')
    expect(page.textContent).toContain('Items here still take up space')
  })

  it('removes nothing itself: every way there asks first, for exactly what it says', async () => {
    await show(<Quarantine />, store)
    await press('Remove all 5 permanently…')
    expect(store.askRemoval).toHaveBeenCalledOnce()
    const [all] = store.askRemoval.mock.calls[0] as unknown as [string[]]
    expect([...all].sort()).toEqual(['q1', 'q2', 'q3', 'q4', 'q6'])
    await press('Select Google Chrome.dmg')
    await press('Remove permanently…')
    expect(store.askRemoval).toHaveBeenLastCalledWith(['q3'])
    expect(store.confirmRemoval).not.toHaveBeenCalled()
  })

  it('restores what is selected, together', async () => {
    const page = await show(<Quarantine />, store)
    await press('Select Google Chrome.dmg')
    await press('Select com.sublimetext.4', { shiftKey: false })
    const bar = page.querySelector('[aria-label="Selected"]')!
    expect(bar.textContent).toContain('2 items selected')
    await act(async () =>
      [...bar.querySelectorAll('button')].find((each) => each.textContent === 'Restore')!.click(),
    )
    expect(store.restore).toHaveBeenCalledWith(['q4', 'q3'])
    expect(page.querySelector('[aria-label="Selected"]')).toBeNull()
  })

  it('offers nothing for a drive that is not there', async () => {
    const page = await show(<Quarantine />, store)
    const away = row(page, 'Cyberpunk 2077')
    expect(away.textContent).toContain('Drive not connected')
    expect((control('Select Cyberpunk 2077: shader cache') as HTMLInputElement).disabled).toBe(true)
    const restore = [...away.querySelectorAll('button')].find((b) => b.textContent === 'Restore')!
    expect(restore.disabled).toBe(true)
  })

  it('does not offer to restore what is half gone', async () => {
    const page = await show(<Quarantine />, store)
    const leaving = row(page, 'Larawan')
    expect(leaving.textContent).toContain('Removal unfinished')
    expect(leaving.textContent).not.toContain('Restore')
  })

  it('says beside the item when it could not be restored', async () => {
    const page = await show(<Quarantine />, { ...store, restore: vi.fn(async () => false) })
    await act(async () =>
      [...row(page, 'Google Chrome').querySelectorAll('button')]
        .find((each) => each.textContent === 'Restore')!
        .click(),
    )
    expect(page.textContent).toContain('This could not be restored. It is still in quarantine.')
  })
})

describe('removing permanently', () => {
  const [before, during] = REMOVAL_SCENES.map((scene) => scene.removal)

  it('names everything that would go and starts on Cancel', async () => {
    const page = await show(<Removal />, { ...store, removal: before! })
    const sheet = page.querySelector('[role="alertdialog"]')!
    for (const item of before!.items) expect(sheet.textContent).toContain(item.display_name)
    expect(sheet.textContent).not.toContain('Cyberpunk 2077')
    expect(sheet.textContent).toContain('nothing can be restored afterwards')
    expect(sheet.textContent).toContain('It may not be possible to get 1 of these again.')
    expect(document.activeElement).toBe(control('Cancel'))
    expect(store.confirmRemoval).not.toHaveBeenCalled()
    await press('Remove all 5 permanently')
    expect(store.confirmRemoval).toHaveBeenCalledOnce()
  })

  it('leaves on Escape, and gives focus back to where it was', async () => {
    function Both() {
      const [removal, setRemoval] = useState<Store['removal']>(null)
      store.askRemoval.mockImplementation(async () => setRemoval(before!))
      store.closeRemoval.mockImplementation(() => setRemoval(null))
      return <Within removal={removal} />
    }
    // The sheet reads the store, so the store has to change with it.
    const page = await show(<Both />, store)
    control('Remove all 5 permanently…').focus()
    await press('Remove all 5 permanently…')
    expect(page.querySelector('[role="alertdialog"]')).not.toBeNull()
    await key('Escape')
    expect(page.querySelector('[role="alertdialog"]')).toBeNull()
    expect(document.activeElement).toBe(control('Remove all 5 permanently…'))
  })

  it('keeps the keyboard inside', async () => {
    await show(<Removal />, { ...store, removal: before! })
    control('Remove all 5 permanently').focus()
    await key('Tab')
    expect(document.activeElement).toBe(control('Cancel'))
    await key('Tab', { shiftKey: true })
    expect(document.activeElement).toBe(control('Remove all 5 permanently'))
  })

  it('cannot be started twice, and says how far it has come', async () => {
    const page = await show(<Removal />, { ...store, removal: during! })
    expect(page.textContent).toContain('2 of 5 removed · 21.0 GB freed')
    expect((control('Removing…') as HTMLButtonElement).disabled).toBe(true)
    expect((control('Cancel') as HTMLButtonElement).disabled).toBe(true)
  })
})

function Within({ removal }: { removal: Store['removal'] }) {
  return (
    <StoreContext.Provider value={{ ...store, removal } as unknown as Store}>
      <Quarantine />
      <Removal />
    </StoreContext.Provider>
  )
}
