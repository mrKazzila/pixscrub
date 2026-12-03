# GitHub Pages

The project website is a buildless static site in `site/`. GitHub Actions
uploads only that directory; Rust, Node.js, Python and ExifTool are not needed
to publish the website. The CLI and native release workflow are unchanged.

## First publication

1. Commit and push the website and `.github/workflows/pages.yml` to `main`
   when ready. These actions are not performed as part of website preparation.
2. In the repository's **Settings → Pages → Build and deployment**, select
   **GitHub Actions** as the source. This requires repository settings access.
3. If the push happened before Pages was enabled, manually run the **GitHub
   Pages** workflow from `main` in the Actions tab.
4. After a successful deployment, the expected address is
   <https://mrkazzila.github.io/pixscrub/>. The workflow's deployment output is
   the authority for the actual live URL. Preparation does not mean it is live.
5. Add that address to the repository's **About → Website** field.

See [GitHub's Pages Actions guide](https://docs.github.com/en/get-started/start-your-journey/deploying-your-website-automatically).
The workflow publishes on relevant pushes to `main` and on manual dispatch
from `main`; it never deploys pull-request content. Permissions for Pages and
OIDC are scoped to the deployment job. It uploads `site/`, not the whole repo.

## Content and assets

- `index.html`: all visitor-facing content, semantic headings, descriptive
  title/description, canonical URL, social text metadata and SoftwareApplication
  JSON-LD matching the visible documentation.
- `styles.css`: responsive layout, local system fonts, keyboard focus, skip
  link and reduced-motion support. No JavaScript or third-party assets needed.
- `assets/metadata.svg`: original metadata-removal illustration. Its example
  values and caption explicitly distinguish it from a captured CLI session.
- `assets/favicon.svg`: local project mark.
- `assets/social.svg`: editable source for a future raster social preview;
  it is not advertised as an OG image because SVG support varies by platform.
- `llms.txt`: concise facts, links, installation and caveats for readers/tools
  that choose to consume it; it does not guarantee discovery or ranking.
- `sitemap.xml`: canonical page URL, without a fabricated update timestamp.

There is deliberately no project-level `robots.txt`: robots rules are read
from the origin root, `https://mrkazzila.github.io/robots.txt`, not from the
`/pixscrub/` project directory. If you control the account-level Pages site,
its root robots file can advertise this sitemap without blocking project URLs.

## Search visibility after publication

Verify ownership in Google Search Console using an available verification
method and submit `https://mrkazzila.github.io/pixscrub/sitemap.xml`. Request
indexing of the canonical homepage. Add relevant links from the repository
and real project announcements. Search inclusion and ranking are not guaranteed.

Content is readable without JavaScript and gives direct answers about formats,
installation, commands, safety, dependencies, performance evidence and AI
provenance. This follows the emphasis on accessible, helpful original content
in [Google's AI search guidance](https://developers.google.com/search/docs/fundamentals/ai-optimization-guide).
No ratings, benchmark numbers, license terms or download availability are invented.

## Maintenance

Update website instructions and `llms.txt` when CLI flags, platforms, installation
or output behavior changes. Update visible version text and JSON-LD together.
Keep known failures and historical/current validation distinctions accurate.
Publish actual benchmarks only with command, dataset, versions, hardware and
repeated timings. The AI-assisted, manually validated development disclosure
does not replace release-specific evidence or an independent security audit.

For a custom domain or repository rename, update canonical/OG URLs, JSON-LD,
the sitemap, `llms.txt`, README and this guide. Internal assets use relative
paths so the default `/pixscrub/` project prefix works without a build step.

## Optional local preview

From the repository root, `python3 -m http.server 8000 --directory site` serves
the static files at `http://localhost:8000/`. Python is only a preview convenience.
Review wide and narrow layouts, keyboard navigation, installation snippets and
links before publication. No preview, browser checks, tests, lint, formatting,
builds, benchmarks or deployment were run during initial preparation.
