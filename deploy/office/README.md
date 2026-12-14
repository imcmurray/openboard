# 🏢 OpenBoard on a private network

This runs the team board on your own Docker host, on your organization's network. It is never published to the internet: there is no Cloudflare tunnel and no public hostname. Caddy serves HTTPS on the host's internal address, and OpenBoard sits behind it with no port of its own. If the host can't reach the internet, use an offline bundle (below).

Each person opens a personal link, `https://<hostname>/u/<token>/`. There are no passwords: **whoever holds a link acts as that person**. Treat links like passwords, and send each one only to its owner.

## What you need

- A Linux host on your internal network with Docker Engine and the Compose plugin, x86-64 (the image is `linux/amd64` only).
- A DNS name for it, e.g. `openboard.<your internal domain>`, pointing to the address you'll publish on.
- A certificate for that name from your organization's CA (recommended). Without one, Caddy can use its own CA (below).

## 1. Get the images

**With internet access** (to `ghcr.io` and Docker Hub), `docker compose up` pulls them itself. Skip to step 2.

**Offline:** on a machine with internet access, from a checkout of `imcmurray/openboard`, run `deploy/office/bundle.sh`. Copy `deploy/office/dist/openboard-office-<date>-<id>.tar.gz` to the host, then:

```bash
tar xzf openboard-office-*.tar.gz && cd openboard-office-*
sha256sum -c SHA256SUMS
gunzip -c images.tar.gz | docker load
```

The bundle's `.env.example` already names the image it carries (`OPENBOARD_IMAGE=openboard-server:bundle-…`).

## 2. Configure

Do this in the stack folder (the bundle folder, or `deploy/office/`; with Dockge, `/opt/stacks/openboard/`).

```bash
cp .env.example .env              # set OPENBOARD_HOSTNAME, HOST_BIND, OPENBOARD_TLS
```

**`team.json`, with `make-team.sh`** (needs `jq`). Set `OPENBOARD_HOSTNAME` in `.env` first, because the links are built from it.

```bash
./make-team.sh new "Pat Admin:admin" "First Last" "First Last" "First Last" "First Last"
sudo chown 10001 team.json && sudo chmod 400 team.json
```

- One person per argument, `Name[:role]`. The role is `admin` or `member`, and defaults to member. Members can work on items and assign them; admins can do everything, including project setup and import.
- Choose names that won't change, because assignments and History are stored by name.
- The script writes `team.json` and `links.txt`, both mode 600. `links.txt` has one line per person: name, role, link. It's a password list: send each person only their own line, then `shred -u links.txt`.
- The server runs as user 10001, so `team.json` has to belong to it, as the `chown` above does. After that, run the script with `sudo` for `add` and `rotate`, then chown again.

**Backups folder.** Create it before the first start, so that the server can write to it (see [Backups](#backups)):

```bash
sudo install -d -o 10001 -m 700 backups
```

**Certificate.**
- **Your organization's CA (recommended).** Put `cert.pem` (with the chain) and `key.pem` in `./certs`, and set `OPENBOARD_TLS=/certs/cert.pem /certs/key.pem`. The key has to be readable inside the Caddy container.
- **Caddy's own CA.** Leave `OPENBOARD_TLS=internal`. Browsers will warn until each PC trusts Caddy's root. To get the root, run `docker compose cp caddy:/data/caddy/pki/authorities/local/root.crt .` after the first start, then distribute it (for example by GPO).

## 3. Start and check

```bash
docker compose up -d
docker compose ps                                     # openboard healthy, caddy up
curl -s --resolve "$HOST:443:$IP" "https://$HOST/healthz"   # ok   (add -k for Caddy's own CA)
curl -sI --resolve "$HOST:443:$IP" "https://$HOST/u/<admin token>/" | grep -i referrer-policy   # no-referrer
```

Open the admin link in a browser. Then give each person their link, one at a time, by a private channel.

## Running it

- **Adding a person.** Run `sudo ./make-team.sh add "Name[:role]"`, chown `team.json` again, then `docker compose restart openboard`. The team file is read only at startup. To change a role, edit `team.json` the same way.
- **A link leaked.** Run `sudo ./make-team.sh rotate "Name"`, chown `team.json` again, then `docker compose restart openboard`. The old link stops working once the server restarts. Their History and assignments are kept, because those are stored by name.
- **Removing a person.** Delete their entry and restart. Their name stays on past History, and any task still assigned to them keeps their name until someone reassigns it.
- **Logs.** `docker compose logs`. Neither the server nor this Caddyfile logs request paths, because the paths hold the tokens. Keep it that way: don't add a `log` directive.

## Backups

**Built in.** The server writes a backup to `./backups` (mounted at `/backups`) at startup if the last one is a day old or more, then every 24 h. It keeps the newest 14 (set `OPENBOARD_BACKUP_KEEP` under `environment` in `compose.yaml` to change that). They are named `openboard-YYYYMMDDTHHMMSSZ.json`, with the time in UTC. Each is one JSON file with every project, task, label and history entry.

**The folder.** It must exist and be writable by uid 10001 before the first start: `sudo install -d -o 10001 -m 700 backups`. If Docker creates it instead, it will be owned by root, and each backup fails with a line in `docker compose logs openboard` and is tried again an hour later.

**Checking.** Look for `Backup written:` or `Backup failed:` in `docker compose logs openboard`, and run `sudo ls backups/`.

**Sensitive data.** The files hold every work item. Copy them to other protected storage regularly, because a backup on the same host doesn't survive losing the host.

To **restore**, send a file back as an admin. `replace` deletes everything first; `merge` adds and overwrites by id. Pass the admin's token in a variable, not on the command line, so it doesn't land in shell history:

```bash
sudo cat backups/openboard-20261212T020000Z.json | jq -Rs '{json: ., mode: "replace"}' \
  | curl -s --resolve "$HOST:443:$IP" -X POST -H 'content-type: application/json' --data-binary @- \
    "https://$HOST/u/$ADMIN_TOKEN/api/call/import_json"
```

**Manual or off-host.** To take a backup by hand, for example before an upgrade, or to pull one onto another machine:

```bash
curl -s --resolve "$HOST:443:$IP" -X POST -H 'content-type: application/json' -d 'null' \
  "https://$HOST/u/$ADMIN_TOKEN/api/call/export_json" | jq -r .ok > "openboard-$(date +%F).json"
```

For a whole-volume copy, stop the stack and tar the `openboard_openboard-data` volume.

## Upgrading

1. Take a backup (above).
2. Get the new image: `docker compose pull`, or load a newer offline bundle and set `OPENBOARD_IMAGE` in `.env` to its tag.
3. Run `docker compose up -d`.
4. Check `/healthz` and open the board.

To roll back, set `OPENBOARD_IMAGE` to the previous tag and restore the backup from step 1. A newer image may have migrated the store, so don't count on an older image reading it.
