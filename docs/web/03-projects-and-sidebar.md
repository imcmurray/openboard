# Projects and the sidebar

Work is organized in projects. Each project has a short key (such as `OB`) that starts the ID of every item in it (`OB-12`), its own lanes, labels and modules, and its own color theme. Every project is visible to everyone on the team.

The sidebar shows one project at a time, like a "space": its name, tabs, pinned items, modules and labels. The space bar at the bottom of the sidebar switches between projects.

## The sidebar at a glance

From top to bottom:

| Part | What it does |
|---|---|
| **OpenBoard** | The app name. |
| **Home**, **My work**, **Team** | Pages that look across all projects. See [Home, My work and Team](02-home-my-work-team.md). |
| Space header | The current project's icon and name, and the **Project options** button (**…**). |
| Project tabs | **Overview**, **Board**, **Modules**, **Labels**. |
| **Pinned** | Items pinned to this project. Shown only when there are any. |
| **Modules** | This project's modules, with open-item counts. Shown only when the project has modules. |
| **Labels** | This project's labels, with their colors and open-item counts. Shown only when the project has labels. |
| Footer | Your name and role (**Ian · admin**), and the **Appearance** button. See [Look and themes](08-look-and-themes.md). |
| Space bar | **All projects**, one icon per project, and **New project** (admins only). |

The sidebar is tinted with the current project's theme colors. Switching projects blends to the next project's tint. The theme is set by an admin and is the same for everyone. See [Look and themes](08-look-and-themes.md).

![Another project's space in dark mode, with its own theme colors in the sidebar](img/space-jp-dark.webp)

## The space header

The header shows the project's icon (in the project's color) and its name. A long name is cut off; point at it to see it all. When the project has a lead, **Lead:** and their name show under it. See [Organization](02-home-my-work-team.md#organization-admins).

### The Project options menu

Open it with the **…** button (**Project options**) at the right of the header, or right-click anywhere on the header.

![The Project options menu, open on OpenBoard App: Rename…, New Module…, Project Settings…, Edit Theme…, Export Project and Archived Items](img/project-menu.webp)

| Item | Who sees it | What it does |
|---|---|---|
| **Rename…** | Admins | Turns the project name into a field. See [Renaming a project](#renaming-a-project-admins). |
| **New Module…** | Admins | Opens the new module form. See [Project pages](06-project-pages.md). |
| **Project Settings…** | Admins | Name, key, description, people and labels. See [Look and themes](08-look-and-themes.md). |
| **Edit Theme…** | Admins | The project's colors, mode, intensity and grain. See [Look and themes](08-look-and-themes.md). |
| **Export Project** | Everyone | Downloads the project as a JSON file named after its key, such as `OB.json`. |
| **Archived Items** | Everyone | Opens the project's Archived Items page. See [Project pages](06-project-pages.md). |

Members see only **Export Project** and **Archived Items**.

The menu works with the keyboard: **↑** and **↓** move between items, **Enter** or **Space** chooses, and **Esc** or **Tab** closes it and puts focus back on the **…** button.

**Export Project** saves one file with the project and its lanes, labels, modules, pins, work items (archived ones included) and their History. If the browser can't save the file, a message says **Couldn't download OB.json**. An export is a copy for safekeeping or for moving a project. Importing a file is done by an admin outside the web app (see the [Admin guide](10-admin-guide.md)).

### Renaming a project (admins)

1. Choose **Rename…** from the Project options menu (or run **Rename OpenBoard App** from the Ctrl K palette while on the project).
2. The name becomes a field with the current name selected. Type the new name.
3. Press **Enter** to save. **Esc**, or clicking elsewhere, leaves the name as it was.

A blank name, or the same name, changes nothing. Renaming doesn't change the project key or any item IDs. To change the key, use **Project Settings…**.

## Project tabs

Under the header, four tabs open the project's pages:

| Tab | Shows | Address | Key |
|---|---|---|---|
| **Overview** | Numbers, progress, due soon, recently completed | `#OB/overview` | **1** |
| **Board** | The lanes and cards, or the List | `#OB` | **2** |
| **Modules** | Module cards with progress | `#OB/modules` | **3** |
| **Labels** | Label cards with progress | `#OB/labels` | **4** |

The **Archived Items** page (`#OB/archived`, **G** then **A**) isn't a tab. Open it from the Project options menu.

The number keys work on any project page when you aren't typing in a field. With focus on the tabs, the arrow keys move to the previous or next tab (wrapping around), **Home** goes to the first and **End** to the last. Only the selected tab is a stop for the **Tab** key.

Clicking a tab while you're on Home, My work or Team opens that tab of the project the sidebar shows. See [Board and List](04-board-and-list.md) and [Project pages](06-project-pages.md) for what each page holds.

## Pinned items

The **Pinned** section lists items pinned to the current project, in the order the team arranged them. Pins are shared: everyone sees the same pins.

- A pinned **work item** shows its ID and title. Click it to open it in the task panel.
- A pinned **module** shows the module icon and name. Click it to narrow the board to that module (see [Module and label rows](#module-and-label-rows)).
- Focus a pin and press **Enter** or **Space** to do the same.

The section shows only pins whose item is loaded on the board. A pinned item that's archived disappears from the section until it's restored, and then it comes back in the same place. Pins of cycles, a feature of the desktop apps, aren't shown.

### Managing pins (admins)

| To | Do this |
|---|---|
| Pin a work item | Right-click its card and choose **Pin to Sidebar**, or open it and run **Pin OB-12** from the Ctrl K palette. |
| Unpin a work item | Right-click its card and choose **Unpin from Sidebar**, run **Unpin OB-12** from the palette, or use the pin's own menu (below). |
| Unpin anything pinned | Right-click the pin in the sidebar (or focus it and press **Shift+F10** or the Menu key), then choose **Unpin from Sidebar**. |
| Reorder pins | Drag a pin up or down. A line shows where it will land. Drop below the last pin to move it to the end. |

The web app can't pin a module. Module pins made in the desktop app show and work here, and admins can unpin and reorder them. Members can open pins, but they can't pin, unpin or reorder them: right-clicking a pin shows the browser's usual menu.

## Module and label rows

The **Modules** and **Labels** sections list every module and label in the current project. Each row shows the name (labels with their color dot) and the number of open items (any lane except Done) that have it.

Click a row to narrow the Board and List to items with that module or label:

- The page switches to the project's **Board** tab if you were elsewhere.
- The row is highlighted, and the page header shows a chip, **Module: Board** or **Label: Bug**, with a **×** to clear it (**Clear module filter** / **Clear label filter**).
- Click the highlighted row again to clear it.
- Only one module or label at a time: clicking another row replaces it.
- It combines with the text **Filter**, **Mine** and the **Filters** menu. All must match. It also counts toward the number on the **Filters** button, and **Clear all** removes it with the other filters.
- The same choice is the **Module** section of the **Filters** menu. See [Board and List](04-board-and-list.md).
- It's kept per project in this browser tab: switch to another project and back, and it's still on. It goes away when you close the tab, or when the module or label is deleted.

Overview, the Modules page and the Labels page have **View on Board** buttons and progress rows that do the same thing.

## Folding sections

Click a section title (**Pinned**, **Modules**, **Labels**) to fold it away, and again to open it. The chevron shows which way it is. Your browser remembers which sections you folded, for every project, until you open them again.

## The space bar

The bar at the bottom of the sidebar holds, from left to right:

1. **All projects** (≡): opens a list of every project.
2. One icon per project, in the team's project order. The current project's icon is highlighted. A project without an icon shows a dot in its color. Point at an icon to see the project's name and key, for example *OpenBoard App (OB)*. When there are more icons than fit, the bar scrolls sideways and keeps the current project in view.
3. **New project** (+): admins only.

Click an icon, or focus it and press **Enter** or **Space**, to switch to that project.

### Reordering projects (admins)

Drag a project icon left or right along the space bar and drop it. A marker shows where it will land; drop past the last icon to move it to the end. The order is saved on the server and changes for everyone: the space bar, the All projects list, Home's project tiles, and the next/previous order for switching.

## All projects

![The All projects list open above the space bar, with each project's icon, name and key](img/all-projects.webp)

The **All projects** list shows every project with its icon, name and key. The current one is highlighted.

To open it:

- Click **All projects** (≡) at the left of the space bar. Click it again to close.
- Press **P** (when you aren't typing). If the sidebar is hidden, this shows it first.
- Run **All Projects…** from the Ctrl K palette.

In the list:

- Click a project, or move with **↑** and **↓** and press **Enter**, to switch to it.
- **Esc** closes the list and puts focus back on the **All projects** button.
- Clicking anywhere outside the list, or resizing the window, closes it.

## Switching projects

| Method | Notes |
|---|---|
| Click a project icon in the space bar | |
| **All projects** list, or **P** | |
| **Alt+Shift+←** / **Alt+Shift+→** | Previous or next project in space bar order. Wraps from the last to the first. |
| Two-finger horizontal swipe on a trackpad, over the sidebar | One project per swipe. A swipe that would scroll the page to the right goes to the next project; the other way goes to the previous one. Wraps around. |
| Ctrl K palette: **Switch to Personal Website** | Lists every project except the one shown. |
| Click a project tile on Home | Opens that project's Board. |

When you switch:

- The project opens on the same tab you were on (Overview, Board, Modules or Labels). From Archived Items it opens the Board.
- On a project page, the new project slides in from the side it sits on in the space bar. The slide is skipped if your system asks for reduced motion.
- The board shows at once. After the first board loads, the page fetches the other projects' boards in the background and keeps them, so switching draws from that copy and then brings it up to date. When anyone changes anything, the kept copies are dropped and fetched again, so a switch never shows stale cards for long.
- If a board isn't ready yet, the page is blank under its header until it is. When that takes more than a moment, a **Loading** *project***…** card shows in the middle. The previous project's lanes never show under the new name.
- The text **Filter** is cleared. That project's **Filters** and module or label filter come back as you last left them in this tab. **Mine** and the Board/List choice stay as they are.
- Any open menu, dialog or name field closes, and an open work item closes.

Notes on the keyboard and swipe methods:

- They need at least two projects.
- **Alt+Shift+arrow** does nothing while you're typing in a field, while the Ctrl K palette is open, or while a dialog is open. It closes an open menu or the All projects list first.
- The swipe works only over the sidebar, not over the space bar's icons or the All projects list (those scroll by themselves). A sideways movement of 60 px counts as a swipe; a pause of a quarter second ends one swipe and starts the next. Touch screens don't swipe projects: tap an icon instead.
- From Home, My work or Team, these methods open the project next to the one the sidebar shows.

If an address names a project key that doesn't exist (for example a bookmark to a project whose key an admin changed), a message says **No project has the key …**. On opening the page, the first project opens and the address changes to it. With the page already open, you stay where you were and the address goes back to that page.

## Creating a project (admins)

1. Click **New project** (+) at the right end of the space bar. You can also run **New Project…** from the Ctrl K palette, or click **New Project** on Home when there are no projects.
2. A **Project name** field opens just above the space bar. Type the name.
3. Press **Enter**. **Esc**, or clicking elsewhere, cancels.

A blank name creates nothing. The new project:

- Gets a key made from its name: the first letter of each word (up to five), or the first three letters of a one-word name, in capitals. *Help Desk Tickets* becomes `HDT`, *Network* becomes `NET`. If the name doesn't start with a letter, the key is `PRJ`. If the key is taken, a number is added (`NET2`).
- Gets four lanes: **Backlog**, **To Do**, **In Progress** and **Done**.
- Gets a color, taken in turn from the app's palette, and no icon.
- Goes at the end of the project order.
- Opens right away, on the tab you were on (Board if you were on Archived Items).

To change the key, color, icon or labels afterwards, use **Project Settings…** and **Edit Theme…** (see [Look and themes](08-look-and-themes.md)). Changing the key renumbers the IDs of all the project's items (`OB-12` becomes `NEW-12`).

Projects can't be deleted or archived from the web app.

## Hiding the sidebar

To give the page the full width, hide the sidebar:

- Press **\\** (backslash) when you aren't typing, or
- Run **Hide Sidebar** from the Ctrl K palette.

![The board with the sidebar hidden and the Show sidebar button at the left of the page header](img/sidebar-hidden.webp)

To bring it back:

- Click **Show sidebar** (≡) at the left of the page header,
- Press **\\** again, or
- Run **Show Sidebar** from the palette.

Your browser remembers the choice, so the sidebar stays hidden next time you open the board in this browser. Hiding it closes the All projects list.

Some actions show the sidebar again by themselves, because they need it: **P** and **All Projects…**, **New Project…**, the palette's **Rename** project command, and Home's **New Project** button.

On a narrow screen (900 px or less), hiding the sidebar removes the strip at the top, so the page takes the whole screen; the **Show sidebar** button is larger for touch.

## On narrow screens

At 900 px wide or less, the sidebar becomes a strip across the top of the screen:

- It takes at most 45% of the screen height and scrolls inside itself.
- **Home**, **My work** and **Team** sit side by side.
- The space bar sticks to the bottom of the strip. A fade above it means there's more of the sidebar to scroll.
- Rows, buttons and tabs get larger touch targets.

See [Getting started](01-getting-started.md#browsers-and-phones).

## Related pages

- [Board and List](04-board-and-list.md)
- [Project pages](06-project-pages.md)
- [Look and themes](08-look-and-themes.md)
- [Search, commands and shortcuts](07-search-commands-shortcuts.md)
- [Roles and permissions](09-roles-and-permissions.md)
