# Nano Cloud Save Server

**A lightweight, self-hosted sync server for [Nano](../README.md).**

`nano-server` is a single Rust binary (no external database required) packaged as a Docker image. It stores per-account save archives, retains the last 5 older versions of every save, and exposes a minimal HTTP API for automatic cloud sync across devices.

## Quick Start (Docker)

```sh
cd server
docker build -t nano-server .
docker run -d --name nano-server --restart unless-stopped \
  -p 8787:8787 \
  -v nano-saves:/data \
  nano-server
```

Verify it is healthy:

```sh
curl http://localhost:8787/v1/health
# ok
```

### Docker Compose

```yaml
services:
  nano-server:
    image: nano-server:latest
    container_name: nano-server
    restart: unless-stopped
    ports:
      - "8787:8787"
    volumes:
      - nano-saves:/data
    environment:
      NANO_DATA: /data
      NANO_BIND: 0.0.0.0:8787
      # Disable open registration once all accounts exist:
      # NANO_SIGNUP: "off"

volumes:
  nano-saves:
```

## Running from Source

Requires Rust stable:

```sh
cd server
cargo build --release
./target/release/nano-server          # stores data in ./nano-data
```

## Environment Variables

| Variable | Default | Description |
|---|---|---|
| `NANO_DATA` | `./nano-data` (`/data` in Docker) | Directory for accounts and save archives |
| `NANO_BIND` | `0.0.0.0:8787` | Listen address and port |
| `NANO_SIGNUP` | `on` | Set to `off` to disable new account registration |

## Connecting Nano

Accounts are created directly from the app. On each device, open **Settings → Cloud Saves** (or **Saves → Sign in to cloud saves**) and enter:

1. **Server address** (e.g., `http://homelab:8787`; `http://` is added automatically if omitted).
2. **Username** (created automatically on first sign-in while `NANO_SIGNUP=on`).
3. **Password** (minimum 8 characters; sent once and never stored by Nano).

Syncing then runs automatically:

- **Before launch:** downloads newer saves from the server.
- **During play:** uploads changed saves a few seconds after modification (never overwrites local files mid-game).
- **After exit:** runs a full bidirectional sync.

## Account Management

```sh
nano-server user list              # list accounts and signed-in device counts
nano-server user remove alice      # revoke logins for alice (preserves saves on disk)
```

With Docker:

```sh
docker exec nano-server nano-server user list
```

## Synced Save Types

| Kind | Source |
|---|---|
| `ps2-memcards` | PCSX2 memory cards (`.ps2`, `.mc2`, or card folders) |
| `ps2-states` | PCSX2 save states (`.p2s`) |
| `psp-saves` | PPSSPP savedata folders (`PSP/SAVEDATA`) |
| `psp-states` | PPSSPP save states (`.ppst`) |
| `3ds-saves` | Azahar savedata folders (`user/sdmc/...`) |
| `3ds-states` | Azahar save states (`user/states`) |

Each archive is a deterministic zip compared by SHA-256 hash. Conflicts keep the newest copy while backing up the displaced version locally (`data/backups/`) and on the server (`versions/`, latest 5 per save). Stale uploads fail safely with HTTP `409`.

## Storage Layout

```text
accounts.json                                              accounts, Argon2 hashes, SHA-256 device tokens
users/<username>/saves/<kind>/<name>.zip                   current save archive
users/<username>/saves/<kind>/<name>.json                  metadata (key, hash, size, modified, device, dir)
users/<username>/versions/<kind>/<name>/<timestamp>.zip    previous versions (latest 5 per save)
```

## Security

- The server speaks plain HTTP. Run it on a trusted LAN, behind a TLS reverse proxy (Caddy, Traefik, Nginx), or over a VPN (Tailscale, WireGuard) when exposed remotely.
- Passwords are stored as salted **Argon2** hashes; device tokens are stored as **SHA-256** hashes (up to 20 devices per account).
- Set `NANO_SIGNUP=off` once everyone has an account.
- Keep `data/nano.toml` on client devices private.

## HTTP API

All endpoints except `/v1/health` and `/v1/login` require `Authorization: Bearer <token>`.

| Method | Path | Description |
|---|---|---|
| `GET` | `/v1/health` | Health check (`ok`); unauthenticated |
| `POST` | `/v1/login` | JSON `{"username","password"}` → `{"token","created"}` (`400` invalid input, `401` bad password, `403` sign-up disabled) |
| `GET` | `/v1/saves` | List the authenticated user's save metadata |
| `GET` | `/v1/saves/{kind}/{name}` | Download a save archive (`404` if missing) |
| `PUT` | `/v1/saves/{kind}/{name}` | Upload a save archive (max 1 GiB) |

`PUT` headers:

| Header | Description |
|---|---|
| `X-Nano-Hash` | Required SHA-256 hex digest of the body (`400` on mismatch) |
| `X-Nano-Base` | Optional previously synced hash (`409` if server copy changed) |
| `X-Nano-Device` | Device name recorded in metadata |
| `X-Nano-Dir` | `1` when the save represents a directory |

Identical uploads return `200` without rewriting disk state. `kind` and `name` must be 1–200 characters, cannot be `.` or `..`, and cannot contain `/`, `\`, control characters, or `:*?"<>|`.
