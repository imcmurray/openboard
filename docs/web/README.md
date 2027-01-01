# OpenBoard team web app: user guide

OpenBoard's team web app puts a project board on a web page for a small team. Everyone opens
their own personal link. Changes are shared at once, and every change is kept in the work item's
history with the name of the person who made it.

![The OpenBoard App board in the web app: the sidebar with Pinned, Modules and Labels on the left, lanes from Backlog to Review on the right.](img/board-light.webp)

## Guide

| Page | What it covers |
| --- | --- |
| [Getting started](01-getting-started.md) | Your personal link, roles, the first visit, browsers and phones |
| [Home, My work and Team](02-home-my-work-team.md) | The pages that look across every project, and reassigning work by drag and drop |
| [Projects and the sidebar](03-projects-and-sidebar.md) | Switching projects, pins, module and label rows, the project menu, hiding the sidebar |
| [Board and List](04-board-and-list.md) | Lanes, cards, dragging, menus, Filters, Sort and Display |
| [Work items](05-work-items.md) | The New Work Item form, the task panel, notes in Markdown, history, archiving |
| [Project pages](06-project-pages.md) | Overview, Modules, Labels and Archived Items |
| [Search, commands and shortcuts](07-search-commands-shortcuts.md) | Ctrl K and every keyboard shortcut |
| [Look and themes](08-look-and-themes.md) | Glass or Solid, light or dark, project themes and settings |
| [Roles and permissions](09-roles-and-permissions.md) | What members and admins can each do |
| [Admin guide](10-admin-guide.md) | People and links, backups, export and import, upgrades |
| [FAQ and troubleshooting](11-faq-troubleshooting.md) | Common questions and fixes |

Installing the server on your own network is covered in
[deploy/office/README.md](../../deploy/office/README.md).

## A quick tour

1. Open your personal link. You land on **Home**: what is overdue, due this week and in
   progress across every project.
2. Pick a project in the sidebar or the space bar at its bottom. Its board opens.
3. Press **N** to add a work item. Drag cards between lanes as the work moves.
4. Click a card to open it in the task panel. Edit any field there. Its **History** tab shows
   who changed what.
5. Press **Ctrl K** to find any work item or run a command. Press **?** to see every shortcut.

![Home in dark: a greeting, then Overdue and Due this week side by side, In progress below.](img/home-dark.webp)

The screenshots in this guide use the sample data in `samples/sample-data.json`, with the team
Ian (admin), Sam Lee and Alex Kim (members).
