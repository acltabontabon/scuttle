# The website

<https://scuttle.aclt.dev>: what Scuttle does, how it stays safe, and where to
get it.

It lives in [`www/`](../www), apart from the application, with its own
`package.json` and one dependency, Vite. The page is plain HTML, one stylesheet
and three small modules.

## Working on it

```sh
npm --prefix www ci
npm --prefix www run dev        # http://localhost:5280
npm --prefix www run preview    # the built site, at http://localhost:4173
```

- `www/index.html`: all of the copy, the metadata and the FAQ
- `www/src/styles.css`: the colours are the application's own. If one changes in
  `src/styles/tokens.css`, change it here too
- `www/src/demo.js`: the repository that fills up. Its sizes are invented and
  the page says so; its rules are the application's
- `www/src/downloads.js`: finds the files of the latest release
- `www/scripts/media.mjs`: copies `docs/media/` into the build

The page works without JavaScript. The download buttons are links to the latest
release, and the illustration is an ordinary table.

`preview` serves the build twice: at `/`, as the domain does, and at
`/scuttle/`, as GitHub Pages does without one. Every address in the page is
relative, so both have to work.

Look at each change in both themes (the page follows the system), at a phone's
width, with the keyboard alone, and with reduced motion.

`scripts/marketing-downloads.test.mjs` tests the download links and the
illustration, and runs with the frontend tests.

### What the page may say

Only what the application does today, and what can be looked up in this
repository. "No telemetry", for example, stands because
[privacy.md](privacy.md) lists every request Scuttle makes. No testimonials, no
user counts, and no sizes that could be taken for measurements.

## Downloads

`downloads.js` asks the GitHub API for the latest stable release when somebody
opens the page, and points the buttons at its files. There is no token and no
server.

| What happens | What the page does |
| --- | --- |
| Offline, blocked or rate-limited | The links to the release page stay as they are |
| Only prereleases exist | Offers the newest one and calls it an early build |
| Nothing is published | Says so, and links to the releases |
| A file is missing from a release | That row leads to the release page and says so |
| Opened on a phone | The buttons lead to the release page |

A browser cannot tell Apple silicon from Intel reliably, so the button for macOS
is the Apple silicon build, says so, and links to the other one.

The names of the files come from the release workflow:
`Scuttle-<version>-macos-apple-silicon.dmg`, `-macos-intel.dmg` and
`-windows-x64-setup.exe`. If [releasing.md](releasing.md) changes them, change
`TARGETS` in `downloads.js` too.

## Pictures

The screenshots are in `docs/media/`, for the README, the release notes and the
website alike. They show the real frontend in the design workbench, over
invented data, in both themes:

```sh
npm run dev
```

```sh
npm run screenshots                  # all of them
npm run screenshots -- overview      # or some
```

This needs Chrome and `cwebp`. The picture that links to the site show,
`www/public/social.png`, is made from `brand/social.html` by the same command.

## Publishing

`.github/workflows/pages.yml` publishes on a push to `main` that touches `www/`
or `docs/media/`, or by hand from the Actions tab. It does not run for a release
tag: the page looks up the latest release when it is opened.

The page describes the version in `main`. If that is ahead of the last release,
publish the release first, or the page promises what the download does not have.

### Connecting scuttle.aclt.dev

Nothing in this repository does this by itself. It is done once, by somebody
with access to the repository's settings and to the DNS of `aclt.dev`:

1. In the account's settings under **Pages**, verify `aclt.dev` as a domain, so
   that nobody else can claim a name below it.
2. In this repository, **Settings → Pages**: choose **GitHub Actions** as the
   source and enter `scuttle.aclt.dev` as the custom domain. Do this before the
   DNS record exists.
3. Where `aclt.dev` has its DNS, add one record. Leave every other one as it is.

   | Type | Name | Target |
   | --- | --- | --- |
   | `CNAME` | `scuttle` | `acltabontabon.github.io` |

   With a provider that can put a proxy in front of a record, leave the proxy
   off, at least until GitHub has issued the certificate.
4. Back in **Settings → Pages**, wait for the DNS check to pass and turn on
   **Enforce HTTPS**.
5. Open <https://scuttle.aclt.dev/> and <https://scuttle.aclt.dev/social.png>.

A `CNAME` file is not needed and would do nothing: Pages ignores it when a
workflow deploys. The domain of the account's own site is not affected. Until
this is done the site stays under `/scuttle/` of that one, and the application's
link to the website under **Settings → About** leads nowhere.
