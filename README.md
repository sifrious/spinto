# spinto.dev

The source of the Spinto website. GitHub Pages builds this `gh-pages` branch with Jekyll and serves it. There is no build step and no workflow file.

## Layout

- `index.html` is the home page. It has no front matter, so Jekyll copies it as it is.
- `docs/*.md` are the docs pages, rendered with `_layouts/docs.html`.
- `assets/site.css` styles every page, in light and dark.
- `assets/img/` holds crops of real screenshots of the development build.
- `404.html` is the page GitHub Pages serves for a missing path.

Every link on the home page is relative, so the site works at `https://sifrious.github.io/spinto/` and at `https://spinto.dev/`.

## Updating the docs

The docs live in `docs/` on `main`. Copy them into the site with:

```shell
scripts/sync-docs.sh          # from main
scripts/sync-docs.sh <ref>    # from another branch or commit
```

Each page records the file and commit it came from, and shows a link to that file on GitHub. To add a page, add a `sync` line to `scripts/sync-docs.sh` and its URL to the list in `_layouts/docs.html`.

## Previewing

Open `index.html` in a browser, or serve the folder:

```shell
python3 -m http.server 4000
```

That previews the home page. The docs pages need Jekyll, so check them on the published site after a push.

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
