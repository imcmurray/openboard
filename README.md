# OpenBoard for a team

A project board for a small team, run as one container on your own network: personal links instead
of passwords, every change kept in each work item's History with who made it, and nothing sent
outside your network.

This is a fork of [OpenBoard](https://github.com/igorsyrbu/openboard), a native Mac project manager
for one person. It keeps that app's Rust core (models, rules, SQLite, export and import, the agent
command) and adds an HTTP server and a web app on top of it. The desktop apps are not part of this
fork.

<p align="center"><img src="docs/web/img/board-light.webp" alt="The web app's board: the sidebar with Pinned, Modules and Labels, and lanes from Backlog to Review." width="900"></p>

## What it does

- **Home** across every project: overdue, due this week, in progress, and each project's progress.
  **My work** lists what's assigned to you; **Team** shows everyone's load, and dragging a row
  onto a teammate reassigns it.
- **Board and List** with lane and card menus, drag and drop, overdue and stale cues, **Filters**,
  **Sort** and **Display**.
- **Projects as spaces**: the sidebar shows one project with its Overview, Board, Modules and
  Labels tabs, pins, modules and labels; a space bar switches projects, each with its own theme.
- **Work items** with Markdown notes (checklists tick from the page), links between items, and
  History.
- **Organization** (admins): who leads and works on each project, renaming people, and each
  member's view: **Basics** for new people (Home, My work, Team and the boards) or **Everyday**
  for the rest. Power tools (Display, keyboard shortcuts, palette commands) are a switch each
  person turns on.
- **Ctrl K** finds any work item. **Glass or Solid**, light or dark, on desktop and phone.

<p align="center">
  <img src="docs/web/img/home-dark.webp" alt="Home in dark: Overdue, Due this week and In progress across every project." width="440">
  <img src="docs/web/img/palette-commands.webp" alt="The Ctrl K palette listing commands with their shortcuts." width="440">
</p>
<p align="center">
  <img src="docs/web/img/team.webp" alt="The Team page: one card per person with their open work." width="440">
  <img src="docs/web/img/theme-editor.webp" alt="The theme editor beside a board." width="440">
</p>

## Run it

```bash
cp server/team.example.json server/team.json      # one entry per person: name, role, token
docker compose run --rm openboard new-token       # a token for each person
docker compose up -d --build                      # the first build takes a few minutes
```

Each person opens `http://<host>:8080/u/<their token>/`. The board's data lives in the
`openboard-data` volume. CI also publishes the image to `ghcr.io/imcmurray/openboard-server`.
Running it on a network that can't reach the internet is in [deploy/office/](deploy/office/README.md).

The user guide, with a page for every feature, is in [docs/web/](docs/web/README.md).

## Agents

```bash
openboard help                                  # the guide, for people and agents
openboard add WEB "Fix the footer links" --label Bug
openboard claim WEB-12 --agent claude           # no other agent can take it now
claude mcp add openboard -- openboard mcp       # or any MCP client
```

The `openboard` command (`cd core && cargo build --release --bin openboard`) works on a local
store file with the same names and rules as the board. The full guide is [AGENTS.md](AGENTS.md).

## How it's built

```text
web/     Leptos compiled to WebAssembly: the page
server/  axum: personal links, roles, people, backups; answers /api/call/<method>
core/    Rust: models, rules, SQLite, export and import, the agent command
```

The second half of [AGENTS.md](AGENTS.md) is the map of the code and its rules, for people and
agents changing it.

## License

[MIT](LICENSE)

The glass lens, spring and liquid-selection code ports techniques from rust-glass (MIT OR Apache-2.0).
