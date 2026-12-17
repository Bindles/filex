# Filex site

This folder holds the deployment files for the Filex website. The site content is in [`../docs`](../docs).

- `manifest.json`: Freebuff Sites manifest. Paths resolve from this folder, so `assetsDirectory` is `../docs` and the Worker module is `worker.mjs`.
- `worker.mjs`: passes every request to `env.ASSETS.fetch(request)`.
- `site.json`: site ID and URLs, kept here so `.freebuff/project-id` stays untouched.

Site: <https://filex-9a9bz1.freebuff.site/>. Preview: <https://filex-9a9bz1-preview.freebuff.site/>.

To test the static files locally:

```bash
python -m http.server 8123 --bind 127.0.0.1 --directory docs
```

To deploy from the workspace root, call Sites `deploy` with `manifestPath: "site/manifest.json"`, one environment at a time (`preview` first), and a new `requestId` UUID for each change.
