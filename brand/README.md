# Brand

Scuttle's mark is a crab reduced to straight cuts: two claws that open like
brackets, one body, two legs. It is symmetrical, has one colour, and stays
readable at 16 pixels.

Everything here is generated. The shapes and colours live in one place,
[`scripts/brand.mjs`](../scripts/brand.mjs):

```sh
npm run brand                     # every file below, and every icon
npm run screenshots -- social     # www/public/social.png, from social.html
```

| File | Use |
| --- | --- |
| `logo.svg`, `logo-dark.svg` | Mark and name together, for light and dark backgrounds |
| `symbol.svg`, `symbol-dark.svg` | The mark alone |
| `symbol-small.svg` | The mark for 16 to 24 pixels, with wider gaps |
| `symbol-black.svg`, `symbol-white.svg` | One colour, where a brand colour is not possible |
| `wordmark.svg`, `wordmark-dark.svg` | The name alone |
| `app-icon-macos.svg` | On the rounded tile macOS expects, with its margin and shadow |
| `app-icon-windows.svg` | On a tile that fills the square |

The same script writes `src-tauri/icons/` (application, installer and menu bar
or tray icons) and the favicons in `www/public/`.

| Colour | Value |
| --- | --- |
| Emerald, on dark | `#3ecf9b` |
| Emerald, on light | `#0b7a5b` |
| Graphite | `#121716` |
| Paper | `#f3f5f1` |

Give the mark a margin of at least a quarter of its height. Do not outline it,
tilt it, fill it with a gradient, or give it a face.

The colours of the interface are in
[`src/styles/tokens.css`](../src/styles/tokens.css); the website uses the same
ones.
