# Getting started

OpenBoard is the team's shared work board. You open it in a web browser from a personal link. There is no account to create and no password to remember: the link is you.

This page covers your link, your role, what you see on your first visit, using the board on a phone, and keeping your link private.

## Your personal link

An admin sends you a link that looks like this:

```
https://openboard.example/u/<your-token>/
```

- The long part after `/u/` is your token, 64 letters and digits. It identifies you to the server.
- The server knows you by the name the admin listed for you. Everything you change is recorded in History under that name, and work assigned to you carries that name.
- The address without the last slash (`…/u/<your-token>`) also works. The server sends you on to the address with the slash.
- Bookmark the link in the browser you use for work. That is the only way back in. There is no sign-in page.

You can open the same link in several browsers and on several devices at once. They all act as you.

### If the link doesn't open the board

| What you see | What it means | What to do |
|---|---|---|
| A page that says **This link is not valid** | The server doesn't know this token. It may be mistyped, or an admin may have replaced (rotated) your link or removed you from the team. | Check that you copied the whole link. If it's right, ask an admin for a new one. |
| A page that stays on **Loading…** with a message at the bottom | The page loaded but couldn't reach the server, or the server refused the request. | Reload the page. If the message says **Can't reach the server.**, check your network connection. |
| **Open the board from your personal link.** | The address isn't a personal link (it doesn't start with `/u/<token>/`). | Use the link the admin sent you. |
| A browser certificate warning | The server uses a certificate your PC doesn't trust yet. | Don't click through on your own. Ask IT. See [FAQ and troubleshooting](11-faq-troubleshooting.md). |

## Roles: admin and member

Every person on the team has one of two roles. The sidebar footer shows your name and role, for example **Ian · admin** or **Sam Lee · member**.

- **Members** work on items. They can create, edit, move, assign, label, archive and restore work items in every project, and export a project.
- **Admins** can do everything members can, and also set up projects: create and rename projects, edit project settings, labels and themes, add and change lanes, manage modules, pin items to the sidebar, reorder projects, and delete work items for good.

Controls you can't use aren't shown to you. For example, a member's board has no **Lane options** button on the lane headers. The server checks every change as well, so a change your role doesn't allow is refused. The full list is in [Roles and permissions](09-roles-and-permissions.md).

An admin sets your role in the team file. To change it, ask an admin (see the [Admin guide](10-admin-guide.md)).

## Your first visit

1. Open your link. The page shows **Loading…** while it asks the server who you are.
2. The **Home** page opens. Its title greets you by the time of day (**Good morning** from 5:00 to 11:59, **Good afternoon** from 12:00 to 17:59, **Good evening** otherwise), with today's date under it.
3. Check the sidebar footer: it shows your name and role. If the name is wrong, you have someone else's link. Tell an admin right away.

### What's on the screen

- **The sidebar** on the left:
  - **OpenBoard** at the top, then **Home**, **My work** and **Team**.
  - The current project: its icon and name, a **Project options** button (**…**), and the tabs **Overview**, **Board**, **Modules** and **Labels**.
  - The **Pinned**, **Modules** and **Labels** sections of that project, when it has any.
  - The footer: your name and role, and the **Appearance** button.
  - The space bar at the bottom: **All projects**, one icon per project, and (admins only) **New project**.

  See [Projects and the sidebar](03-projects-and-sidebar.md).
- **The page** on the right. Its header has the page title and, on every page:
  - **New Work Item** (shown once at least one project exists). See [Work items](05-work-items.md).
  - **Search** with **Ctrl K**. See [Search, commands and shortcuts](07-search-commands-shortcuts.md).

  On a project's Board tab the header also has **Filter**, **Mine**, **Filters**, **Sort**, **Display** and the **Board** / **List** switch. See [Board and List](04-board-and-list.md).
- **The task panel** opens on the right when you click a work item. **Esc** closes it.

If no projects exist yet, Home says **No projects yet**. An admin sees **Create a project to start planning.** and a **New Project** button. A member sees **Ask an admin to create a project for the team.**

### Find your way around

| To go to | Click | Or press |
|---|---|---|
| Home | **Home** in the sidebar | **G** then **H** |
| Work assigned to you | **My work** | **G** then **M** |
| What everyone is doing | **Team** | **G** then **T** |
| A project | its icon in the space bar, or a tile on Home | **P** for the list of all projects |
| Search, or run a command | **Search** | **Ctrl K** or **/** |
| The list of keyboard shortcuts | — | **?** |

Single-key shortcuts don't fire while you're typing in a field. See [Search, commands and shortcuts](07-search-commands-shortcuts.md) for all of them.

### Addresses you can bookmark

The part of the address after `#` says which page is open. Reload, Back and Forward keep you on it, and you can bookmark it or add it to your link.

| Address ends with | Page |
|---|---|
| (nothing) | Home |
| `#me` | My work |
| `#team` | Team |
| `#org` | Organization (admins; read-only for members) |
| `#org/reminders` | Organization, Reminders tab (admins; members see People) |
| `#OB` | Project OB, Board tab |
| `#OB/overview`, `#OB/modules`, `#OB/labels` | That project's Overview, Modules or Labels tab |
| `#OB/archived` | That project's Archived Items |

The project key is not case-sensitive in the address (`#ob` works). These addresses include your token, so treat a bookmarked page like the link itself.

## Seeing other people's changes

The board checks the server for changes about every 1.5 seconds. When someone else changes something, your page reloads its data on its own. You don't need to refresh.

Your own changes go to the server at once, and the page reloads from the server after each one. The server is the one source of truth.

## When something goes wrong

Messages appear in a dark bar at the bottom of the page.

- An error stays for about 6 seconds. Click **×** (**Dismiss**) to close it sooner.
- Short confirmations, such as **Copied OB-12**, stay for about 2 seconds.
- If the server refuses a change, the message says why, and the page reloads from the server. Anything that had already moved on screen (a dragged card, a reassigned row) goes back to where it was.

## Browsers and phones

OpenBoard runs in the browser as a WebAssembly app. Use a current desktop or mobile browser. Nothing is installed on your PC.

The layout adapts to the width of the window:

| Width | What changes |
|---|---|
| Wider than 900 px | Sidebar on the left. The page is a rounded card beside it. The task panel opens beside the page. |
| 900 px or narrower (tablets, narrow windows, phones) | The sidebar moves to the top as a strip that takes at most 45% of the screen height and scrolls by itself. **Home**, **My work** and **Team** sit in one row. The space bar sticks to the bottom of the strip, with a fade above it when there's more to scroll. The task panel slides over the page from the right, up to 440 px wide. Buttons and rows get larger touch targets. The Team page shows one card per row. |
| 699 px or narrower | Home, and the Modules and Labels pages, show one card per row. Long titles on Home wrap instead of being cut off. |
| 600 px or narrower (phones) | **New Work Item** shows as a **+** button. List rows stack their parts. The New Work Item form shows its fields in one column. |

![Home page on a 400 px wide phone: sidebar strip with Home, My work and Team on top, the project's tabs and pins, the space bar, and the Overdue card below](img/phone-home.webp)

On a phone:

- Switch projects with the space bar's icons or **All projects**. The two-finger swipe works with a trackpad, not a touch screen.
- If dragging doesn't work on your device, use the task panel or the card menu instead: they set the same things (lane, assignee, and so on).
- To give the page the whole screen, hide the sidebar (see [Projects and the sidebar](03-projects-and-sidebar.md#hiding-the-sidebar)).

![The board on a 400 px wide phone](img/phone-board.webp)

## What's saved where

| What | Where it's kept | Who it applies to |
|---|---|---|
| Projects, work items, lanes, labels, modules, pins, project order, project themes, History | On the server | The whole team |
| Glass or Solid surfaces, System/Light/Dark | This browser (local storage) | You, in this browser |
| Display choices (card properties, density, Backlog lane, Done-lane window) | This browser | You, in this browser |
| Sort | This browser | You, in this browser |
| Team page choices (Done period, collapsed sections, showing all rows) | This browser | You, under your own name, in this browser |
| Sidebar hidden or shown, folded sidebar sections | This browser | You, in this browser |
| Filters and module or label filter for each project | This browser tab, until you close it (session storage) | You, in this tab |
| Text filter, **Mine**, Board or List layout | This page only, until you reload | You |

So a new browser, or a private window, starts with the default look. See [Look and themes](08-look-and-themes.md).

## Keep your link private

**Whoever has your link acts as you.** They can see the whole board and make changes that History records under your name. Treat the link like a password.

- Don't paste it into chat, email, tickets, screenshots or shared documents. Don't share a bookmarked board address either: it contains the same token.
- Don't send your link to a teammate so they can "have a look". Ask an admin to give them their own link.
- There is no sign-out. On a shared or public computer, use a private window and close it when you're done.
- If you think someone else has your link, tell an admin. They can rotate it: you get a new link, and the old one stops working when the server restarts. Your History and assignments are kept, because they're stored by name.

What the system does to protect the link:

- The board is served only over HTTPS. Plain HTTP requests are redirected to HTTPS.
- Pages tell the browser not to send the page address to other sites (`Referrer-Policy: no-referrer`). Following a link in a work item's notes doesn't reveal your token to that site.
- Personal pages are marked not to be cached (`Cache-Control: no-store`).
- Neither OpenBoard nor the HTTPS proxy in front of it logs request paths, because the paths contain tokens.
- Other people see your name and role, never your token.

## Next steps

- [Home, My work and Team](02-home-my-work-team.md)
- [Projects and the sidebar](03-projects-and-sidebar.md)
- [Board and List](04-board-and-list.md)
- [Work items](05-work-items.md)
