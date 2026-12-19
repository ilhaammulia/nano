# Nano server — Komodo deployment guide

Komodo runs Docker Compose files through its UI/API. It has two parts:

- **Core** — web UI, API, and scheduler. Runs once on a control host (needs a database).
- **Periphery** — agent on each server that actually runs `docker compose`.

The Nano server stack is a single `compose.yaml` plus a Komodo stack definition (TOML).

## Files in `server/`

| File | Purpose |
|---|---|
| `Dockerfile` | Builds the `nano-server` image |
| `compose.yaml` | Docker Compose definition (what Komodo deploys) |
| `komodo-stack.toml` | Komodo stack configuration (server, paths, env vars) |

## Step 1: Install Komodo Core (control host)

On the machine that will run the Komodo web UI:

```sh
mkdir -p /opt/komodo/core && cd /opt/komodo/core
```

Create `compose.yaml` (Core + FerretDB, from Komodo docs):

```yaml
services:
  postgres:
    image: ghcr.io/ferretdb/postgres-documentdb:17-0.107.0-ferretdb-2.7.0
    labels:
      komodo.skip:
    restart: unless-stopped
    volumes:
      - postgres-data:/var/lib/postgresql/data
    environment:
      POSTGRES_USER: ${KOMODO_DATABASE_USERNAME}
      POSTGRES_PASSWORD: ${KOMODO_DATABASE_PASSWORD}
      POSTGRES_DB: postgres

  ferretdb:
    image: ghcr.io/ferretdb/ferretdb:2.7.0
    labels:
      komodo.skip:
    restart: unless-stopped
    depends_on:
      - postgres
    volumes:
      - ferretdb-state:/state
    environment:
      FERRETDB_POSTGRESQL_URL: postgres://${KOMODO_DATABASE_USERNAME}:${KOMODO_DATABASE_PASSWORD}@postgres:5432/postgres

  core:
    image: ghcr.io/moghtech/komodo-core:2.3
    init: true
    restart: unless-stopped
    depends_on:
      - ferretdb
    ports:
      - 9120:9120
    env_file: ./.env
    environment:
      KOMODO_DATABASE_ADDRESS: ferretdb:27017
    volumes:
      - keys:/config/keys
      - /srv/appdata/komodo/backups:/backups

  periphery:
    image: ghcr.io/moghtech/komodo-periphery:2.3
    init: true
    restart: unless-stopped
    depends_on:
      - core
    env_file: ./.env
    volumes:
      - keys:/config/keys
      - /var/run/docker.sock:/var/run/docker.sock
      - /proc:/proc
      - /srv/appdata/komodo/periphery:/srv/appdata/komodo/periphery

volumes:
  postgres-data:
  ferretdb-state:
  keys:
```

Create `.env`:

```env
KOMODO_DATABASE_USERNAME=komodo
KOMODO_DATABASE_PASSWORD=<long-random>
KOMODO_HOST=http://<control-host>:9120
KOMODO_TITLE=Komodo
KOMODO_LOCAL_AUTH=true
KOMODO_INIT_ADMIN_USERNAME=admin
KOMODO_INIT_ADMIN_PASSWORD=<long-random>
KOMODO_FIRST_SERVER_NAME=control-host
KOMODO_WEBHOOK_SECRET=<long-random>
KOMODO_JWT_SECRET=<long-random>
KOMODO_DISABLE_USER_REGISTRATION=true
```

Start Core:

```sh
docker compose up -d
```

Open `http://<control-host>:9120` and log in as the admin user.

## Step 2: Install Komodo Periphery on the homelab server

On the server that will run Nano:

```sh
mkdir -p /opt/komodo/periphery && cd /opt/komodo/periphery
```

Create `compose.yaml` (Periphery agent, connects to Core):

```yaml
services:
  periphery:
    image: ghcr.io/moghtech/komodo-periphery:2.3
    init: true
    restart: unless-stopped
    env_file: ./.env
    volumes:
      - keys:/config/keys
      - /var/run/docker.sock:/var/run/docker.sock
      - /proc:/proc
      # Root directory for stacks must match inside and outside the container
      - /srv/appdata/komodo:/srv/appdata/komodo

volumes:
  keys:
```

Create `.env`:

```env
PERIPHERY_CORE_ADDRESS=ws://<control-host>:9120
PERIPHERY_CONNECT_AS=homelab
PERIPHERY_CORE_PUBLIC_KEYS=file:/config/keys/core.pub
PERIPHERY_ROOT_DIRECTORY=/srv/appdata/komodo
```

You need the Core public key. From the Core container:

```sh
docker cp <core-container>:/config/keys/core.pub ./core.pub
```

Then copy `core.pub` into the Periphery keys folder and start:

```sh
docker compose up -d
```

The homelab server should now appear in Komodo's UI under Servers.

## Step 3: Add the Nano server stack

Copy the Nano server files to the homelab server:

```sh
# On the homelab server
mkdir -p /srv/appdata/komodo/stacks/nano-server
# Copy compose.yaml and komodo-stack.toml from the nano repo into this folder
```

The stack files (`server/compose.yaml`, `server/komodo-stack.toml`) from the Nano repo go here.

Edit `komodo-stack.toml` and set:

- `server = "homelab"` — match the Periphery `CONNECT_AS` name
- `run_directory = "/srv/appdata/komodo/stacks/nano-server"` — where compose.yaml lives
- Uncomment `NANO_SIGNUP=off` once everyone has an account

## Step 4: Register the stack in Komodo

In the Komodo UI:

1. Go to **Stacks** → **Add Stack**
2. **Server:** `homelab`
3. **Run directory:** `/srv/appdata/komodo/stacks/nano-server`
4. **File paths:** `compose.yaml`
5. **Environment:** paste the contents from `komodo-stack.toml` (the `environment` block)
6. **Auto pull:** off (image is built locally)
7. **Deploy**

Or register via TOML (Resource Sync):

```toml
[[stack]]
name = "nano-server"
[stack.config]
server = "homelab"
run_directory = "/srv/appdata/komodo/stacks/nano-server"
file_paths = ["compose.yaml"]
project_name = "nano-server"
environment = """
NANO_DATA=/data
NANO_BIND=0.0.0.0:8787
# NANO_SIGNUP=off
"""
auto_pull = false
poll_for_updates = true
auto_update = false
send_alerts = true
```

## Step 5: Connect Nano to the server

On each device running Nano:

1. Open **Saves** → **Sign in to cloud saves**
2. **Server address:** `http://<homelab>:8787` (or just `<homelab>:8787`)
3. **Username:** any name — the server creates the account on first use
4. **Password:** at least 8 characters

Repeat on every device. Each account has its own saves.

## Managing accounts

```sh
# From Komodo UI: run a one-off command in the nano-server container
docker compose -f /srv/appdata/komodo/stacks/nano-server/compose.yaml exec nano-server nano-server user list

docker compose -f /srv/appdata/komodo/stacks/nano-server/compose.yaml exec nano-server nano-server user remove alice
```

Or through Komodo's **Run Stack Service** feature in the UI.

## Turning off sign-ups

Once everyone has an account, set `NANO_SIGNUP=off` in `komodo-stack.toml`, update the stack in Komodo, and redeploy:

```sh
# Edit komodo-stack.toml, then redeploy via Komodo UI or:
docker compose -f /srv/appdata/komodo/stacks/nano-server/compose.yaml up -d --force-recreate nano-server
```

## Verification

Check the server is reachable:

```sh
curl http://<homelab>:8787/v1/health
# Expected: ok
```
