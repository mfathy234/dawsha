# Dawsha website

The public website is [dawsha.pages.dev](https://dawsha.pages.dev/). Cloudflare Pages serves the static files in `site/`: `index.html` for English and `ar/index.html` for Arabic. There is no site build step. To preview locally, run `npx serve site`.

Both languages render without JavaScript. The language links switch between `/` and `/ar/`, which have separate canonical URLs and social metadata. `i18n.js` is the translation source used to regenerate the Arabic page with `npm run arabic` in `site-tools/`; commit the regenerated `ar/index.html` whenever the English content or translations change.

The hero download button downloads the Windows installer. On a Mac it jumps to the macOS card instead, because a browser does not say whether a Mac has Apple silicon or Intel. A secondary button jumps to the Download section, which lists direct links for the Windows installer and portable build (a zip from 2.0.0, an exe before; `release.js` accepts both) and for the two Mac zips. `release.js` asks `api.github.com` for the newest release, resolves each available package, and fills in the version. Missing packages, disabled JavaScript and API failures retain a link to the latest release. Download controls have no motion effects.

The clip beside the Mac steps (`assets/mac-open.mp4`) is the moving part of `assets/mac-install.gif`, which the repository's README shows whole. Its step list is left out because the page says the steps in its own language.

Windows and Mac packages are built in CI and published by the `native-release` workflow. Package filenames must match the patterns in `release.js`. To verify the site, run `npm ci`, `npm run arabic` and `npm test` in `site-tools/`.

## Hosting

Connect this repository to Cloudflare Pages and set the production branch to `main`. Leave the build command empty and set the build output directory to `site`. Cloudflare Pages will publish the site at `https://dawsha.pages.dev/`.

The canonical, Open Graph, and Twitter image URLs in both HTML pages use this domain. The Arabic page generator sets the same canonical and language alternate URLs. `assets/og.png` is the 1200 × 630 social preview.

The Arabic page swaps the demo poster for `assets/demo-poster-ar.jpg` (via `data-poster-ar` in `i18n.js`); the video itself still carries its English caption. The hero and release screenshots are crops of the app screenshots (`hero-pane.png`, `*-crop.png`). The demo clip under the hero (`assets/demo.mp4`, H.264 with its index at the start) never loads with the page. It has `preload="none"` and a poster (`assets/demo-poster.jpg`), and `demo.js` starts it only after the page has loaded and while at least a quarter of it is on screen. It pauses when scrolled away. Visitors who prefer reduced motion see only the poster, and the video is never downloaded. Replace both files to update the clip.
