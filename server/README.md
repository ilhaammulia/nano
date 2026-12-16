# Nano cloud save server

Keeps your PS2 memory cards, PS2 save states, PSP saves and PSP save states in sync
between all your devices. Nano uploads after you close a game and downloads the newest
save before you start one.

## Run it (Docker)

```sh
cd server
docker build -t nano-server .
docker run -d --name nano-server --restart unless-stopped \
  -p 8787:8787 -v nano-saves:/data nano-server
```

## Run it (no Docker)

```sh
cd server && cargo build --release
./target/release/nano-server          # data goes to ./nano-data
```

Settings (environment variables): `NANO_DATA` (default `./nano-data`, `/data` in Docker),
`NANO_BIND` (default `0.0.0.0:8787`), `NANO_SIGNUP=off` (stop new accounts, see below).

## Accounts

There is nothing to set up on the server. Everyone creates their own account from the Nano app,
and every account has its own saves that nobody else can see.

In Nano open **Saves**, then **Sign in to cloud saves**, and fill in:

1. **Server address**, for example `http://homelab:8787` (or just `homelab:8787`)
2. **Username**. If it is new, the server creates the account.
3. **Password** (at least 8 characters). It is sent once and never stored in Nano. The server
   keeps only a salted argon2 hash, and Nano keeps a sign-in token.

Do the same on each device. Syncing then runs by itself: before a game starts and after it closes.
You can also press **Sync saves now**, **Change cloud account** or **Sign out** on the Saves screen.

Once everyone has an account, you can stop strangers from creating more by restarting the server
with `NANO_SIGNUP=off`. Existing accounts keep working.

```sh
nano-server user list              # who has an account
nano-server user remove alice      # login stops working, saves stay on disk
```

(In Docker: `docker exec nano-server nano-server user list`.)

## Good to know

- The server keeps the last 5 older versions of every save in `versions/`.
- Nano backs up a local save to `data/backups/` before replacing it.
- If two devices changed the same save while apart, the newest wins and the other copy is kept.
- Save states only load on the same emulator version, so keep PCSX2/PPSSPP updated on all devices.
- Use plain http only on your home network. For access from outside, put it behind a reverse
  proxy with https (Caddy, Traefik, Nginx) or a VPN such as Tailscale/WireGuard.
