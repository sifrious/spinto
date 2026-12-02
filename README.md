# spinto.dev

The source of the Spinto website. GitHub Pages builds this `gh-pages` branch with Jekyll and serves it. There is no build step and no workflow file.

## Layout

- `index.html` is the home page. It has no front matter, so Jekyll copies it as it is.
- `tour.html` is the tour, served at `/tour/`. Its front matter only sets that permalink, and its links are relative (`../assets/...`), so it uses no Liquid.
- `docs/*.md` are the docs pages, rendered with `_layouts/docs.html`. `docs/index.md` is the overview and is written here. The other pages are copied from `main` by `scripts/sync-docs.sh`.
- `_data/docs.yml` lists the docs sidebar's groups and pages in order. The previous and next links follow the same order.
- `assets/site.css` styles every page, in light and dark. Its custom properties (`--bg`, `--fg`, `--muted`, `--faint`, `--line`, `--line-strong`, `--card`, `--accent`, `--alert`, `--sans`, `--mono`) are what other stylesheets, such as a diagrams stylesheet, should use.
- `assets/site.js` plays each tour clip only while it's on screen, builds the docs pages' "On this page" list, and starts `svg.dg` diagrams when they scroll into view. Under `prefers-reduced-motion: reduce` it never autoplays a clip and pauses diagrams.
- `assets/img/` holds crops of real screenshots of the development build.
- `assets/clips/` holds the clips (`<name>.mp4`, H.264) and their posters (`<name>.jpg`, the first frame, where each loop starts and ends).
- `404.html` is the page GitHub Pages serves for a missing path.

Every link on the home and tour pages is relative, so the site works at `https://sifrious.github.io/spinto/` and at `https://spinto.dev/`. The docs layout and the 404 page use Liquid's `relative_url`.

## Adding a clip

Each clip is a `<figure data-clip="<name>">` holding a `<video>`, on the tour or the home page. To add or replace one:

1. Put `<name>.mp4` (H.264, 1280×800) and `<name>.jpg` (its first frame) in `assets/clips/`. The slot is 16:10.
2. Point the video's `poster` at the `.jpg`. `data-poster-dark` and a `<source media="(prefers-color-scheme: dark)">` give it a dark version, as `run-live` has.
3. If the clip is sped up, set `data-speed` on the figure, such as `data-speed="×4"`. The badge appears on the clip.

The videos keep `autoplay` so they still play without JavaScript. A short inline script in `tour.html`'s `<head>` takes `autoplay` off each video as the page is parsed, so a clip loads only when `assets/site.js` sees it on screen. A page that adds clips needs that script too.

The home page plays two clips, the hero (`run-live`) and the checks section (`checks`), without `autoplay` in the markup, so they need no inline script. Below 640 px the hero shows a phone still instead.

## Updating the docs

The docs live in `docs/` on `main`. Copy them into the site with:

```shell
scripts/sync-docs.sh          # from main
scripts/sync-docs.sh <ref>    # from another branch or commit
```

Each page records the file and commit it came from, and shows a link to that file on GitHub. Links between docs, such as `[Queues](queues.md)`, become links to the pages here, and a link to any other file in the repository goes to that file on GitHub. The script names any doc on that commit it doesn't copy.

To add a page, add a line to `PAGES` in `scripts/sync-docs.sh`, and its permalink to `_data/docs.yml`.

## Previewing

Serve the folder:

```shell
python3 -m http.server 4000
```

Then open `http://localhost:4000/` for the home page and `http://localhost:4000/tour.html` for the tour. The tour shows its front matter as text at the top, because nothing processes it. The docs pages and the 404 page need Jekyll, so check them on the published site after a push.

## Using the custom domain

1. At the registrar for `spinto.dev`, add these DNS records:

   | Type | Name | Value |
   | --- | --- | --- |
   | A | `@` | `185.199.108.153` |
   | A | `@` | `185.199.109.153` |
   | A | `@` | `185.199.110.153` |
   | A | `@` | `185.199.111.153` |
   | AAAA | `@` | `2606:50c0:8000::153` |
   | AAAA | `@` | `2606:50c0:8001::153` |
   | AAAA | `@` | `2606:50c0:8002::153` |
   | AAAA | `@` | `2606:50c0:8003::153` |
   | CNAME | `www` | `sifrious.github.io` |

2. In the repository's **Settings → Pages**, enter `spinto.dev` under **Custom domain** and save. GitHub commits a `CNAME` file to this branch.
3. When the DNS check passes and the certificate is issued, turn on **Enforce HTTPS**. Browsers only open `.dev` sites over HTTPS, so the site won't load at `spinto.dev` before then.
4. Optional but recommended: verify `spinto.dev` under your GitHub account's **Settings → Pages**, so no other account can publish to it.

The `og:image` tag points at `https://spinto.dev/assets/img/og.png`, so link previews show the image once the domain is live.
