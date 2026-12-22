# Deploy with Docker / Portainer

Full guide: [Docker & Portainer](https://noorshikalgar.github.io/rs-copyparty/docs/docker.html).
Prebuilt image: `docker pull ghcr.io/noorshikalgar/rs-copyparty:latest` (published by `.github/workflows/docker.yml`).

## 1. Get the image

Nothing to do: the stack pulls `ghcr.io/noorshikalgar/rs-copyparty:latest`.
To build it yourself instead: `docker build -t rs-copyparty .`, and use that name in the stack.

## 2. Config

Put `deploy/rs-copyparty.toml` in the host folder you mount at `/config` (e.g. `/srv/rs-copyparty/rs-copyparty.toml`).
Set a real password (hash: `docker run --rm -i ghcr.io/noorshikalgar/rs-copyparty --hash-password`).
Volume `path`s are paths **inside** the container (`/data`, or more mounts you add).

## 3. Stack

Portainer → Stacks → Add stack → paste `deploy/docker-compose.yml` → change the left side of the volumes → Deploy.
Open `http://<host>:3923`.

## Notes

- The container runs as uid 1000 and needs its own right to write to the shared folder; `access` in the config can't give that.
  Test: `docker exec rs-copyparty sh -c 'touch /data/.write-test && rm /data/.write-test && echo OK'`.
  If it is refused, set `user:` or `group_add:` in the stack: see
  [Files on disk](https://noorshikalgar.github.io/rs-copyparty/docs/docker.html#files-on-disk). Avoid `chmod 777` and a blind `chown -R`.
- Deleted items go to `.trash` inside each volume (hidden in the UI) and are deleted for good after 30 days.
- Sign-ins (`/config/sessions.json`) and share links survive restarts.
- Share links are saved in `/config/shares.json`: keep `/config` on a volume or links vanish when the container is recreated.
- Search: files are indexed at start (a minute on big drives), then kept fresh by a watcher. Changes a watcher can't see
  (network drives, Docker Desktop on Windows) show up within 15 minutes.
- Thumbnails are cached in `/config/cache` (safe to delete).
- Network drive (WebDAV): `http(s)://<host>:3923/dav/`. Windows sends passwords only over https: put it behind
  your reverse proxy with TLS for Explorer to sign in.
- Behind a reverse proxy set `[server] trusted_proxies`, or one visitor's wrong passwords lock out everyone:
  [how](https://noorshikalgar.github.io/rs-copyparty/docs/config.html#behind-a-reverse-proxy).
- Video and HEIC thumbnails use the ffmpeg inside the image (~220 MB). For the ~24 MB image without them:
  `docker build --build-arg FFMPEG=0 -t rs-copyparty .`
- Health check: `GET /api/info`.
