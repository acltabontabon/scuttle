import { useState } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import { StoreContext, type Store } from '@/app/store'
import { DRAWER, HISTORY, REMOVAL_SCENES } from '@/dev/fixtures'
import { api } from '@/lib/ipc'
import { control, key, press, show } from '@/test/dom'

import { Drawer } from './Drawer'
import { Removal } from './Removal'

const store = {
  drawer: DRAWER,
  background: null,
  moving: false,
  refreshDrawer: vi.fn(async () => true),
  restore: vi.fn(async () => true),
  askRemoval: vi.fn(async () => {}),
  confirmRemoval: vi.fn(async () => {}),
  closeRemoval: vi.fn(),
  removal: null as Store['removal'],
  go: vi.fn(),
  say: vi.fn(),
}

const card = (page: HTMLElement, name: string) =>
  [...page.querySelectorAll('li')].find((li) => li.textContent?.includes(name))!

beforeEach(() => vi.clearAllMocks())

describe('the drawer', () => {
  it('keeps what is held apart from what was given back', async () => {
    const page = await show(<Drawer />, store)
    expect(page.textContent).toContain('6 things · 24.6 GB held')
    expect(page.textContent).toContain('These still take up that much space.')
    expect(page.textContent).toContain('61.3 GB given back so far')
  })

  it('removes nothing itself: every way there asks first, for exactly what it says', async () => {
    await show(<Drawer />, store)
    await press('Remove all 5 for good…')
    expect(store.askRemoval).toHaveBeenLastCalledWith(['q1', 'q2', 'q3', 'q4', 'q6'])
    await press('Select Google Chrome.dmg')
    await press('Select com.sublimetext.4')
    await press('Remove 2 for good…')
    expect(store.askRemoval).toHaveBeenLastCalledWith(['q3', 'q4'])
    await press('Remove Google Chrome.dmg for good')
    expect(store.askRemoval).toHaveBeenLastCalledWith(['q3'])
    expect(store.confirmRemoval).not.toHaveBeenCalled()
  })

  it('offers nothing for a drive that is not there', async () => {
    const page = await show(<Drawer />, store)
    const away = card(page, 'Cyberpunk 2077')
    expect(away.textContent).toContain('On a drive that is not connected.')
    expect(away.textContent).not.toContain('Put it back')
    expect(away.querySelector('input')).toBeNull()
  })

  it('does not offer to put back what is half gone', async () => {
    const page = await show(<Drawer />, store)
    const leaving = card(page, 'Larawan')
    expect(leaving.textContent).toContain('Finish removing…')
    expect(leaving.textContent).not.toContain('Put it back')
  })

  it('remembers what came and went, and what went by itself', async () => {
    const past = vi.spyOn(api, 'history').mockResolvedValue(HISTORY)
    const page = await show(<Drawer />, store)
    const lines = [...page.querySelectorAll('details li')].map((line) =>
      [...line.children].map((part) => part.textContent),
    )
    expect(lines).toHaveLength(HISTORY.length)
    expect(lines[0]).toEqual([
      'Moved here', 'silakbo: debug output from another Rust version', '11.2 GB', 'today',
    ])
    expect(lines.map(([what]) => what).slice(2)).toEqual(['Put back', 'Removed for good', 'Expired'])
    // It is read again when something changed in here.
    await show(<Drawer />, { ...store, drawer: { ...DRAWER, items: [] } })
    expect(past).toHaveBeenCalledTimes(2)
    past.mockRestore()
  })
})

describe('removing for good', () => {
  const [before, during] = REMOVAL_SCENES.map((scene) => scene.removal)

  it('names everything that would go and starts on Cancel', async () => {
    const page = await show(<Removal />, { ...store, removal: before! })
    const sheet = page.querySelector('[role="alertdialog"]')!
    for (const item of before!.items) expect(sheet.textContent).toContain(item.display_name)
    expect(sheet.textContent).not.toContain('Cyberpunk 2077')
    expect(sheet.textContent).toContain('nothing can be put back afterwards')
    expect(sheet.textContent).toContain('1 of these was kept because')
    expect(document.activeElement).toBe(control('Cancel'))
    expect(store.confirmRemoval).not.toHaveBeenCalled()
    await press('Remove all 5 for good')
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
    control('Remove all 5 for good…').focus()
    await press('Remove all 5 for good…')
    expect(page.querySelector('[role="alertdialog"]')).not.toBeNull()
    await key('Escape')
    expect(page.querySelector('[role="alertdialog"]')).toBeNull()
    expect(document.activeElement).toBe(control('Remove all 5 for good…'))
  })

  it('keeps the keyboard inside', async () => {
    await show(<Removal />, { ...store, removal: before! })
    control('Remove all 5 for good').focus()
    await key('Tab')
    expect(document.activeElement).toBe(control('Cancel'))
    await key('Tab', { shiftKey: true })
    expect(document.activeElement).toBe(control('Remove all 5 for good'))
  })

  it('cannot be started twice, and says how far it has come', async () => {
    const page = await show(<Removal />, { ...store, removal: during! })
    expect(page.textContent).toContain('2 of 5 removed · 21.0 GB given back')
    expect((control('Removing…') as HTMLButtonElement).disabled).toBe(true)
    expect((control('Cancel') as HTMLButtonElement).disabled).toBe(true)
  })
})

function Within({ removal }: { removal: Store['removal'] }) {
  return (
    <StoreContext.Provider value={{ ...store, removal } as unknown as Store}>
      <Drawer />
      <Removal />
    </StoreContext.Provider>
  )
}
