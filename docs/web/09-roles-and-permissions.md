# Roles and permissions

Everyone on the team has one of two roles: **admin** or **member**. Your role is shown in the sidebar footer next to your name, for example **Sam Lee · member**.

- **Members** work on items. They see every project and can create, edit, move, assign, label, archive and restore any work item.
- **Admins** can do everything members can, and also set projects up: projects, settings, labels, themes, lanes, modules and pins. Only admins can delete a work item for good, and only admins can import data.

There are no per-project permissions. Every person sees every project, and a role applies to all of them.

## Views: Basics, Everyday and power tools

Besides their role, each member has a **view**, which an admin sets in the **View** row of the Organization page. It decides how much of OpenBoard they see, so new people can start simple and see more as they get used to it. A view only hides controls: a member at Basics may do everything a member at Everyday may, and the server treats them the same.

| View | What it shows |
| --- | --- |
| **Basics** (new members start here) | **Home**, **My work**, **Team**, and each project's board. Cards show the ID, title, priority, assignee and due date. The item panel has the title, notes (tick checklists), assignee, lane, priority, due date and devices. **New Work Item** asks for title, notes, project and assignee, with **More options** for lane, priority and due date. Ctrl K finds work items. |
| **Everyday** | Adds the **Overview**, **Modules** and **Labels** tabs, the sidebar's **Pinned**, **Modules** and **Labels**, labels, modules and type on cards and in forms, **Filters**, **Mine**, **Sort**, the **Board**/**List** switch, the **History** tab (with **Undo**), **Create Linked Item**, adding and removing **Links**, and **Archived Items**. Everyone sees an item's links and the **Blocked** chip. |

Admins always see Everyday.

- A changed view shows the next time the person opens or reloads OpenBoard, never in the middle of what they're doing. When it went up, a **New for you** note lists what appeared.
- Anyone can open the note again from the Appearance menu: **What's in Your View…**.
- The server keeps views in `people.json` beside the board's data, by name, so replacing someone's link keeps their view, and a rename carries it along.

### Power tools

Power tools are a switch each person turns on for themselves: **Appearance** menu, **Power Tools**. They add the **Display** menu, single-key [keyboard shortcuts](07-search-commands-shortcuts.md) and their **?** list, commands in the Ctrl K palette, and switching projects by swiping or with <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>←</kbd>/<kbd>→</kbd>. They're on for admins and off for members until changed, and the choice is kept in this browser (`openboard.power_tools`).

### Preview as (admins)

To see what a member sees, choose **Appearance** › **Preview As** › **Basics** or **Everyday**. A bar at the top of the page says you're previewing; **Stop Preview** (or **Preview As** › **Off**) ends it. A preview turns power tools off and lasts until you reload.

## How it's enforced

Two layers work together:

1. **The page hides what you can't use.** A member doesn't see the **Lane options** (**…**) button on lane headers, **Add lane**, the admin items in the Project options menu, the **Pin to Sidebar**, **Move to Project** and **Delete…** card menu items, the **New Module** button, or the admin-only Ctrl K commands. Right-clicking a lane header or a pinned item shows the browser's usual menu instead of OpenBoard's.
2. **The server checks every request.** Members may call only a fixed list of operations. Anything else, including any operation added in a later version, is refused with **Only an admin can use '…'.** Because of this, a member can't get around the page by calling the server directly.

![A member's view of the board in dark mode: lane headers have the + button but no Lane options button, and the footer reads Sam Lee · member](img/member-board-dark.webp)

A third rule applies to everyone: an item can be assigned only to someone on the team, or to nobody. The server refuses other names with a message such as *'Pat' is not on the team. Pick one of: Ian, Sam Lee, Alex Kim.*

## What each role can do

### Looking around

| Action | Member | Admin |
|---|:-:|:-:|
| See every project, board, list and work item | Yes | Yes |
| Home, My work, Team pages | Yes | Yes |
| Organization page (who leads and works on each project) | Read-only, at `#org` | Yes, in the sidebar |
| Overview, Modules, Labels and Archived Items pages | Yes | Yes |
| A work item's History | Yes | Yes |
| Search and the Ctrl K palette | Yes | Yes |
| Text Filter, **Mine**, **Filters**, **Sort** and **Display** menus | Yes | Yes |
| Module and label rows in the sidebar, **View on Board** | Yes | Yes |
| Open pinned items | Yes | Yes |
| Switch projects (space bar, **All projects**, keys, swipe) | Yes | Yes |
| **Appearance** (Glass/Solid, System/Light/Dark), hide the sidebar, fold sidebar sections | Yes | Yes |

### Work items

Members can set, clear, dismiss and snooze reminders, and add notes to them. Anyone may delete their own notes; only an admin may delete someone else's (the server decides, whatever the page sends). The **Reminders** tab of the Organization page is for admins only. In the Basics view the panel shows a reminder as read-only text, but Home shows fired reminders, with Dismiss and Snooze, to everyone.

| Action | Member | Admin |
|---|:-:|:-:|
| Create a work item (**New Work Item**, lane **+**, **+ Add item**) | Yes | Yes |
| Edit title, notes, priority, type, due date, module | Yes | Yes |
| Move between lanes and reorder (drag, card menu **Status**, **[** **]**, **Ctrl+Enter**) | Yes | Yes |
| Set labels on an item | Yes | Yes |
| Assign to yourself, to anyone on the team, or to nobody (panel, card menu, palette, Team page drag) | Yes | Yes |
| **Copy ID** | Yes | Yes |
| Add or remove an item's [devices](05-work-items.md#device); list a device's other items | Yes | Yes |
| **Archive** a work item | Yes | Yes |
| **Restore** an archived work item | Yes | Yes |
| **Delete…** a work item for good (card menu, palette, Archived Items page) | No | Yes |
| **Pin to Sidebar** / **Unpin from Sidebar** a work item | No | Yes |
| Tick checklist boxes in notes; **Create Linked Item** (card menu, palette) | Yes | Yes |
| Add and remove [links](05-work-items.md#links) between items and to evidence | Yes | Yes |
| **Undo** a change from History | Yes | Yes |
| Set, clear, dismiss and snooze [reminders](05-work-items.md#reminders) | Yes | Yes |
| Add reminder notes; delete your own | Yes | Yes |
| Delete someone else's reminder note; see the Organization **Reminders** tab | No | Yes |
| Fire due reminders (`fire_reminders`; the server does this itself every 15 minutes) | No | Yes, through the server only |
| **Move to Project** a work item (card menu, palette) | No | Yes |

A device's list of items, its counts and the suggested device names cover the same items for everyone: those that aren't archived, in projects that aren't archived.

### Project setup

| Action | Member | Admin |
|---|:-:|:-:|
| Create a project (**New project**, **New Project…**) | No | Yes |
| Rename a project (**Rename…**) | No | Yes |
| **Project Settings…**: name, key, description, people, labels | No | Yes |
| Set a project's lead and members (Organization page, **Project Settings…**) | No | Yes |
| Rename someone on the team (Organization page) | No | Yes |
| Create, rename, recolor or delete labels | No | Yes |
| **Edit Theme…** | No | Yes |
| Reorder projects in the space bar | No | Yes |
| Add a lane (**Add lane**) | No | Yes |
| Lane options: **Rename…**, **Counts As**, **Move Left**, **Move Right**, **Delete Lane…** | No | Yes |
| Create, edit or delete modules (**New Module**, **Edit…**, **Delete**) | No | Yes |
| Reorder or unpin pinned items in the sidebar | No | Yes |
| **Export Project** (download a project as JSON) | Yes | Yes |
| Delete or archive a project | Not in the web app | Not in the web app |

### Data and agents

| Action | Member | Admin |
|---|:-:|:-:|
| Export the whole board through the server (`export_json`; no button in the web app) | Yes | Yes |
| Import a file through the server (`import_json`; no button in the web app) | No | Yes |
| Claim or release a work item for an agent | No | Yes, through the server only |
| Team file, links and backups | — | Done on the server host, not in the web app. See the [Admin guide](10-admin-guide.md). |

The web app shows which agent holds an item (a chip on its card), but has no button to claim or release one. See [Work items](05-work-items.md).

## The Ctrl K palette by role

The palette lists only commands your role can run. See [Search, commands and shortcuts](07-search-commands-shortcuts.md).

| Commands | Who sees them |
|---|---|
| **New Work Item…**, **Go to Home**, **Go to My work**, **Go to Team**, **All Projects…**, **Switch to …** | Everyone |
| On a project page: **Go to Overview/Board/Modules/Labels**, **Archived Items in …**, **Show as Board**, **Show as List** | Everyone |
| With an item open: **Mark … as Done**, **Move … to …**, **Set … Priority to …**, **Assign … to …**, **Unassign …**, **Rename …**, **Copy …**, **Archive …** | Everyone |
| **Use Glass/Solid**, **Theme: System/Light/Dark**, **Hide Sidebar**/**Show Sidebar**, **Keyboard Shortcuts** | Everyone |
| On a project page: **Sort: …** (in views with [Sort](04-board-and-list.md#sort)) | Everyone |
| **New Project…** | Admins |
| On a project page: **Project Settings for …**, **Edit Theme of …**, **Rename …**, **New Module in …** | Admins |
| On a project page: **Export …** | Everyone |
| With an item open: **Pin …**/**Unpin …**, **Delete …** | Admins |

Members export a project from the Project options menu (**Export Project**), which they do see.

## Menus by role

| Menu | Member sees | Admin also sees |
|---|---|---|
| Project options (**…** in the space header, or right-click the header) | **Export Project**, **Archived Items** | **Rename…**, **New Module…**, **Project Settings…**, **Edit Theme…** |
| Card menu (right-click a card or list row) | **Open**, **Status**, **Priority**, **Type**, **Labels**, **Assign to me**, **Assignee**, **Create Linked Item in**, **Copy ID**, **Archive** | **Pin to Sidebar** / **Unpin from Sidebar**, **Move to Project**, **Delete…** |
| Lane options (**…** on a lane header) | — (no button) | **Rename…**, **Counts As**, **Move Left**, **Move Right**, **Delete Lane…** |
| Pinned item options (right-click a pin) | — (browser menu) | **Unpin from Sidebar** |

**Labels** appears in the card menu only when the project has labels, and **Assign to me** only when the item isn't already yours.

## What History records

Every person has their own connection to the store, named after them. History shows who made each change, by the name in the team file, whatever their role. Assignments are stored by name too. That's why admins should choose names that won't change. See [Work items](05-work-items.md).

## Changing someone's role

Roles live in the server's team file, not in the web app. An admin changes a role on the server host and restarts OpenBoard. Until the restart, the old role applies. The person keeps the same link. See the [Admin guide](10-admin-guide.md).

## If a change is refused

If you try something your role doesn't allow (for example, from an old browser tab after your role changed), the message bar at the bottom says **Only an admin can use '…'.** and the page reloads from the server, so nothing changes. Ask an admin to make the change, or to change your role.

## Related pages

- [Getting started](01-getting-started.md)
- [Projects and the sidebar](03-projects-and-sidebar.md)
- [Board and List](04-board-and-list.md)
- [Admin guide](10-admin-guide.md)
