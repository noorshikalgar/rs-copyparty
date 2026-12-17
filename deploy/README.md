# Deploy with Docker / Portainer

Prebuilt image: `docker pull ghcr.io/noorshikalgar/rs-copyparty:latest` (published by `.github/workflows/docker.yml`).

## 1. Get the image onto the Docker host

**Build on the host** (needs this repo there):

```
docker build -t rs-copyparty:0.1.0 .
```

**Or build here and import**: `docker save rs-copyparty:0.1.0 -o dist/rs-copyparty-0.1.0.tar`,
then Portainer → Images → Import → pick the `.tar`.

## 2. Config

Put `deploy/rs-copyparty.toml` in the host folder you mount at `/config` (e.g. `/srv/rs-copyparty/rs-copyparty.toml`).
Set a real password (hash: `docker run --rm -i rs-copyparty:0.1.0 --hash-password`).
Volume `path`s are paths **inside** the container (`/data`, or more mounts you add).

## 3. Stack

Portainer → Stacks → Add stack → paste `deploy/docker-compose.yml` → change the left side of the volumes → Deploy.
Open `http://<host>:3923`.

## Notes

- The container runs as uid 1000. For uploads the shared folder must be writable by it (`chown -R 1000:1000 /srv/share`) or set `user:` in the stack.
- Deleted items go to `.trash` inside each volume (hidden in the UI) and are deleted for good after 30 days.
- Sign-ins (`/config/sessions.json`) and share links survive restarts.
- Share links are saved in `/config/shares.json`: keep `/config` on a volume or links vanish when the container is recreated.
- Search: files are indexed at start (a minute on big drives), then kept fresh by a watcher. Changes a watcher can't see
  (network drives, Docker Desktop on Windows) show up within 15 minutes.
- Thumbnails are cached in `/config/cache` (safe to delete).
- Network drive (WebDAV): `http(s)://<host>:3923/dav/`. Windows sends passwords only over https: put it behind
  your reverse proxy with TLS for Explorer to sign in.
- Video and HEIC thumbnails use the ffmpeg inside the image (~220 MB). For the ~24 MB image without them:
  `docker build --build-arg FFMPEG=0 -t rs-copyparty .`
- Health check: `GET /api/info`.
