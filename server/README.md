# 🌐 openboard-server

The team server: it puts the OpenBoard core behind personal links (`/u/<token>/`) and serves the WebAssembly board from `web/`. The design notes are in the last section of `AGENTS.md`.

- **Running it for a team on your own network:** [`deploy/office/README.md`](../deploy/office/README.md). That covers the network, TLS, people, leaked links, backups and upgrades.
- **Trying it on a dev machine:** `docker compose up -d --build` at the repo root (the image build takes about 7 minutes).

## Settings

These are environment variables:

| Variable | Default |
|---|---|
| `OPENBOARD_STORE` | `/data/OpenBoard.sqlite` |
| `OPENBOARD_TEAM` | `/config/team.json`, read at startup |
| `OPENBOARD_WEB` | `/app/web` |
| `OPENBOARD_LISTEN` | `0.0.0.0:8080` |
| `OPENBOARD_BACKUPS` | unset = off; a folder for nightly backups |
| `OPENBOARD_BACKUP_KEEP` | `14`, must be 1 or more |
| `OPENBOARD_DEVICE_TYPES` | unset = no types; device name prefixes and their types, like `ACME-LT-=Laptop,ACME-PC-=Desktop`, read at startup |

The office setup's [Backups section](../deploy/office/README.md#backups) covers the folder, restoring and off-host copies.

`openboard-server new-token` prints a token (64 hex characters).

## Developing

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd ../web && trunk build --release && cd ../server
OPENBOARD_STORE=/tmp/ob/store.sqlite OPENBOARD_TEAM=/tmp/ob/team.json OPENBOARD_WEB=../web/dist \
  OPENBOARD_LISTEN=127.0.0.1:18092 cargo run
```

Never point it at a real store. The server never logs request paths, because they hold tokens; keep it that way.
