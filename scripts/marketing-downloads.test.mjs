import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { begin, setUpDemo, spare, step, total, verdict } from '../www/src/demo.js';
import { setUpDownloads } from '../www/src/downloads.js';

const html = readFileSync(resolve(process.cwd(), 'www/index.html'), 'utf8');
const latest = 'https://github.com/acltabontabon/scuttle/releases/latest';
const release = {
  tag_name: 'v0.1.0', draft: false, prerelease: false, published_at: '2026-10-05T10:00:00Z',
  html_url: 'https://github.com/acltabontabon/scuttle/releases/tag/v0.1.0',
  assets: [
    { name: 'Scuttle-0.1.0-macos-apple-silicon.dmg', browser_download_url: 'https://example.com/mac.dmg', size: 5 * 1024 * 1024 },
    { name: 'Scuttle-0.1.0-windows-x64-setup.exe', browser_download_url: 'https://example.com/windows.exe', size: 2048 },
  ],
};
const at = (id) => document.getElementById(id);
const row = (slug) => at('download-list').querySelector(`[data-slug="${slug}"]`);
const visit = (agent) => vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(agent);

beforeEach(() => {
  document.body.innerHTML = html.slice(html.indexOf('<body'), html.indexOf('</body>') + 7);
  vi.stubGlobal('fetch', vi.fn(async () => ({ ok: true, json: async () => release })));
});
afterEach(() => { document.body.innerHTML = ''; vi.restoreAllMocks(); vi.unstubAllGlobals(); });

describe('downloads', () => {
  it('has working links before anything is loaded', () => {
    for (const link of [at('download-macos'), at('download-windows'), ...at('download-list').querySelectorAll('a')]) {
      expect(link.href).toBe(latest);
    }
  });

  it('points each system at its own installer and marks the likely one', async () => {
    visit('Windows NT');
    await setUpDownloads();
    expect(at('download-windows').href).toBe('https://example.com/windows.exe');
    expect(at('download-macos').href).toBe('https://example.com/mac.dmg');
    expect(row('windows-x64-setup').getAttribute('aria-current')).toBe('true');
    expect(row('macos-apple-silicon').textContent).toContain('5.0 MB');
    expect(at('release').textContent).toBe('Version 0.1.0, released October 5, 2026. Release notes');
  });

  it('never invents a file a release does not have', async () => {
    visit('Macintosh');
    await setUpDownloads();
    expect(row('macos-intel').href).toBe(release.html_url);
    expect(row('macos-intel').textContent).toContain('not in v0.1.0');
    expect(at('download-note').textContent).toContain('On an Intel Mac?');
    fetch.mockResolvedValue({ ok: true, json: async () => ({ ...release, assets: [release.assets[0]] }) });
    await setUpDownloads();
    expect(at('download-windows').href).toBe(release.html_url);
  });

  it('shows the release on a phone instead of handing it an installer', async () => {
    visit('iPhone');
    await setUpDownloads();
    expect(at('download-macos').href).toBe(release.html_url);
    expect(at('download-windows').href).toBe(release.html_url);
  });

  it('calls an early build early', async () => {
    visit('Macintosh');
    fetch.mockImplementation(async (url) =>
      String(url).endsWith('/latest')
        ? { ok: false }
        : { ok: true, json: async () => [{ ...release, prerelease: true }] },
    );
    await setUpDownloads();
    expect(at('download-note').textContent).toContain('This is an early build.');
    expect(at('release').textContent).toContain('Early build 0.1.0');
  });

  it('keeps the original release links when the API is unavailable', async () => {
    fetch.mockRejectedValue(new Error('offline'));
    await setUpDownloads();
    expect(at('download-macos').href).toBe(latest);
    expect(at('download-windows').href).toBe(latest);
  });
});

describe('the repository that fills up', () => {
  const after = (...steps) => steps.reduce((state, what) => step(state, what).state, begin());
  const said = (state) => Object.fromEntries(state.pieces.map((piece) => [piece.id, verdict(piece).state]));

  it('never lists source and never recommends current work', () => {
    const state = after('build', 'update', 'build', 'worktree');
    expect(said(state)).toMatchObject({ source: 'kept', 'build-4': 'review', 'build-3': 'review', 'tree-2': 'review' });
  });

  it('recommends what has settled, and removes only that', () => {
    const waited = after('update', 'build', 'wait', 'build');
    expect(said(waited)).toMatchObject({ 'build-3': 'recommended', 'build-4': 'review' });
    const cleaned = step(waited, 'clean').state;
    expect(Object.keys(said(cleaned))).toEqual(['source', 'build-4']);
    expect(spare(cleaned)).toEqual([]);
  });

  it('says in the page what it starts with', () => {
    expect(at('demo-total').textContent).toBe(`${total(begin()).toFixed(1)} GB`);
    const written = [...at('demo-rows').querySelectorAll('tr')].map((tr) => [...tr.children].map((cell) => cell.textContent));
    expect(written).toEqual(begin().pieces.map((piece) => [piece.name, `${piece.size.toFixed(1)} GB`, verdict(piece).text]));
  });

  it('answers the buttons', () => {
    setUpDemo();
    at('demo-actions').querySelector('[data-do="clean"]').click();
    expect(at('demo-say').textContent).toContain('38.1 GB moved to quarantine');
    expect(at('demo-total').textContent).toBe('26.0 GB');
    expect(at('demo-actions').querySelector('[data-do="clean"]').disabled).toBe(true);
  });
});
