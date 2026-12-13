# 🤝 Handoff: OpenBoard for the UTB IT team

Read this before you start. It carries the context from the Claude Code session on Ian's laptop (2026-12-12 to 13), which built everything here. That session's `.llm/` notes and memory don't leave the laptop, so this file replaces them.

## 🎯 Goal and the people

- **Who:** Ian McMurray (GitHub `imcmurray`) runs a 5-person IT team at UTB. He forked OpenBoard, a Mac-first personal project manager with a Rust core, so the team can see who is doing what and what's done.
- **How it runs:** in Docker on Linux, as a web page.
- **How people sign in:** each person opens a personal link, `/u/<token>/`. There are no passwords for now.
  - Ian said SSO or Cloudflare Access may come later. He deferred Access, so don't set it up unasked.
- **Preferences:** Ian wants **more Rust and WebAssembly** in the repo. Write new front-end code in Rust (Leptos), not JS frameworks.
- **Next job:** run it on the courthouse's own Docker host with `deploy/office/`. The tunnel plan in issue imcmurray/openboard#1 is dropped (see Next below).

## 🧭 Repository facts that bite

- `origin` is the fork, `imcmurray/openboard` (public). `upstream` is `igorsyrbu/openboard`.
- **`gh` in this clone defaults to upstream.** Always pass `-R imcmurray/openboard`. Never open issues or PRs, or push, to upstream.
- Upstream's design rejects multi-user features ("no members" in `AGENTS.md`), so the fork carries them. Keep team features inside `server/` and `web/` where possible, so upstream merges stay painless.
  - The one core change is the task assignee (below).
- Everything is on `main`. The `team-server` branch is merged and can be deleted.
- Git-ignored, never commit:
  - `server/team.json`, `deploy/dockge/team.json` and `deploy/dockge/.env` hold the personal links and the tunnel token.
  - `.llm/` is ignored through `.git/info/exclude`.
- Commit style Ian uses: one line, present tense, ends with a period, no Claude attribution. Ask before committing or pushing.

## 🏗️ What was built (all on `main`)

### `server/`: crate `openboard-server` (axum)

- **Team file.** `team.json` lists `{ "name", "token", "role": "admin" | "member" }`.
  - Tokens must be at least 32 characters, using `[A-Za-z0-9_-]`.
  - Generate one with `openboard-server new-token` (64 hex characters).
- **Settings come from environment variables:**
  - `OPENBOARD_STORE`, default `/data/OpenBoard.sqlite`;
  - `OPENBOARD_TEAM`, default `/config/team.json`;
  - `OPENBOARD_WEB`, default `/app/web`;
  - `OPENBOARD_LISTEN`, default `0.0.0.0:8080`.
- **Routes:**
  - `GET /healthz`
  - `GET /u/{token}/` serves the page, and `/u/{token}` redirects to it.
  - `GET /u/{token}/api/me` returns `{"ok":{"name","role"}}`.
  - `GET /u/{token}/api/team` returns names and roles only, never tokens.
  - `POST /u/{token}/api/call/{method}` runs a store method with a JSON body.
  - `/assets/*` serves the web app's files.
- **How a call works.**
  - The call handler passes requests to `openboard_core::ffi::call`, the same JSON bridge the Windows app uses.
  - Answers are `{"ok":…}` or `{"error":{"kind","message"}}`.
  - Error kinds map to HTTP statuses: bad_call 400, forbidden 403, not_found 404, invalid_input or import 422, anything else 500.
- **Each person has their own `ProjectStore`,** with their name as its actor, so History records who made each change.
  - SQLite transactions start with `BEGIN IMMEDIATE`, so several connections can write safely.
  - `data_version` is per connection: a person's own writes don't bump their own version, so the page reloads itself after each change.
- **Access.**
  - Members may only call the methods listed in `access.rs`: item work plus `set_task_assignee`. Admins may call anything.
  - A method added to the store later is admin-only until someone adds it to that list.
- **Assignee check.** `set_task_assignee` accepts only names in `team.json`, or `""` for nobody.
- **Security.**
  - Every response sends `Referrer-Policy: no-referrer` and `X-Content-Type-Options: nosniff`.
  - Personal routes send `Cache-Control: no-store`.
  - Responses are gzipped (the wasm file goes from 610 KB to 258 KB).
  - The server **never logs request paths**, because they contain tokens.
- **Dockerfile** (`server/Dockerfile`), built from the repo root. It has three stages:
  1. trunk builds the WebAssembly app (`rust:1.100-bookworm`, trunk 0.22.2 downloaded for `uname -m`);
  2. cargo builds the server;
  3. the runtime is `debian:bookworm-slim` with `git` and `curl`, running as user `10001`, with a healthcheck.

  The image is about 173 MB. A cold build takes about 7 minutes. The core embeds `AGENTS.md` at compile time, so the Dockerfile copies it.
- `docker-compose.yml` at the root is for trying it on a dev machine.

### `web/`: crate `openboard-web` (Leptos 0.8 CSR → wasm, bundled by trunk with `public_url = /assets/`)

- **Logic tested without a browser:**
  - `model.rs`: a task keeps the raw JSON it arrived as. `update_arguments` changes one field and leaves out `commit_id` and `commit_date`, so unknown fields survive and the store keeps the linked commit.
  - `board.rs`: lane order, `drop_index`, `is_noop`, `apply_move`.
  - `markdown.rs`: raw HTML shows as text, only http, https, mailto and relative links survive, and images become links.
  - `team.rs`: initials, `my_work`, and `summary` (per person: in progress, up next, done in the last 7 days; plus unassigned).
  - `time.rs`, and `api::decode` and `api::base_path` in `api.rs`.
- **Views in `ui/`:**
  - `mod.rs` holds `State`, a set of signals in context.
  - `Page` is Project, MyWork or Team, reflected in the address as `#KEY`, `#me` or `#team`.
  - `mod.rs` also handles reloads and polls `data_version` every 1.5 s. Reloads wait while a drag is in progress or a glide is settling.
  - `board.rs`: Board and List.
    - Drag and drop: a gap the height of the card opens at the landing spot; the move shows at once; cards glide into place with FLIP; reduced motion is respected.
  - `panel.rs`: the task panel, including Assignee and "Assign to me", and History.
  - `search.rs`: Ctrl K search.
  - `people.rs`: the My work and Team pages.

### Core change: the assignee (`core/`)

- **Data.**
  - `TaskItem.assignee: String`, empty for nobody.
  - Migration `add_task_assignee`; export format version 12.
- **Writing it.**
  - `ProjectStore::set_task_assignee(id, assignee)` trims the name, rejects control characters and names over 64 characters, and records History field `assignee`.
  - `upsert_task` writes the assignee only on insert, so the Mac and Windows apps, which don't know the field, can't clear it.
  - Import keeps the store's value for files older than version 12, and an invalid name comes in as nobody.
- **Bridge.** `ffi::call` handles `set_task_assignee`.
- **Still missing.** The agent CLI and MCP (`core/src/agent.rs`) don't show or set the assignee yet.

### CI and deploy

- `.github/workflows/ci.yml` gained `web` and `server` jobs.
  - `web` runs fmt, clippy for wasm32, and tests.
  - `server` runs fmt, clippy and tests, then builds the Docker image.
- `.github/workflows/image.yml` publishes `ghcr.io/imcmurray/openboard-server`.
  - Tags: `latest` from main, `sha-<short>`, and semver for `v*` tags.
  - **Platform: linux/amd64 only.**
  - The first run succeeded, and the image **pulls without logging in** (checked).
- `deploy/dockge/` holds the stack:
  - `compose.yaml` runs `openboard` (no host port; reached only through the tunnel) and `cloudflared` (`cloudflare/cloudflared:2026.11.1`, `TUNNEL_TOKEN` from `.env`, starts after OpenBoard is healthy).
  - `.env.example` and `team.example.json`.
  - The tunnel's public hostname must point to `http://openboard:8080`.

## 🧪 How to check changes

- **Rust:** stable 1.100 or newer, plus `rustup target add wasm32-unknown-unknown`. Trunk: `cargo install trunk --locked --version 0.22.2`.
- **Core:** `cd core && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`. Expect 96 tests.
- **Server:** `cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`. Expect 14 unit and 19 HTTP tests.
- **Web:** `cd web && cargo fmt --check && cargo clippy --target wasm32-unknown-unknown --all-targets -- -D warnings && cargo test --lib && trunk build --release`. Expect 43 tests.
- **Linux desktop app** still builds: `cd linux && cargo check`.
- **In a browser.** Run the server locally against a store in a temp folder:
  - `OPENBOARD_STORE=/tmp/x/store.sqlite OPENBOARD_TEAM=/tmp/x/team.json OPENBOARD_WEB=web/dist OPENBOARD_LISTEN=127.0.0.1:18092 server/target/debug/openboard-server`
  - Load the sample data as an admin by posting `{"json": <contents of samples/sample-data.json>, "mode": "replace"}` to `/u/<admin token>/api/call/import_json`. That gives 5 projects and 56 tasks; one project is archived.
  - Drive it with Playwright in headless Chromium, in light and dark and at 400 px wide, and look at the screenshots. Ian's global instructions favor making temporary debug pages and screenshots when stuck.
- **Never touch the real store:** `~/.local/share/OpenBoard/` on Linux, `~/Library/Application Support/OpenBoard/` on a Mac.

## 🚀 Next: the courthouse's own Docker host (decided 2026-12-12)

The plan in issue #1 (a homelab Dockge stack behind the Cloudflare tunnel) is **dropped**. Ian's homelab policy (`~/Development/homelab/POLICY.md` §3) keeps everything court-related off the tunnel, even with Access and 2FA. A UTB IT team board is court-related.

- **What to use:** `deploy/office/`. OpenBoard runs behind Caddy, which serves HTTPS on the host's court address. There's no tunnel and no public hostname.
  - TLS comes from the court's CA, or from Caddy's internal CA.
  - `bundle.sh` makes an offline tarball (both images, `docker save`, pinned by a local tag, plus checksums) for a host that can't pull.
  - `README.md` covers setup, people, leaked links, backups and restore, and upgrades.
- **Checked 2026-12-12** on the workstation: bundle → `docker load` → `up` → `/healthz`, the 308 redirect from :80, `Referrer-Policy`, the admin and member roles (a member's import gets 403), an export and replace-import round trip, both TLS modes, no token in any log, and the board in headless Chromium.
- **Still to do at the court:** pick the host and DNS name, get a certificate, write `team.json` with real names (ask Ian), and decide whether to start empty or bring the laptop's board over (`export_json` / `import_json`, README "Backups").
- `deploy/dockge/` (tunnel) stays for non-court use only.

## 🔜 Follow-ups (in priority order)

- [x] **Nightly backups.** The server writes `export_json` to a mounted `/backups` daily and keeps the last 14. Write the Rust tests first (naming, pruning).
- [x] **`server/README.md`** and `deploy/office/README.md` (setup, people, leaked links, backups, upgrades).
- ~~Cloudflare Access~~: not for court data (POLICY.md §3).
- [ ] **Admin screens for project setup:** lanes, labels, modules. IT examples: labels Hardware, Network, Accounts, Software; lanes "Waiting on user" and "Waiting on vendor".
- [x] **Overdue and stale cues,** and a weekly summary on the Team page (devteam run, merged 2026-12-12; stale = In Progress with no change for 5 days, from `task_activity`).
- [ ] **Assignee in the agent CLI and MCP** (`core/src/agent.rs`, and the guide part of `AGENTS.md` above its marker line).
- [ ] **Smaller items:**
  - Two tabs for the same person share one connection, so writes in one tab don't show in the other until a reload.
  - Add a Content-Security-Policy; trunk's inline script needs a hash.
  - The project switcher is cramped on narrow screens.
  - Model types are duplicated in `web/src/model.rs`. A shared `openboard-model` crate that builds for wasm would remove that.

## ⚠️ Side effects from the laptop session (for the record)

- `docker volume prune -f` ran once, which removed unused anonymous volumes on the laptop. Use `docker rm -v` for test containers instead.
- `docker logout ghcr.io` ran on the laptop to test the anonymous pull.
- The laptop's Rust was upgraded to stable 1.100.1, and trunk was installed.
