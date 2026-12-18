# Nano cloud save server

A small self-hosted service that keeps saves in sync between every device running Nano. It stores each person's PS2 memory cards, PS2 save states, PSP saves and PSP save states. Nano uploads new saves while you play and after a game closes, and downloads the newest copy before the next launch.

One server can serve a whole household: every account has its own private saves. It is a single Rust binary with no external database, packaged as a Docker image, and it speaks a small HTTP API.

## Run it with Docker

```sh
cd server
docker build -t nano-server .
docker run -d --name nano-server --restart unless-stopped \
  -p 8787:8787 \
  -v nano-saves:/data \
  nano-server
```

Check that it is up:

```sh
curl http://localhost:8787/v1/health
# ok
```

The container stores everything in the `/data` volume (`nano-saves` above) and listens on port 8787.

The same setup as a Compose file:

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
      # Turn off new sign-ups once everyone has an account:
      # NANO_SIGNUP: "off"

volumes:
  nano-saves:
```

## Run it without Docker

```sh
cd server
cargo build --release
./target/release/nano-server          # data goes to ./nano-data
```

On Windows run `.\target\release\nano-server.exe`. You need Rust stable.

## Settings

All settings are environment variables:

| Variable | Default | What it does |
|---|---|---|
| `NANO_DATA` | `./nano-data` (`/data` in the Docker image) | Folder where accounts and saves are stored |
| `NANO_BIND` | `0.0.0.0:8787` | Address and port to listen on |
| `NANO_SIGNUP` | `on` | Set to `off` to stop new accounts from being created. Existing accounts keep signing in |

## Connect Nano

There is nothing to create on the server. Accounts are made from the Nano app.

On every device, open **Settings → Cloud Saves** (or **Saves → Sign in to cloud saves**) and fill in:

1. **Server address**, for example `http://homelab:8787`. Plain `homelab:8787` works too; Nano adds `http://`.
2. **Username.** If it is new, the server creates the account.
3. **Password**, at least 8 characters. It is sent once and never stored in Nano. The server keeps only a salted argon2 hash, and Nano keeps a sign-in token.

Do the same on each device with the same username and password. Then syncing runs by itself:

- **Before a game starts:** Nano syncs first, downloading any save that is newer on the server, then launches the game.
- **While a game is running:** when a save file changes, Nano uploads it a few seconds later, so a crash does not lose progress. It never downloads during play.
- **After a game closes:** Nano runs a full sync a few seconds later to upload anything still newer locally and pick up saves from other devices.

You can also run **Sync now** from **Settings → Cloud Saves**, or **Sync saves now** on the Saves screen. **Change account** signs in as someone else; **Sign out** forgets the token on this device.

Once everyone has an account, restart the server with `NANO_SIGNUP=off` to stop strangers from creating more.

## Managing accounts

```sh
nano-server user list              # show accounts and how many devices are signed in
nano-server user remove alice      # stop logins for alice; her saves stay on disk
```

With Docker, prefix the same commands with `docker exec nano-server`:

```sh
docker exec nano-server nano-server user list
```

If you changed `NANO_DATA` from its default, set the same value when running these commands.

## What syncs

Nano finds saves in the emulators' own save folders (a portable folder beside the emulator, or the usual per-user Documents folder) and syncs four kinds:

| Kind | Where it comes from |
|---|---|
| `ps2-memcards` | PCSX2 memory cards (`.ps2`, `.mc2` files or card folders) |
| `ps2-states` | PCSX2 save states (`.p2s`) |
| `psp-saves` | PPSSPP savedata folders (`PSP/SAVEDATA`) |
| `psp-states` | PPSSPP save states (`.ppst`) |

Each save is packed into a zip and compared by SHA-256 hash. Zips are deterministic, so the same save content always produces the same hash.

## How conflicts are handled

- If only one side changed, the newer side is copied over.
- If both sides changed since the last sync, the newest copy wins. The other copy is not lost: when Nano replaces a local save it first backs it up to `data/backups/`, and before the server overwrites a save it keeps the previous version in `versions/`.
- The server rejects a stale upload: if the copy on the server changed since the device last synced, the upload gets a `409` answer and nothing is overwritten.
- After Nano installs or downloads a save, it verifies the SHA-256 hash of the bytes before writing them.
- Save states only load on the same emulator version, so keep PCSX2 and PPSSPP updated on all devices.

## Data on disk

Everything lives under `NANO_DATA`:

```
accounts.json                                              accounts, password hashes and hashed device tokens
users/<username>/saves/<kind>/<name>.zip                   current save archive
users/<username>/saves/<kind>/<name>.json                  metadata: key, hash, size, modified, device, dir
users/<username>/versions/<kind>/<name>/<timestamp>.zip    older versions (the latest 5 per save)
```

Back up the whole data folder or Docker volume. It holds both the accounts and the saves.

## Security notes

- The server speaks plain HTTP. Passwords are sent only on sign-in and the device token is sent on every request. Run it on a trusted home network, or put it behind an HTTPS reverse proxy (Caddy, Traefik, Nginx) or a VPN such as Tailscale or WireGuard for access from outside.
- Passwords are stored only as argon2 hashes. Device tokens are stored only as SHA-256 hashes, and each account can have up to 20 signed-in devices.
- New accounts can be created by anyone who can reach the server while `NANO_SIGNUP` is on. Turn it off once everyone has signed up.
- Signing out in Nano clears the token on that device only. To cut an account off, run `nano-server user remove <name>`.
- Keep `data/nano.toml` in Nano private too: it holds the device token for your account.

## HTTP API

All endpoints except `/v1/health` and `/v1/login` need `Authorization: Bearer <token>`.

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/v1/health` | Returns `ok`; needs no auth |
| `POST` | `/v1/login` | Body `{"username","password"}`. Returns `{"token","created"}`. Creates the account if the username is free and sign-up is on. `400` invalid username or short password, `401` wrong password, `403` sign-up off |
| `GET` | `/v1/saves` | Lists the signed-in user's saves as JSON metadata (`key`, `hash`, `size`, `modified`, `device`, `dir`) |
| `GET` | `/v1/saves/{kind}/{name}` | Downloads one save archive, or `404` |
| `PUT` | `/v1/saves/{kind}/{name}` | Uploads one save archive |

`PUT` headers:

| Header | Meaning |
|---|---|
| `X-Nano-Hash` | SHA-256 hex of the request body. A mismatch returns `400` |
| `X-Nano-Base` | Hash the device last synced (optional). If the server copy differs, the answer is `409` and the current metadata is returned |
| `X-Nano-Device` | Name of the uploading device, stored in metadata |
| `X-Nano-Dir` | `1` when the save is a folder |

Uploading the same content the server already has returns `200` without writing anything. Request bodies are limited to 1 GiB. `kind` and `name` must be 1 to 200 characters, cannot be `.` or `..`, and cannot contain slashes, backslashes, control characters or any of `:*?"<>|`.
