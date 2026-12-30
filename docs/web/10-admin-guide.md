# Admin guide

This page is for the admins who run the team's board: who can open it, how links are handed out and replaced, backups and restores, exports, and upgrades. Installing the stack (the Docker host, DNS name, certificate, and first start) is covered in [the office deployment README](../../deploy/office/README.md). This page doesn't repeat it.

Commands below run in the stack folder on the Docker host: the bundle folder, `deploy/office/`, or `/opt/stacks/openboard/` with Dockge.

## How access works

- There are no passwords or accounts. Each person has a **personal link**, `https://openboard.example/u/<token>/`. **Whoever holds a link acts as that person.** Treat a link like a password.
- The server reads the list of people, their tokens, and their roles from `team.json` **once, at startup**. Any change to `team.json` takes effect only after `docker compose restart openboard`.
- Each person's changes are recorded under their name, so every History entry shows who made it.
- There are two roles, `admin` and `member`. Members work on items. Admins can also change project setup, delete, and import. See [Roles and permissions](09-roles-and-permissions.md) for the full table.
- A link that isn't in `team.json` gets a short page that says **This link is not valid** and asks the person to check the link or ask an admin. It reveals nothing about the board.

## team.json

The server mounts `team.json` read-only at `/config/team.json`. It looks like this (tokens shortened here):

```json
{
  "people": [
    { "name": "Ian", "token": "3f9c…64 hex characters…", "role": "admin" },
    { "name": "Sam Lee", "token": "a01d…", "role": "member" }
  ]
}
```

The server refuses to start if the file breaks any of these rules. The reason appears in `docker compose logs openboard`.

| Rule | Message if broken |
| --- | --- |
| The file is valid JSON with only a `people` list. Each person has exactly `name`, `token`, and `role`. Extra fields such as `password` are refused. | "The team file is not valid: …" |
| At least one person. | "The team file lists no people." |
| A name isn't blank. | "Every person needs a name." |
| A name has no spaces at its start or end. | "The name '…' has spaces around it." |
| Names are unique, ignoring case (`Ada` and `ada` clash). | "The name '…' is listed twice." |
| A token is at least 32 characters. | "*Name*'s token is *n* characters; use at least 32 (`openboard-server new-token`)." |
| A token uses only letters, digits, `-`, and `_`. | "*Name*'s token may use only letters, digits, '-' and '_'." |
| No two people share a token. | "*Name*'s token is also someone else's." |
| A role is `admin` or `member`. | "The team file is not valid: unknown variant …" |

**Choose names that won't change.** Assignments and History are stored by name, not by token. The name also appears in the sidebar footer (for example **Sam Lee · member**), in the assignee lists, and on the Team page.

## make-team.sh

`make-team.sh` writes `team.json` and `links.txt` for you. It needs `jq`. It reads `OPENBOARD_HOSTNAME` from `.env`, because it builds the links from it, so set that first. Each person is given as `"Name[:role]"`. The role defaults to `member`. A name can be 1 to 64 characters.

| Command | What it does |
| --- | --- |
| `./make-team.sh new "Ian:admin" "Sam Lee" "Alex Kim"` | Makes a new team. Refuses if `team.json` already exists. |
| `sudo ./make-team.sh add "Pat Doe[:admin]"` | Adds one person with a new token. |
| `sudo ./make-team.sh rotate "Sam Lee"` | Gives one person a new token. Their old link stops working at the next restart. |
| `sudo ./make-team.sh links` | Writes `links.txt` again from the current `team.json`. |

Every command except `links` writes `team.json` through a temporary file, so a failed run never leaves half a file. It refuses a team with no people or with a name listed twice, ignoring case, as the server does (`Ada` and `ada` clash). Every command also rewrites `links.txt`. Tokens are 64 hex characters from the kernel's random source, the same shape as `openboard-server new-token`.

### File ownership

The server runs as user 10001 and has to be able to read `team.json`. After every `new`, `add`, or `rotate`:

```bash
sudo chown 10001 team.json && sudo chmod 400 team.json
```

Once the file belongs to 10001 with mode 400, only root can read it. That is why `add`, `rotate`, and `links` run with `sudo`.

### Add a person

1. `sudo ./make-team.sh add "Name"` (or `"Name:admin"`).
2. `sudo chown 10001 team.json && sudo chmod 400 team.json`
3. `docker compose restart openboard`
4. Send the new person their line from `links.txt` (see [Handing out links](#handing-out-links)).

### Change a role

1. Edit `team.json` as root and change `"role"` to `"admin"` or `"member"`.
2. Keep the owner and mode (10001, 400).
3. `docker compose restart openboard`.

The person keeps their link. Their page shows the new role after they reload.

### Replace a leaked link

1. `sudo ./make-team.sh rotate "Name"`
2. `sudo chown 10001 team.json && sudo chmod 400 team.json`
3. `docker compose restart openboard`. The old link stops working now, not before.
4. Send the person their new line.

Their History and assignments stay, because those are stored by name.

### Remove a person

1. Delete their entry from `team.json` as root, keeping the owner and mode.
2. `docker compose restart openboard`. Their link stops working.

Their name stays on past History entries. Work items assigned to them keep their name until someone reassigns them. Their name no longer appears in assignee lists, except on an item still assigned to them. No one can assign new work to a name that isn't on the team. The server answers "'*Name*' is not on the team. Pick one of: …".

### Rename a person

Rename people on the **Organization** page (see [Home, My work and Team](02-home-my-work-team.md#rename-someone-admins)). Their link keeps working, and their items, projects and History follow the new name.

The server keeps those names in `people.json` beside the store (`OPENBOARD_PEOPLE` to put it elsewhere), one entry per renamed person: a SHA-256 fingerprint of their token and the new name. The same file keeps each member's view (Basics or Everyday) by name. At startup it lays them over `team.json`'s names, so `team.json` can keep the old name. To make the file match, change the name in `team.json` to the new one; the entry then changes nothing.

A rename made only in `team.json` works like removing the old name and adding a new one with the same link: the old name stays on History entries and on items assigned to it. Use the Organization page instead.

### Making a token by hand

If you edit `team.json` by hand, make each token with:

```bash
docker compose exec openboard openboard-server new-token
```

It prints 64 hex characters.

## Handing out links

`links.txt` has one line per person: name, role, and link. It's a password list, mode 600.

1. Send each person **only their own line**, by a private channel, one at a time.
2. Delete the file: `shred -u links.txt`.

Tell people:

- Their link is their identity. Bookmark it, and don't forward it or paste it into tickets or chats.
- If they think someone else has seen it, tell IT, so the link can be replaced.
- They don't need to sign in. If the link stops working, IT has probably replaced it.

[Getting started](01-getting-started.md) is the page to send new people.

## What the server logs

Request paths hold tokens, so nothing logs them:

- The server never logs request paths. It writes a line when it starts ("OpenBoard is serving *n* people from … on …"), one per backup ("Backup written: …" or "Backup failed: …"), and one when a call fails inside the server. That line names the person and the method, not the link.
- The office `Caddyfile` has no `log` directive, so Caddy keeps no access log. Keep it that way.
- Pages are sent with `Referrer-Policy: no-referrer`, so a link someone clicks in a note doesn't pass the token to the other site. The personal pages are also sent with `Cache-Control: no-store`.

Read the logs with `docker compose logs openboard` (or `docker compose logs` for both containers).

## Outside connections

Neither the server nor the web page contacts anything outside your network:

- The page loads its script, styles and icons from the server itself. It uses no web fonts, no CDN, and no analytics. Every request goes to the server's own address.
- The server makes no outgoing connections: no update check, no telemetry, no crash reporting.
- Caddy with `tls internal` makes its own certificates, so it doesn't contact a certificate authority.
- Links in notes open only when someone clicks them, and then without a referrer.

Building the image from source fetches the Rust crates and `trunk` from the internet. That happens on the build machine, never at runtime.

## Where the data is

| What | Where |
| --- | --- |
| The board: every project, item, label, module, pin, and History entry | SQLite at `/data/OpenBoard.sqlite`, in the Docker volume `openboard_openboard-data` |
| Team file | `./team.json` on the host, mounted read-only at `/config/team.json` |
| Backups | `./backups` on the host, mounted at `/backups` |
| Certificates | `./certs` on the host, read by Caddy |

The browser keeps only personal display choices (see [Look, themes, and project settings](08-look-and-themes.md#what-is-yours-and-what-is-shared)). No board data lives only in a browser.

`GET /healthz` answers `ok` when the server is running. Docker uses it for its health check every 30 seconds.

## Reminders and the server's date

The server fires due [reminders](05-work-items.md#reminders) when it starts and every 15 minutes, as the actor **Reminder**. "Today" is the date in the server's time zone: UTC unless you set `OPENBOARD_TZ_OFFSET_MINUTES` (minutes east of UTC, from -840 to 840, for example `120` for UTC+2) under `environment` in `compose.yaml`. A `TZ` of `UTC` or `Etc/GMT-2` style is also read. The server refuses to start if `OPENBOARD_TZ_OFFSET_MINUTES` isn't a whole number in that range, and prints a hint at start when it is using UTC for a zone it can't read. The log says "Reminders fired: N" when some fired and "Reminders failed: …" on an error.

## Device types

Items can name the computers they're about (see [Device](05-work-items.md#device)). Each device on an item gets its own type. To show what kind of computer a name stands for, and to filter the board by it, set `OPENBOARD_DEVICE_TYPES` to a comma-separated list of `PREFIX=Label`:

```
OPENBOARD_DEVICE_TYPES=ACME-LT-=Laptop,ACME-PC-=Desktop,ACME-SR-=Server
```

- Unset or blank means no types. None are built in.
- A prefix follows the rules of a device name, in any case. The longest matching prefix decides the type, and several prefixes may share a label.
- A label is 1 to 40 characters.
- The server reads the setting when it starts. It refuses to start, naming the entry, if an entry has no `=`, has an empty or invalid prefix, has an empty or too long label or one with control characters, or lists a prefix twice.

Add it under `environment` in `compose.yaml` and restart OpenBoard. People see the change when they reload the page.

## Backups

### Built-in nightly backups

The office `compose.yaml` turns backups on (`OPENBOARD_BACKUPS=/backups`).

- When the server starts, it writes a backup if the newest one is a day old or older (or there is none). After that it writes one every 24 hours.
- Each backup is one JSON file with every project, lane, label, module, pin, work item (archived ones too), and History entry. It holds no tokens.
- Files are named `openboard-YYYYMMDDTHHMMSSZ.json`, with the time in UTC, and are readable only by their owner (mode 600).
- The newest 14 are kept. To keep a different number, set `OPENBOARD_BACKUP_KEEP` (1 or more) under `environment` in `compose.yaml`. The server refuses to start if the value isn't a whole number of 1 or more.
- If a backup fails, for example because the folder belongs to root or the disk is full, the server logs "Backup failed: …" and tries again an hour later.

The `backups` folder must exist and be writable by user 10001 before the first start:

```bash
sudo install -d -o 10001 -m 700 backups
```

To check: look for "Backup written:" or "Backup failed:" in `docker compose logs openboard`, and run `sudo ls backups/`.

The backups hold every work item. Copy them to other protected storage regularly, because a backup on the same host doesn't survive losing the host.

### A backup by hand

Take one before every upgrade, or to pull a copy to another machine. Keep the admin token in a shell variable so it doesn't land in shell history. `$HOST` is the board's hostname, and `$IP` is the address it is published on:

```bash
curl -s --resolve "$HOST:443:$IP" -X POST -H 'content-type: application/json' -d 'null' \
  "https://$HOST/u/$ADMIN_TOKEN/api/call/export_json" | jq -r .ok > "openboard-$(date +%F).json"
```

For a copy of the whole volume, stop the stack and tar the `openboard_openboard-data` volume.

### Restore

Restoring is an admin-only server call. The web app has no import button. Send a backup file back with one of two modes:

| Mode | What it does |
| --- | --- |
| `replace` | Deletes everything on the board first, then loads the file. Use it to roll the whole board back. |
| `merge` | Adds what's in the file and overwrites items with the same id. Everything else stays. |

```bash
sudo cat backups/openboard-20261212T020000Z.json | jq -Rs '{json: ., mode: "replace"}' \
  | curl -s --resolve "$HOST:443:$IP" -X POST -H 'content-type: application/json' --data-binary @- \
    "https://$HOST/u/$ADMIN_TOKEN/api/call/import_json"
```

A successful restore answers with a count, such as `{"ok":{"projects":4,"tasks":31}}`. A file from a newer OpenBoard is refused: "This file was exported by a newer OpenBoard (format version *n*)." People with the board open see the restored data within a couple of seconds.

Before a `replace`, take a manual backup. It can't be undone except by restoring again.

## Exporting a project

Anyone, member or admin, can download one project:

- Open the project menu (**…** next to the project name in the sidebar) and choose **Export Project**.
- Anyone can also press <kbd>Ctrl</kbd>+<kbd>K</kbd> and choose **Export** *project*.

The browser downloads `KEY.json` (for example `OB.json`). It has the project's lanes, labels, modules, work items (archived ones too), pins, and their History, in the same format as a backup. An admin can load it into the board with `import_json` and `mode: "merge"`, as shown above.

Exports hold the project's work, like backups, so store them as carefully. They hold no tokens.

## Upgrading

1. Take a backup by hand (above).
2. Get the new image:
   - **With internet access:** `docker compose pull`.
   - **Offline:** on a machine with internet access, run `deploy/office/bundle.sh` from a checkout. Copy the `openboard-office-<date>-<id>.tar.gz` it writes to the host, then:

     ```bash
     tar xzf openboard-office-*.tar.gz && cd openboard-office-*
     sha256sum -c SHA256SUMS
     gunzip -c images.tar.gz | docker load
     ```

     Set `OPENBOARD_IMAGE` in your stack's `.env` to the bundle's tag (`openboard-server:bundle-…`). The tag is in the bundle's `.env.example` and `IMAGE-DIGEST`.
3. `docker compose up -d`
4. Check: `docker compose ps` shows openboard healthy, `/healthz` answers `ok`, and the board opens from your link.

People with the board open may see a short error at the bottom of the page during the restart ("Can't reach the server." or "The server answered oddly: …"). Reloading the page clears it.

To roll back, set `OPENBOARD_IMAGE` to the previous tag and restore the backup from step 1. A newer image may have migrated the database, so don't count on an older image reading it as it is.

The bundle also carries its own `compose.yaml`, `Caddyfile`, `make-team.sh`, and `README.md`. Compare them with your stack folder's copies before you replace anything. Your `.env`, `team.json`, `certs`, and `backups` are yours to keep.

## Admin tasks inside the app

Most project setup happens in the web app and is admin-only:

- Create, rename, reorder, and set up projects: [Projects and the sidebar](03-projects-and-sidebar.md)
- Lanes, **Counts As**, and deleting lanes: [Board and List](04-board-and-list.md)
- Modules and deleting archived items: [Project pages](06-project-pages.md)
- Project themes, **Project Settings…**, and labels: [Look, themes, and project settings](08-look-and-themes.md)
- Pins and deleting items: [Work items](05-work-items.md)
