# Project pages: Overview, Modules, Labels, and Archived Items

Each project has four tabs under its name in the sidebar: **Overview**, **Board**, **Modules**, and **Labels**. A fifth page, **Archived Items**, isn't a tab. You open it from the project menu, the palette, or a shortcut. This page covers every page except Board, which has its own guide: [Board and List](04-board-and-list.md).

All four pages count the project's work items that aren't archived. They ignore the board's text **Filter**, **Mine**, **Filters**, and the module or label filter, so the numbers are always for the whole project.

## Moving between the tabs

| How | What it does |
| --- | --- |
| Click **Overview**, **Board**, **Modules**, or **Labels** in the sidebar | Opens that tab of the current project. |
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> <kbd>4</kbd> | Opens Overview, Board, Modules, or Labels. These keys work only while a project page is open. |
| Arrow keys, <kbd>Home</kbd>, <kbd>End</kbd> on a focused tab | With focus on the tab row, the arrows go to the next or previous tab (wrapping), <kbd>Home</kbd> to Overview and <kbd>End</kbd> to Labels. The tab opens as focus moves. |
| <kbd>Ctrl</kbd>+<kbd>K</kbd>, then **Go to Overview** (and so on) | The same, from the palette. See [Search, commands, and shortcuts](07-search-commands-shortcuts.md). |

The <kbd>Tab</kbd> key stops on one tab only: the selected one, or **Board** when none is selected. The arrow keys move along the row from there.

When you switch to another project, you stay on the same tab. The exception is Archived Items: switching from it opens the other project's Board.

## Addresses

The part of the address after `#` records the page, so a reload, a bookmark, or Back and Forward bring you back to the same place. Your personal link always comes first, for example `https://openboard.example/u/<your token>/#OB/overview`.

| Address ends in | Page |
| --- | --- |
| *(no `#`)* | Home |
| `#me` | My work |
| `#team` | Team |
| `#OB` | Board of the project whose key is OB |
| `#OB/overview` | Overview |
| `#OB/modules` | Modules |
| `#OB/labels` | Labels |
| `#OB/archived` | Archived Items |

- The key and the page name can be typed in any case: `#ob/Overview` works. A trailing `/` is ignored.
- An unknown page name after the key opens the Board.
- When an admin changes the project's key in **Project Settings…**, the address in that admin's browser switches to the new key. Bookmarks and links that others saved with the old key no longer find the project.
- Bookmarks hold your personal link. Don't share them. See [Getting started](01-getting-started.md).

## Overview

![Overview page of the OpenBoard App project: four number tiles, the Progress card, and the Due soon, Recently completed, Modules, and Labels cards](img/page-overview.webp)

The page title is the project's name. The page shows these parts from top to bottom.

### Number tiles

| Tile | Counts |
| --- | --- |
| **Open** | Items that aren't Done. Backlog, To Do, and In Progress items all count. |
| **In progress** | Items in a lane that counts as In Progress. |
| **Overdue** | Items that aren't Done and whose due date is before today. The number turns red when it is above 0. |
| **Done** | Items in a lane that counts as Done. |

"Today" is the date on your own computer or phone, in your local time zone. An item's status comes from its lane's **Counts As** setting, so a renamed lane still counts correctly. See [Board and List](04-board-and-list.md).

### Progress

- A bar shows the share of items that are Done, in the project's color.
- Below it, a legend gives the count for each status, in this order: **Done**, **In Progress**, **To Do**, **Backlog**. Statuses with no items still show, with 0.
- The line under the legend reads, for example, **29% done**. The percentage is Done divided by all items, rounded to the nearest whole number (a half rounds up). A project with no items shows 0%.

### Due soon

- Lists items that aren't Done and are due within the next 14 days. Overdue items are included.
- Sorted by due date, soonest first. Items due the same day are sorted by number.
- Shows at most 8 items.
- Each row shows the item's ID, its title, and its due date. An overdue date is red.
- When nothing qualifies, the card reads **Nothing due in the next 14 days.**

### Recently completed

- Lists Done items, the most recently completed first. Shows at most 8.
- When nothing is Done, the card reads **Nothing finished yet.**

Click any row in **Due soon** or **Recently completed** to open that item in the task panel.

### Modules and Labels cards

- **Modules** lists every module in the project with "done/total" (for example **1/6**) and a progress bar. With no modules, it reads **No modules yet.**
- **Labels** lists every label with its color dot, "done/total", and a progress bar. With no labels, it reads **No labels yet.**
- Click a row to open the Board, filtered to that module or label. A chip such as **Module: Board** appears in the page header. Click its **×** to remove the filter.

An item counts toward a label if the label is one of its labels, so an item with three labels counts on three rows.

### People card

**People** lists the project's lead (marked **Lead**) and its members, each with the number of open items assigned to them in this project. With nobody set, it reads **Nobody yet.** Admins get an **Edit People…** button, which opens **Project Settings…**. See [Organization](02-home-my-work-team.md#organization-admins).

## Modules page

![Modules page: one card per module, each with its description, progress bar, done count, percentage, and buttons](img/page-modules.webp)

A module groups related work, like an epic or a feature. Each item belongs to at most one module.

### Module cards

Each module has a card with:

- The module icon and name.
- The description, or **No description.** in gray when there is none.
- A progress bar, then "*done* of *total* done" (for example **2 of 6 done**) and the percentage.
- **View on Board**: opens the Board filtered to this module.
- **Edit…** and **Delete** (admins only).

When the project has no modules, the page reads **No Modules Yet** with the line "A module groups related work, like an epic or a feature, so you can see how far it is."

### Create a module (admins)

1. Open the dialog in one of these ways:
   - On the Modules tab, click **New Module** in the page header.
   - Open the project menu (**…** next to the project name in the sidebar) and choose **New Module…**.
   - Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and choose **New Module in** *project***…**.
2. Type a **Name**. It is required: **Create** stays disabled while the name is blank.
3. Optionally type a **Description** ("What this module delivers").
4. Click **Create**, or press <kbd>Enter</kbd> in the Name field.

Spaces at the start and end of the name and description are removed. The new module goes into the project you are viewing.

### Edit a module (admins)

1. Click **Edit…** on the module's card.
2. Change the **Name** or **Description** in the **Edit Module** dialog.
3. Click **Save**, or press <kbd>Enter</kbd> in the Name field.

### Delete a module (admins)

1. Click **Delete** on the module's card.
2. The dialog asks **Delete the "*name*" module?** and says **Its work items stay, without a module.**
3. Click **Delete Module** to confirm, or **Cancel**. Focus starts on **Cancel**.

The module's items are kept. They just have no module afterwards.

### Closing the dialogs

In every module dialog, **Cancel**, <kbd>Esc</kbd>, or a click outside the dialog closes it without saving. If someone else deletes the module while you have its dialog open, the dialog closes by itself. If the server refuses a change, the message appears at the bottom of the page for about 6 seconds.

Members see the cards and **View on Board**, but no **New Module**, **Edit…**, or **Delete**. The server refuses module changes from members, as described in [Roles and permissions](09-roles-and-permissions.md).

## Labels page

![Labels page: one card per label with its color dot, item count, progress bar, and View on Board](img/page-labels.webp)

Labels sort work across modules, like Bug, Design, or Docs. An item can have any number of labels from its own project.

Each label has a card with:

- Its color dot and name.
- How many items carry it: **0 items**, **1 item**, **5 items**.
- A progress bar, "*done* of *total* done", and the percentage.
- **View on Board**: opens the Board filtered to this label.

When the project has no labels, the page reads **No Labels Yet** with the line "Labels sort work across modules, like Bug, Design, or Docs."

The Labels page has no edit buttons. Admins create, rename, recolor, and delete labels in **Project Settings…**, described in [Look, themes, and project settings](08-look-and-themes.md#project-settings).

## Archived Items page

![Archived Items page: a list of archived work items, each with its ID, title, when it was archived, and Restore and Delete buttons](img/page-archived.webp)

Archiving hides a work item from the board, the list, search, My work, Team, and the Overview numbers. The item, its notes, and its history are kept, and anyone can restore it.

### Opening it

- Open the project menu (**…** next to the project name in the sidebar) and choose **Archived Items**. This is available to everyone.
- Press <kbd>G</kbd> then <kbd>A</kbd>.
- Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and choose **Archived Items in** *project*.
- Go to the address ending in `#KEY/archived`.

The page title reads **Archived in** *project name*. While the list loads, the page shows **Loading…**.

### The list

- Each row shows the item's ID, its title, and when it was archived: **just now**, **12 min ago**, **3 h ago**, **2 d ago**, or a date (`YYYY-MM-DD`) after a week.
- The most recently archived items come first.
- Under the list: "Agents archive instead of deleting, so nothing is lost by accident."
- With nothing archived, the page reads **Nothing Archived** with the line "Archive a work item from its menu. It waits here until you restore it."

### Restore an item (everyone)

Click **Restore**. The row leaves the list at once, and the item goes back to the lane it was in. If the server refuses, a message says why and the row comes back. Its History records the restore, with your name.

Archiving also removes the item's pin from the sidebar. Restoring doesn't put the pin back. An admin can pin it again.

### Delete an item for good (admins)

1. Click **Delete…** on the row.
2. The dialog asks **Delete "*title*"?** and says **You can't undo this.**
3. Click **Delete Task** to confirm, or **Cancel**. Focus starts on **Cancel**.

Deleting removes the item from the board for good. Only an older backup still has it (see the [Admin guide](10-admin-guide.md#backups)). Members don't see **Delete…**. To archive an item in the first place, see [Work items](05-work-items.md).

## On a phone or narrow window

- At 900 px wide or less, the sidebar sits above the page and the tab buttons get taller, so they are easier to tap.
- At 699 px or less, the number tiles on Overview go two per row, and the cards on Overview, Modules, and Labels stack in one column.
