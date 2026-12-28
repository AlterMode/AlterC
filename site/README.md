# altermode.xyz

Single-page site for AlterMode and its first product, AlterC. Plain HTML, CSS, and one small script; no framework, no external fonts, no analytics.

## Files

- `index.html` — the page.
- `assets/styles.css` — layout, type, and the mode console.
- `assets/app.js` — the four-mode selector (keyboard and pointer).
- `assets/mark.svg`, `assets/favicon.svg` — the rotary mark.
- `robots.txt`, `sitemap.xml` — crawler basics.

## Run locally

```bash
cd site
python3 -m http.server 8080
# open http://localhost:8080
```

## Deploy

The site is served from `Websites USA` (192.3.180.153) by nginx, `root /var/www/altermode.xyz`, with a Let's Encrypt certificate. DNS is on Namecheap BasicDNS (`A @` and `A www` both point at the server).

The `Websites USA` host in ServerBox is the working connection (`root@192.3.180.153`, port 22). If your key can open SSH directly, upload from the repository root:

```bash
rsync -az --delete site/ root@192.3.180.153:/var/www/altermode.xyz/
ssh root@192.3.180.153 'nginx -t && systemctl reload nginx'
```

If direct SSH says `Permission denied (publickey)`, use ServerBox's command runner instead of changing keys on the box. Files go under `/var/www/altermode.xyz` owned by `www-data`, and nginx only needs `nginx -t && systemctl reload nginx` after an upload.

On the server, the vhost lives at `/etc/nginx/sites-available/altermode.xyz.conf` (linked into `sites-enabled`), with a Let's Encrypt certificate at `/etc/letsencrypt/live/altermode.xyz/` (certbot renews it). It only serves static files; the two WordPress sites on the same box are separate vhosts and roots. A pre-change backup of the nginx configuration is at `/root/backups/nginx-config-20261228-before-altermode.tar.gz`.

## Notes

- Copy is current to December 2026: AlterC is described as a private preview, and the recipe snippet is labeled as a sketch.
- The site makes no network requests after loading. Keep it that way unless there is a concrete reason.
