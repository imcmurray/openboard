# Working with OpenBoard tasks

OpenBoard is a local project manager. You can read and change its work items with the `openboard`
command, or with its MCP server (`openboard mcp`). Both use the same rules as the app, every change
shows in the app within a second, and each edit is kept in the task's History.

## Names

- Projects have a key: `WEB`. Use it wherever a project is asked for (the name works too).
- Tasks have an id: `WEB-12` (project key, dash, number). Ids never change.
- Status is a lane. Use the lane name ("In Progress", "Review") or a status word:
  `backlog`, `todo`, `doing`, `done`. A project may have several lanes of one status.
- Labels and modules are named per project. Unknown names are refused with the list of real ones;
  run `openboard projects` to see them. Agents can't create labels or modules.
- Priority: `none`, `low`, `medium`, `high`, `urgent`. Type: `task`, `bug`, `feature`, `improvement`.
- Due dates are `YYYY-MM-DD`.

## Command

Every command prints JSON. Errors go to stderr with exit code 1 and say what to fix.

```
openboard projects                                  projects, keys, lanes, labels, modules
openboard repository WEB /absolute/path/to/repo     link local working tree (empty path unlinks)
openboard tasks WEB [--status doing] [--label Bug] [--module Launch] [--all] [--archived]
              [--agent claude] [--session working]
                                                    open work items in board order (--all adds done,
                                                    --archived lists the archived ones instead)
openboard show WEB-12                               one item with notes and change history (each entry includes `actor`)
openboard search "header bug" [--limit 20]          search every project
openboard add WEB "Title" [--notes …] [--status todo] [--priority high] [--type bug]
              [--commit-id abc1234]
              [--due 2026-12-01] [--label Bug] [--label Design] [--module Launch] [--top]
openboard edit WEB-12 [--title …] [--notes …] [--append-notes …] [--status doing]
              [--priority …] [--type …] [--due 2026-12-01 | --no-due]
              [--commit-id abc1234 | --no-commit-id]
              [--label …]… [--add-label …] [--remove-label …] [--module … | --no-module]
              [--agent-session blocked | working --agent claude --claim KEY]
openboard claim WEB-12 --agent claude [--force]     take it before you start: moves it to In Progress;
                                                    prints the claim KEY, yours alone
openboard release WEB-12 [--agent claude --claim KEY]
                                                    hand it back unfinished, for another agent
openboard move WEB-12 "In Progress"                 same as edit --status
openboard done WEB-12                               move to the Done lane
openboard archive WEB-12                            hide it from the board; kept, with its history
openboard restore WEB-12                            bring an archived item back to its lane
openboard delete WEB-12 --yes                       delete for good (no undo); prefer archive
openboard mcp                                       run as an MCP server on stdin and stdout
```

Notes are Markdown (headings, lists, `- [ ]` checklists, quotes, code, bold, italic, links); the app shows them formatted.

Link each project to a local Git working tree in Project Settings or with `openboard repository`. Commit IDs resolve to a full commit hash and Git's exact committer timestamp (ISO 8601 with timezone). The timestamp is read-only; only its visibility changes. The UI shows seven characters and copies the full hash; agent output and exports retain the full hash. `--no-commit-id` unlinks the commit and clears its derived timestamp. Repository paths are machine-local and excluded from exports. Existing resolved commits remain readable when the repository is offline.

`--label` repeats; on `edit` it replaces all labels, while `--add-label` and `--remove-label`
change some. `--append-notes` adds a paragraph to the notes; prefer it to rewriting `--notes`.
Each change records an `actor` in History: set `OPENBOARD_ACTOR` on the CLI (defaults to `"cli"`),
while MCP records the client's `clientInfo.name` and app edits record `""`.

## MCP

Add it to Claude Code with `claude mcp add openboard -- openboard mcp`. Tools: `set_project_repository`, `list_projects`,
`list_tasks`, `get_task`, `search_tasks`, `create_task`, `update_task`, `claim_task`,
`release_task`, `archive_task`, `restore_task`. They take the same fields as the command, in
snake_case (`append_notes`, `add_labels`, `include_done`, `archived`, `agent_session`). There is no delete tool: archive instead, which the user
can undo in the app.

## Claiming work

When more than one agent works on a board, claim an item before you start, so no other agent takes
it. `claim_task` with your agent name (`claude`, `codex`; letters, digits, `.`, `-`, `_`) moves the
item to In Progress and marks it `working` for you; the board shows who holds it. The answer has a
`claim` key, given only to you: keep it for as long as you hold the item, and never use a key you
didn't get from your own claim. Another session with the same agent name has its own key, so it
can't take or change your claim. If another agent or session holds the item, the claim is refused:
pick another item. Set `agent_session` to `blocked` (with your `agent` and `claim`) when you're stuck
and keep the item; claiming it again with your `claim`, or setting `working`, goes on. When you
finish, move it to `done`, which ends the claim; to stop without finishing, `release_task` it with
your `agent` and `claim`. `force` takes over an item another agent or session left behind (a lost
key included); use it only when the user asks. To see what you hold, list your items with `agent`
and `session`.

## Good habits

- Read before you write: `show` the task, or `tasks` the lane, so you don't duplicate work.
- Keep titles short and put detail in notes. Add what you did with `append_notes`.
- Claim a task (or move it to `doing`) when you start it and move it to `done` when it's finished.
- The data is the user's own. To get rid of a duplicate or dropped item, archive it; delete only
  when the user asks.

## Where the data is

`~/Library/Application Support/OpenBoard/OpenBoard.sqlite` on a Mac, `~/.local/share/OpenBoard/OpenBoard.sqlite`
on Linux, and `%APPDATA%\OpenBoard\OpenBoard.sqlite` on Windows. Pass `--store <path>` or set
`OPENBOARD_STORE` to use another file, for example a copy in `/tmp` for trying things out.

<!-- The app's built-in guide (`openboard help`, the MCP server's instructions) ends above this line. -->

# Working on OpenBoard's code

For agents and people changing OpenBoard itself. This fork is a board for a small team: a Rust core,
an HTTP server and a web app, shipped as one container. (The original Mac, Windows and Linux desktop
apps were removed; git history has them.)

## Layout

- `core/` Rust crate `openboard-core`: models, rules, SQLite (`rusqlite`, bundled), JSON export and import. All logic and validation live here.
  - `src/store.rs` the `ProjectStore`; task edits record a `TaskChange` each (the task's history). `src/db.rs` schema migrations and queries. `src/transfer.rs` export and import. `src/search.rs` search: every word must match somewhere (title, notes, id, labels, module, cycle, project), ranked, any script. `src/ffi.rs` the store as JSON calls (`ffi::call(store, method, arguments)`), which the server answers `/api/call/<method>` with: a new store method gets a case there and a test.
  - `src/agent.rs` what agents use: tools (`list_projects`, `list_tasks`, `get_task`, `search_tasks`, `create_task`, `update_task`, `claim_task`, `release_task`, `archive_task`, `restore_task`, plus `delete_task` for the command only: agents archive instead) that take names people see (`WEB-12`, lane names, label names), the MCP handler, and the command-line parser. `src/bin/openboard.rs` is the `openboard` command (`openboard mcp` serves MCP on stdio). The first part of `AGENTS.md` (above its marker line) is the guide built into the binary (`openboard help`, MCP `instructions`), so keep it in step with the tools.
- `samples/sample-data.json` is an export file with test data (5 projects, cycles, modules, labels). A Rust test imports it, so keep it in step with the export format.
- Agent claims: a task's `agent` and `agent_session` (`working`, `blocked`, `idle`, or empty) change only through `claim_task`, `release_task`, and `set_agent_session` in `store.rs`, which take an expected owner (agent name and claim key) and check it inside the transaction. The claim key (`agent_claim`, made by `claim_task` and cleared when the claim ends) tells apart two sessions with one agent name; only the `claim_task` answer shows it, and it is never exported or sent over the C ABI. Every agent is its own process with its own connection, so the store opens its connection with `BEGIN IMMEDIATE` as the default: a write transaction takes the file's write lock before it reads, and a store method that changes tasks, lanes, or their order reads what it changes inside its transaction. `upsert_task` leaves both columns alone on an existing row, so a save from an older copy can't undo a claim. Every path that finishes or archives a task (moves, lane retypes and deletes, archive) ends its claim through `end_claim_if_finished`. Import keeps a claim live in the store, brings a file's held claims in as `idle`, and drops invalid names. The apps show who holds an item and can release it (naming the agent they show); they never claim.
- Lanes: every project has one Backlog lane plus board lanes typed To Do, In Progress, or Done. A task's status is always its lane's type; Rust keeps them in sync.
- `server/` and `web/`: below. `deploy/` the Compose files (`deploy/dockge`, `deploy/office` for a network without internet). `docs/web/` the user guide.

## Build and check

- Run cargo inside each crate (`core/`, `server/`, `web/`); each has its own `Cargo.lock`. Every one is formatted with `cargo fmt` and has no clippy warnings (`-D warnings`); CI checks all three, and the Image workflow builds the container (`server/Dockerfile`) on every push to `main`.
- Core: `cd core && cargo test`. Every rule gets a test here first.
- The `openboard` command (`cargo run --bin openboard -- help`) writes the real local store by default; test it with `--store` on a copy in `/tmp` (copy the `-wal` file too). Archived tasks (`archived_at`) are left out of `tasks`, search, and the board; `archived_tasks` lists them.
- Never touch a real store: test servers get their own data folder.

## Rules

- New fields get a migration appended to `MIGRATIONS` in `db.rs` with a default value, so existing data keeps loading. Bump the export `VERSION` in `transfer.rs` when the file shape changes, and keep importing older versions.
- A store method starts admin-only on the server (`server/src/access.rs`); add it to the member list only when members need it.

# The team server and web app

`server/` and `web/` put the board on a web page for a small team, in one Docker container (`server/Dockerfile`, `docker-compose.yml`). Both are their own crates, on the same core by path.

- The user guide is `docs/web/` (one page per area, screenshots in `docs/web/img/`). A change people can see updates the page that describes it. `/docs/` is otherwise ignored (upstream's own files).
- Escape inside a field leaves the field, never the task panel (the Title field puts its saved text back); the panel keeps its notes draft in `TaskPanel`, so an update to the item doesn't drop it. An invalid link gets a short HTML page (`app.rs`, `INVALID_LINK_PAGE`); the API keeps its JSON error. An address with an unknown project key shows a message and is put back (`State::unknown_key`).

- `server/` (`openboard-server`, axum): each person opens a personal link, `/u/<token>/`, listed with a name and role (`admin` or `member`) in `team.json` (`openboard-server new-token` makes a token; `server/team.example.json`). There are no passwords: a link is the person. Every person has their own store connection with their name as its actor, so History shows who made each change. `POST /u/<token>/api/call/<method>` runs `ffi::call`; `access.rs` lists what a member may call (everything else is admin-only, so a new store method starts admin-only). `GET /u/<token>/api/team` lists names and roles, never tokens. `set_task_assignee` takes only names on the team. `OPENBOARD_BACKUPS` turns on nightly `export_json` backups (`backup.rs`). Pages send `Referrer-Policy: no-referrer` and the server never logs paths, since tokens are in them. Check: `cd server && cargo test && cargo clippy --all-targets -- -D warnings`.
- `web/` (`openboard-web`): Leptos (client-side) compiled to WebAssembly and bundled by trunk (`trunk build --release` writes `dist/`, served from `/assets/`). Logic that can be tested without a browser lives in plain modules (`model.rs`, `address.rs`, `planning.rs`, `board.rs`, `markdown.rs`, `team.rs`, `time.rs`, `cues.rs`, `spaces.rs`, `icons.rs`, `theme.rs`, `appearance.rs`, `glass.rs`, `lens.rs`, `spring.rs`, `indicator.rs`, `glyphs.rs`, `filters.rs`, `display.rs`, `commands.rs`, `draft.rs`, `home.rs`, `reminders.rs`, `shortcuts.rs`, `sort.rs`, `api::decode`); `ui/` draws them. A task keeps the JSON it arrived as and an edit changes one field of it, so fields the page doesn't show go back untouched. Notes are rendered with raw HTML shown as text and only web, mail, and relative links. Check: `cd web && cargo test --lib && cargo clippy --target wasm32-unknown-unknown --all-targets -- -D warnings`, then look at the page in light and dark (headless Chromium works).
- Assignee: a task's `assignee` (a name, or empty for nobody) changes only through `set_task_assignee`, which records it in History; `upsert_task` writes it for a new row and leaves it alone on an existing one, so the desktop apps, which don't know the field, can't clear it when they save. Export format 12 carries it; older files keep the assignee already in the store.
- Device: a task's `devices` (0 to 50 host names in upper case, in the order added; table `task_device`) change only through `add_task_devices` (all or nothing), `remove_task_device` and `set_task_device`; `upsert_task` never writes them. Each task's JSON also has `device`, the first one, for clients that know only one: it is ignored on a save, and `set_task_device` changes only that first device. `device_tasks` and `device_names` cover only tasks that aren't archived, in projects that aren't archived (one SQL fragment in `db.rs`). Export format 18 carries the list; importing a version 17 file adds its one device and removes none, and older files change no devices. `OPENBOARD_DEVICE_TYPES` maps name prefixes to type labels, which `/api/me` sends to the web app.
- Team page: dragging a row onto a teammate's card (or Unassigned) calls `set_task_assignee`; `team::reassign` decides the new assignee and ignores drops that change nothing or name someone off the team. The row moves at once; a failed change reloads, which puts it back. Rows are `div role="button"`, since Firefox starts no drag on a `button`.
- Cues: `task_activity(project_id)` (read-only, member-allowed) returns each open task's latest change time. `web/src/cues.rs` holds the overdue and stale rules: overdue = not Done and due before the browser's local date; stale = In Progress with no change for `STALE_DAYS` = 5 days. New: `task_arrivals(project_id, since)` (read-only, member-allowed) returns when each open task arrived in its project (the latest `created` or `project` History entry) and who brought it; `cues::freshness` gives items others brought in the last `NEW_HOURS` = 24 a `--fresh` value (1 for the first hour, then fading to 0) for a glow on cards and rows, refreshed each minute (`State::minute`). `task_assignments(project_id, since)` (member-allowed) does the same for assignment: when each open task's current assignee got it, and who assigned it; `cues::assigned_freshness` glows an item someone else assigned to you, with the same fade. Display's Highlight new items turns both off.
- Board menus: each lane header has "+" (adds at the top) and, for admins, a "…" menu (also on right-click) with rename, Counts As, move and delete; admins also get "Add lane" after the last lane. Cards and List rows open a task menu on right-click, Shift+F10 or the ContextMenu key. `web/src/menu.rs` holds the items, placement and keyboard rules, `ui/menu.rs` the one popup, `ui/board_menus.rs` the menus and delete dialogs. Everyone gets Create Linked Item in (card menu and palette, `board_menus::create_linked`): New Work Item opens as `Dialog::NewWorkItem(Some(Link))`, prefilled from the item (`draft::Link`, `Draft::linked`), and after creating, `new_item::link_back` adds `- [ ] NEW-ID Title` to the source item's notes (`draft::with_link_line`, read fresh, written with `update_task_from`). Admins also get Move to Project (card menu and palette), which calls `move_task_to_project`: the item takes the new project's next number and its first lane of the same status (else Backlog), keeps labels and a module only by matching name, and drops its cycle and pin.
- Sidebar and spaces: below My work and Team, `ui/sidebar.rs` shows the current project (header with its menu, then Pinned, Modules, Labels) and, at the bottom, a space bar listing every project. Switching slides sideways; Alt+Shift+←/→ and a two-finger horizontal swipe step through projects. Pins are shared by the team per project, and only admins pin, unpin and reorder them (and reorder projects). A chosen module or label narrows the board and list, ANDed with the text filter and Mine. The pure logic is in `spaces.rs` and `icons.rs`.
- Project tabs and pages: under the space header the sidebar has Overview, Board, Modules and Labels tabs; Archived Items is a page reached from the project menu. The address carries the tab (`#KEY`, `#KEY/overview`, `#KEY/modules`, `#KEY/labels`, `#KEY/archived`), so reload, links and Back/Forward land on it; switching project keeps the tab (Archived becomes Board), and choosing a module or label filter opens Board. Only admins create, edit and delete modules and delete archived items; everyone restores them. `address.rs` reads and writes the address, `planning.rs` holds the pages' numbers and lists, `ui/planning.rs` draws them.
- Space theme: the project's `theme_colors`, `theme_mode`, `theme_intensity` and `theme_grain` tint the sidebar and the shell behind the page. `theme.rs` turns them into `--space-color-1..3`, `--space-intensity` and `--space-grain` on `.shell`; `style.css` copies these into registered `--space-tint-*` properties so a project switch blends over the slide. Keep `--space-color-*` unregistered. The sidebar's `data-space-mode` (`auto`, `light`, `dark`) forces its look.
- Glass and solid: popups, the task panel, the space bar, header controls and the sidebar's selected rows are translucent by default. The sidebar footer's Appearance menu switches to Solid and sets the page to System, Light or Dark, kept in `localStorage` (`openboard.appearance.surface`, `openboard.appearance.scheme`) and put on `<html>` (`class="solid"`, `data-theme`). Solid also applies by itself under reduced transparency or without `backdrop-filter`, and under `prefers-contrast: more` (plus a 2px border) and `forced-colors: active`. `glass.rs` holds the contrast check: text must stay readable on the thinnest glass over the strongest space wash. Never put `backdrop-filter`, `filter` or `transform` on an ancestor of a fixed popup.
- Glass: the material tokens live in `style.css`, and the neutral blocks (solid and the media overrides) reset them. `glass.rs` holds the contrast check. The lens is `lens.rs` (pure maths) plus `ui/lens.rs` (glue) and `html.lens`: Chromium only, on `lens::SELECTOR`, never on `.panel` or `.sidebar`. `spring.rs` produces the `--spring-*` easings. The liquid selection is `indicator.rs` plus `ui/liquid.rs`. Every effect sits under `html:not(.solid)`, with overrides for `prefers-reduced-motion`, `prefers-reduced-transparency`, `prefers-contrast: more` and `forced-colors: active`. Idle rule: no frames or timers at rest, observers ignore records that cannot matter to them, and lens maps are rebuilt only for a new size bucket and never under Solid.
- Icons: status, priority, type and module are our own inline SVGs (`glyphs.rs`, drawn by `ui/board.rs`). A card shows a chip for its module (when that project's modules are loaded), and three or more labels collapse into one "N labels" chip.
- Filters and Display: the Board tab's header menus (`ui/board_menus.rs`), for everyone. Filters (`filters.rs`: type, priority, labels; AND across, OR within) lives in `State::filters`, and its Module choice writes `State::scope`, the same value the sidebar's module and label rows set. Both are kept per project in `sessionStorage` (`openboard.filters.<project_id>`). Display (`display.rs`: card properties, Backlog lane, density, Rows, Done lanes shown/collapsed/hidden, Done-lane window) lives in `State::display`, kept in `localStorage` (`openboard.display`), and applies to the board and List only, not My work or Team.
- Sort: a view only, never stored order. `sort.rs` holds the rules (ties by due date, then manual order; Done lanes stay manual under the priority and due date sorts); `visible_columns` applies it, so the board, row cells and List follow. The choice is `State::sort`, kept in `localStorage` (`openboard.sort`), apart from Display; read it through `State::shown_sort()` (Manual without `Feature::Filters`). While sorted, a drop goes through `board::stored_target`: nothing within the card's own lane and row (`ui/sort.rs` shows a hint), else the end of the other lane, and no drop gap opens.
- Project Settings and the theme editor: admin-only, from the sidebar's Project options menu. Settings saves everything with one `save_project_settings` call (repository always null); deleting a label calls `delete_label` at once, after a confirmation. The theme editor previews through `State::theme_draft`, which `space_theme()` uses for that project until the editor closes, and saves with `update_project`. Errors show inside the dialog. Members' allowed methods (`access.rs`) include none of these.
- New Work Item and palette commands, for everyone: the form (`ui/new_item.rs`, defaults and rules in `draft.rs`) opens from the header button, `n` or the palette, with Title, Notes, Project, Status, Type, Priority, Due date, Labels, Module, Assignee and Create more. It calls `create_task` (at the bottom of the lane), then only what differs: `update_task_from`, `set_task_labels`, `set_task_assignee`. Create more keeps it open and clears title, notes and due date. The Ctrl K palette is a combobox over a listbox: commands (`commands.rs`), then found work items. A command matches when every typed word starts a word of its title or keywords; typed queries list at most 8. The list is filtered by role (admin-only commands are only listed for admins) and context (project page, open item), and each command runs the same function as its button or menu item (`ui/board_menus.rs` helpers).
- Board loading: `fetch_board` sends a project's calls at once (`futures::try_join!`). `State::board_cache` keeps every project's board: a switch shows the kept copy at once (`show_board`), then reloads; after a board loads, `prefetch_boards` fetches the missing ones one at a time. `forget_boards` drops them all (and bumps `board_generation`, so an in-flight fetch can't put one back) when `data_version` changes or after this page's own change. Until `board_loaded()`, `ProjectLoading` covers the page under its header (its card fades in after 150 ms) and the sidebar hides Modules and Labels. The page makes no requests except to its own server: no web fonts, CDN or analytics.
- Notes are live (`markdown::to_html(notes, project_keys)`): a checklist box carries its source line (`data-line`), and the panel's click handler (`panel::notes_click`) calls `set_checklist_item(id, line, expected, checked)` (member-allowed), which ticks that one line in a transaction, refuses it when the line no longer reads as `expected`, and records a `checked` or `unchecked` History entry with the item's text (`core/src/checklist.rs`), never folded like notes edits. An id of a known project (`WEB-12`, not in code or links) becomes `a.task-ref`; `State::open_reference` opens it from the loaded items or `search_tasks`.
- Undo (History): `task_history` entries carry their `seq` (never exported). `revert_change(task_id, seq)` (member-allowed; `store.rs`) puts one field back (title, notes, type, priority, due date, module, labels, lane, assignee) through the normal store method, so it records a new entry by the undoer; it refuses when the field no longer reads as the entry's new value, when the lane, module or label it names is gone, and for other fields. The server checks that an assignee it would put back is on the team (`check_revert`). A `device` entry is undone by its names instead: the added one is taken off and the removed one put back, whatever else is on the item. The panel offers Undo on the newest entry of each undoable field, and on each device entry that no newer one names a device of (`model::undoable`).
- Links: the `item_link` table (migration `add_item_links`, after `add_project_people`; the parent repo's design, appended to our own order) holds `blocks`, `relates` and `evidence` (web address or file path) links. `item_links(task_id)`, `create_item_link(source_item, kind, target_item?, target_ref?)`, `delete_item_link(id)` and `blocked_task_ids(project_id)` are member-allowed. Creating refuses self-links, repeats (`relates` either way round) and `blocks` loops, and records `links` History on both items ("blocks WEB-3" / "blocked by WEB-1"). Export format 14 carries links (a project's file keeps only links inside it). `web/src/links.rs` reads them from one item's side and opens only web and mail evidence; the panel's Links section adds and removes them (`Feature::LinkedItems`), and `State::blocked` gives cards a Blocked chip.
- Reminders: the `task_reminder` table (migration `add_task_reminders`, after `add_item_links`) holds at most one reminder per item (`task_id` UNIQUE, `ON DELETE SET NULL`, with a snapshot of the item's key and title). `set_reminder`, `clear_reminder`, `reminders`, `dismiss_reminder` and `snooze_reminder` are member-allowed (`set_reminder` takes only a `person` on the team, `Server::check_reminder_person`); `fire_reminders(today, dry_run)` is admin-only, and `server/src/reminders.rs` calls it at start and every 15 minutes through its own store connection (actor `Reminder`) with today's date at `OPENBOARD_TZ_OFFSET_MINUTES` (else `TZ` when it is UTC or `Etc/GMT±N`, else UTC; no tz database). A reminder is due when `remind_on <= today`, it hasn't fired (`fired_at` NULL) and `last_fired_on < today`, so it fires at most once per date. Each firing runs in its own transaction: `remind` only records History, `reopen` restores and moves a Done item to the top of the first To Do lane, `copy` makes an unticked copy there (`insert_task_in_lane`) linked with `relates` (`link_items`). A failing action rolls back and the reminder is marked fired with `last_error`. A repeat re-arms `remind_on` by `repeat_months` (month-end clamp, `add_months`); a repeating copy moves the row to the new item. Snoozing keeps `snoozed_from` and makes the next firing a plain `remind`. A fired item's reminder outlives its deletion (`task_id` NULL, dismissed by its own id); one that never fired is deleted with it. Export format 16 carries reminders, each with its `notes` nested. Reminder notes: the `task_reminder_note` table (migration `add_reminder_notes`, `reminder_id` REFERENCES `task_reminder` ON DELETE CASCADE) is a dated one-line log per reminder (`add_reminder_note(task_id, body)`: trimmed, 1 to 500 characters, no control characters, `created_at` strictly after the reminder's newest note; History `reminder` "note added: …"); `delete_reminder_note(id, any_author)` is refused for another author unless `any_author`, which `server/src/app.rs` always overwrites with `role == admin` for that method (a client's value is ignored); both methods are member-allowed. The notes ride on every `TaskReminder` (`notes`, newest first), follow a repeating copy's moved row, stay when a fired reminder outlives its item, go with `clear_reminder`, are renamed by `rename_person`, and import by id (so no duplicates) from version 16. The reminder's one-line `note` is shown as its **Label**. The panel's Reminder section is a collapsed header (`button.reminder-toggle`, `aria-expanded`, closed whenever the item changes; the body is `[hidden]` while closed); admins also get a **Reminders** tab on the Organization page (`#org/reminders`, `OrgTab`, `State::org_tab`, hidden from members and in Preview As) with a sortable, filterable table of every reminder (`reminders::table`), Dismiss and Clear. `web/src/reminders.rs` holds the pure rules (Home's fired and Coming up lists, quick dates, summaries); `State::reminders` is loaded with every board and by `reload_all_tasks`; the panel's Reminder section needs `Feature::Reminders`, a card shows `.chip.reminder` for a pending one, and Home's Reminders card shows for everyone.
- Rows by assignee: Display's Rows choice draws the board as one row per person (`board::assignee_rows`: the project's people, others with items, Unassigned). A drop `Target` carries its `row`; a drop in another row also calls `set_task_assignee` (after `move_task` when the lane or place changes), and adding in a row assigns the new item. Done lanes can be Collapsed (a strip that takes drops and opens on a click, for the visit) or Hidden.
- Project people (organizing only; nothing is hidden or granted by it): the `project_person` table (project, name, `lead` or `member`, order; one lead per project) changes only through `set_project_people(project_id, lead, members)` (admin-only; the server accepts only names on the team, like the assignee) and is read with `project_people` (member-allowed). It is its own table, not project fields, so the desktop apps' whole-project saves can't clear it. Export format 13 carries it; older files keep the store's. `web/src/org.rs` holds the rules (the grid's cycle not on it → member → lead, a new lead making the old one a member, Home's order); `ui/org.rs` draws the Organization page (`#org`, a sidebar entry for admins, read-only for members). The lead also shows under the sidebar's project name, on Home tiles, on Team cards and in Overview's People card, and New Work Item's assignee follows the project's lead until one is picked (`Draft::led_by`, `assignee_chosen`). Project Settings has a People section, saved with `set_project_people` after `save_project_settings`.
- Renaming people (Organization page, admins): the server handles `rename_person(name, new_name)` itself (`Server::rename` in `app.rs`): it checks the new name (`people::checked_name`: one line, at most 60 characters, no `"` or `\`, not another teammate's in any case), runs the core's `rename_person` (assignees, project people, History actors and assignee values, in one transaction), writes `people.json` beside the store (`OPENBOARD_PEOPLE`; entries keyed by the SHA-256 of the token, never the token, one per line so the office deploy script can read it with `sed`), and renames the person in the running roster (`Roster` behind a `RwLock`, the member's store actor too), so links keep working. At startup `people.json` is laid over `team.json`. A failed write puts the board back. The web app reloads `me` and the team with the projects, so other pages follow a rename.
- Views (levels): each member is `basics` (the default) or `everyday`, set by an admin with `set_person_level(name, level)` (server-handled, `Server::set_level`), kept in `people.json`'s `levels` by name (so a new link keeps it; a rename moves it). `/api/me` sends `level` (admins: `everyday`); `/api/team` sends each teammate's level to admins only. A view only hides controls, never permissions. `web/src/level.rs` holds the rules: `Feature`s shown from Everyday, (Reminders, the panel's Reminder section, among them) and power tools (Display, single-key shortcuts, palette commands, project swipes), a per-browser switch (`openboard.power_tools`, default on for admins). The page takes the level once at load (`State::level`; a raise never rearranges a page mid-task) and shows the "New for you" note (`Dialog::YourView`) when it went up since `openboard.level.seen`. UI checks go through `State::shows(Feature)`, `shown_display()` (Display masked by the view), `shown_tab()` and `shown_layout()`; an admin's **Preview As** (`State::preview`) shows a level with power tools off.
- Home, for everyone: the address with no fragment (`/u/<token>/`); `#HOME` is still a project with that key. A greeting and the date, then Overdue, Due this week (today through today+7) and In progress across every open project, and a progress tile per project that opens its board. `home.rs` holds the rules, `ui/home.rs` draws them. Going Home removes the `#` with `history.pushState`, so `popstate` is followed as well as `hashchange`.
- Keyboard shortcuts (`shortcuts.rs` decides, `ui/keys.rs` runs them and draws the "?" dialog), the same for everyone:

  | Keys | Action |
  | --- | --- |
  | `n`, `/` (or Ctrl/Cmd+K), `p` | New Work Item, Search, All projects |
  | `g` then `h`, `m`, `t`, `a` | Home, My work, Team, Archived Items (within 1.5 s) |
  | `1` `2` `3` `4` | Overview, Board, Modules, Labels (project pages) |
  | `]`, `[`, Ctrl/Cmd+Enter, `r` | Open item: next lane, previous lane, Done, rename |
  | `\`, `?` | Hide or show the sidebar (kept in `openboard.sidebar.hidden`), list the shortcuts |
  | Alt+Shift+←/→, Esc | Previous or next project, close what is open |

  A single key fires only without Ctrl, Cmd or Alt, outside text fields, and with no menu, dialog, palette, popover or name field open. Ctrl/Cmd+Enter also fires from the task panel's fields.
