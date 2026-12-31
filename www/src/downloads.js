/**
 * Working download links, or an honest statement that there are none yet.
 *
 * The markup already ships a real link to the releases page, so this only
 * ever improves on something that works. Every failure path — no network,
 * a rate-limited API, a release with the wrong assets, no release at all —
 * leaves that link exactly as it was rather than replacing it with something
 * broken.
 *
 * No token is used and none is needed: the unauthenticated endpoint is public
 * and rate-limited per IP, which is fine for one request per visit.
 */

const REPO = 'acltabontabon/scuttle';
const RELEASES = `https://github.com/${REPO}/releases`;

/**
 * The three things a release is expected to contain, in the order someone
 * scanning the list would want them.
 */
const TARGETS = [
  {
    slug: 'macos-apple-silicon',
    os: 'macOS',
    detail: 'M1 and later, macOS 11 or later',
    suffix: '.dmg',
  },
  { slug: 'macos-intel', os: 'macOS', detail: 'macOS 10.15 or later', suffix: '.dmg' },
  { slug: 'windows-x64-setup', os: 'Windows', detail: 'Windows 10 or 11, 64-bit', suffix: '.exe' },
];

/**
 * A guess at which row to mark — never more than a guess.
 *
 * A browser will tell you it is on a Mac. It will not reliably tell you
 * whether that Mac is Apple silicon or Intel: Safari reports the same platform
 * for both, and Chrome's user-agent client hints report Intel on an Apple
 * silicon machine running under Rosetta. So the Mac default is Apple silicon
 * because that is what almost every Mac sold since 2020 is, the row says so in
 * words, and the other rows are one click away and always visible.
 */
function likelyTarget() {
  const platform = `${navigator.userAgentData?.platform ?? ''} ${navigator.platform ?? ''} ${navigator.userAgent}`;
  if (/iPhone|iPad|Android/i.test(platform)) return null;
  if (/Win/i.test(platform)) return 'windows-x64-setup';
  if (/Mac/i.test(platform)) return 'macos-apple-silicon';
  return null;
}

/** The newest published, non-draft, non-prerelease release. */
async function stableRelease() {
  // `/releases/latest` is already defined as the latest non-prerelease, and
  // returns 404 when a repository has only prereleases or none at all — which
  // is exactly the distinction wanted here.
  const response = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
    headers: { Accept: 'application/vnd.github+json' },
  });
  if (!response.ok) return null;

  const release = await response.json();
  if (!release || release.draft || release.prerelease) return null;
  return release;
}

/**
 * The newest prerelease, for when there is no stable one yet.
 *
 * Offered, but never as though it were finished: the button says so, and it
 * is only ever reached when `stableRelease` has already come back empty. A
 * prerelease presented as a release is the one thing this must not do.
 */
async function newestPrerelease() {
  const response = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=10`, {
    headers: { Accept: 'application/vnd.github+json' },
  });
  if (!response.ok) return null;

  const releases = await response.json();
  if (!Array.isArray(releases)) return null;
  // The API returns them newest first. `updater-channels` is a prerelease too,
  // but it is where installed copies read their update manifests, not
  // something to download: it has no installers and must never be offered.
  return (
    releases.find(
      (release) =>
        release &&
        !release.draft &&
        release.prerelease &&
        release.tag_name !== 'updater-channels',
    ) ?? null
  );
}

function assetsFor(release) {
  const found = new Map();
  for (const target of TARGETS) {
    const asset = (release.assets ?? []).find(
      (candidate) =>
        typeof candidate.name === 'string' &&
        candidate.name.includes(target.slug) &&
        candidate.name.endsWith(target.suffix),
    );
    if (asset?.browser_download_url) found.set(target.slug, asset);
  }
  return found;
}

function megabytes(bytes) {
  return typeof bytes === 'number' && bytes > 0 ? `${(bytes / 1024 / 1024).toFixed(1)} MB` : '';
}

/** The release in a sentence: which one, from when, and what is in it. */
function describe(release, early) {
  const line = document.getElementById('release');
  if (!line) return;
  const day = new Date(release.published_at ?? NaN);
  const notes = document.createElement('a');
  notes.href = release.html_url ?? RELEASES;
  notes.textContent = 'Release notes';
  line.replaceChildren(
    `${early ? 'Early build' : 'Version'} ${(release.tag_name ?? '').replace(/^v/, '')}`,
    Number.isNaN(day.getTime())
      ? '. '
      : `, released ${day.toLocaleDateString('en', { day: 'numeric', month: 'long', year: 'numeric' })}. `,
    notes,
  );
}

export async function setUpDownloads() {
  const macos = document.getElementById('download-macos');
  const windows = document.getElementById('download-windows');
  const note = document.getElementById('download-note');
  const list = document.getElementById('download-list');
  if (!macos || !windows || !list) return;

  let release = null;
  let early = false;
  try {
    release = await stableRelease();
    if (!release) {
      release = await newestPrerelease();
      early = Boolean(release);
    }
  } catch {
    // Offline, blocked, or rate-limited. The static links stay.
    return;
  }

  if (!release) {
    // Say so plainly rather than offering a download that would 404.
    for (const button of [macos, windows]) button.href = RELEASES;
    if (note) note.textContent = 'Nothing is published yet. The README says how to build it from source.';
    return;
  }

  const assets = assetsFor(release);
  if (assets.size === 0) return; // A release, but not one we recognise. Leave it be.
  const page = release.html_url ?? RELEASES;
  describe(release, early);

  const guess = likelyTarget();
  for (const target of TARGETS) {
    const row = list.querySelector(`a[data-slug="${target.slug}"]`);
    if (!row) continue;
    const asset = assets.get(target.slug);
    const detail = row.querySelector('span');
    if (asset) {
      row.href = asset.browser_download_url;
      if (detail) detail.textContent = [target.detail, megabytes(asset.size)].filter(Boolean).join(' · ');
      if (target.slug === guess) row.setAttribute('aria-current', 'true');
    } else {
      // Point it at the release rather than inventing an address.
      row.href = page;
      if (detail) detail.textContent = `${target.detail} · not in ${release.tag_name}`;
    }
  }

  // Someone on a phone is reading, not installing: the release page is of more
  // use there than a disk image.
  const here = guess !== null;
  const lead = (button, slug) => {
    const asset = here ? assets.get(slug) : undefined;
    button.href = asset?.browser_download_url ?? page;
  };
  lead(macos, 'macos-apple-silicon');
  lead(windows, 'windows-x64-setup');

  if (note) {
    const all = document.createElement('a');
    all.href = '#install';
    all.textContent = guess?.startsWith('macos') ? 'On an Intel Mac?' : 'All downloads';
    const said = [
      early && 'This is an early build. It has not been run on many computers yet.',
      guess?.startsWith('macos') && 'The macOS download is for Apple silicon.',
      guess?.startsWith('windows') && 'For Windows 10 or 11, 64-bit.',
      !guess && 'macOS 10.15 or later, Windows 10 or later.',
    ].filter(Boolean);
    note.replaceChildren(`${said.join(' ')} `, all);
  }
}
