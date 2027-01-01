# Search, commands, and keyboard shortcuts

You can do most things in OpenBoard without the mouse. The **Ctrl K palette** searches work items in every project and runs commands. Single keys and short sequences such as <kbd>G</kbd> then <kbd>M</kbd> jump between pages and act on the open work item.

On a Mac, <kbd>Cmd</kbd> works wherever this page says <kbd>Ctrl</kbd>.

Commands in the palette, single-key shortcuts and the **?** list come with **power tools**: turn them on in the Appearance menu (**Power Tools**; on for admins). Without them, <kbd>Ctrl</kbd>+<kbd>K</kbd> finds work items and <kbd>Esc</kbd> closes what's open. See [Roles and permissions](09-roles-and-permissions.md#power-tools).

## The Ctrl K palette

### Opening and closing it

| To | Do this |
| --- | --- |
| Open the palette | Press <kbd>Ctrl</kbd>+<kbd>K</kbd>, press <kbd>/</kbd>, or click **Search** (with the **Ctrl K** hint) at the right of the page header. |
| Close it | Press <kbd>Esc</kbd>, or click anywhere outside it. Running a command or opening a work item also closes it. |

<kbd>Ctrl</kbd>+<kbd>K</kbd> works everywhere, even while you're typing in a field, except while a dialog is open: close the dialog first. <kbd>/</kbd> works only when you aren't typing (see [When shortcuts work](#when-shortcuts-work)). Opening the palette closes any open menu and the All projects list. While the palette is open, the rest of the page can't be clicked or reached with <kbd>Tab</kbd>.

The search field reads **Search work items or type a command**.

### What it lists

![The Ctrl K palette with nothing typed: the Commands list, each with its shortcut key on the right](img/palette-commands.webp)

The palette has two groups, commands first:

- **Commands.** With nothing typed, every command that fits the current page and your role is listed. As you type, only matching commands remain, and at most 8 are shown.
- **Work items.** Shown once you type something. Up to 20 items from every project, best match first. Each row shows the item's ID (such as **OB-8**) and its title.

When neither group has a match, the palette says **No commands or work items match**.

![The palette with "drag" typed: matching work items from the board, each with its ID and title](img/palette-search.webp)

### Choosing a result

| Key or action | What it does |
| --- | --- |
| <kbd>↓</kbd> / <kbd>↑</kbd> | Moves the highlight down or up. It wraps from the last row to the first and back. |
| Move the mouse over a row | Highlights it. |
| <kbd>Enter</kbd> | Runs the highlighted command, or opens the highlighted work item. The first row is highlighted when you start typing. |
| Click a row | Runs or opens it. |

Opening a work item switches to that item's project, keeping your current tab (Board instead of Archived Items), and opens the item in the task panel.

### How work item search matches

The server searches every project that isn't archived:

- Matching ignores upper and lower case. A word matches if it appears anywhere in a field, so `drag` finds "Dragging".
- **Every word you type must match.** A word can match the item's ID, title, any of its device names, label names, module name, or notes. A word can also match the project's name or key, but at least one word has to match the item itself. For example, `ob drag` finds items in project OB that mention "drag".
- Results are ranked: an exact ID (`ob-12`) first, then an ID prefix that includes the dash (`ob-1`), then an exact device name (`acme-lt-042`), words at the start of the title, the start of a device name (`acme-lt`), words inside the title, labels and other parts of a device name, the module, and finally notes. Items that aren't Done rank a little higher than Done ones. Ties go to the newest item.
- **Archived items aren't searched.** Neither are items in archived projects. Use the project's [Archived Items page](06-project-pages.md#archived-items-page) to find an archived item.

The search runs again on every keystroke. Only the answer to the latest text is shown.

### How commands match

Each word you type must be the start of a word in the command's name or its hidden keywords. For example:

- `dark` finds **Theme: Dark**.
- `set high` finds **Set OB-8 Priority to High**.
- `export` finds **Export** *project*.
- A project's name finds that project's page commands, such as **Go to Labels**.

### Every command

Commands appear in the order below. Each one shows only when its condition is met. Where a command has a shortcut, the palette shows the key on the right.

#### General

| Command | Shortcut | Shown when |
| --- | --- | --- |
| **New Work Item…** | <kbd>N</kbd> | There is at least one project. |
| **New Project…** | | You are an admin. Shows the sidebar if it was hidden and opens the new project name field at its bottom. |
| **Go to Home** | <kbd>G</kbd> <kbd>H</kbd> | Always. |
| **Go to My work** | <kbd>G</kbd> <kbd>M</kbd> | Always. |
| **Go to Team** | <kbd>G</kbd> <kbd>T</kbd> | Always. |
| **Go to Organization** | | Admins. |
| **All Projects…** | <kbd>P</kbd> | Always. Shows the sidebar if it was hidden and opens the All projects list. |

#### On a project page (any tab, including Archived Items)

| Command | Shortcut | Shown when |
| --- | --- | --- |
| **Go to Overview** | <kbd>1</kbd> | Always on a project page. |
| **Go to Board** | <kbd>2</kbd> | Always on a project page. |
| **Go to Modules** | <kbd>3</kbd> | Always on a project page. |
| **Go to Labels** | <kbd>4</kbd> | Always on a project page. |
| **Archived Items in** *project* | <kbd>G</kbd> <kbd>A</kbd> | Always on a project page. |
| **Show as Board** | | Always on a project page. Switches the Board tab to the board layout, and opens the Board tab if you're on another one. |
| **Show as List** | | The same, for the list layout. |
| **Project Settings for** *project***…** | | You are an admin. |
| **Edit Theme of** *project***…** | | You are an admin. |
| **Rename** *project* | | You are an admin. Shows the sidebar if hidden and opens the project's name field. |
| **New Module in** *project***…** | | You are an admin. |
| **Export** *project* | | Everyone. Downloads the project as `KEY.json`, like **Export Project** in the project menu. |

#### Switching projects

| Command | Shown when |
| --- | --- |
| **Switch to** *project* | One for each project other than the one on screen. On Home, My work, and Team, every project is listed. |

#### On the open work item

These appear while a work item is open in the task panel. *ID* stands for the item's ID, such as OB-8.

| Command | Shortcut | Shown when |
| --- | --- | --- |
| **Mark** *ID* **as Done** | <kbd>Ctrl</kbd>+<kbd>Enter</kbd> | The item isn't Done and the project has a Done lane. It moves to the top of the first Done lane. |
| **Move** *ID* **to Next Lane** | <kbd>]</kbd> | There is a lane after the item's lane. |
| **Move** *ID* **to Previous Lane** | <kbd>[</kbd> | There is a lane before the item's lane. |
| **Move** *ID* **to** *lane* | | One for each other lane in the project, by name. |
| **Set** *ID* **Priority to** *None, Low, Medium, High, Urgent* | | One for each priority except the current one. |
| **Assign** *ID* **to** *name* | | One for each person on the team except the current assignee. |
| **Unassign** *ID* | | The item has an assignee. |
| **Rename** *ID* | <kbd>R</kbd> | Always. Puts the cursor in the panel's Title with the text selected. |
| **Copy** *ID* | | Always. Copies the ID to the clipboard. |
| **Archive** *ID* | | Always. Closes the panel. |
| **Pin** *ID* / **Unpin** *ID* | | You are an admin. Pins or unpins it in the sidebar. |
| **Delete** *ID***…** | | You are an admin. Asks for confirmation first. |
| **New Item in** *project* **Linked to** *ID*… | | One per project. Matches "hand off" and "follow up" too. See [Hand-offs and linked items](05-work-items.md#hand-offs-and-linked-items). |
| **Move** *ID* **to Project** *project* | | You are an admin. One per other project. See [Move to another project](05-work-items.md#move-to-another-project). |

Lane order is board order: Backlog first, then the board lanes from left to right. The Backlog lane counts even when **Display** hides it. Moving with a command or shortcut puts the item at the top of the new lane. Lane commands appear once the item's project has loaded.

![The palette with OB-8 open in the panel: commands to mark it Done, move it between lanes, set its priority, and assign it](img/palette-item-commands.webp)

#### Sort

These follow the open item's commands, on a project page, in a view that has [Sort](04-board-and-list.md#sort).

| Command | Shown when |
| --- | --- |
| **Sort: Manual order**, **Sort: Priority high to low**, **Sort: Priority low to high**, **Sort: Due date**, **Sort: Newest first**, **Sort: Oldest first**, **Sort: Recently updated** | One for each sort except the one in use. It sets the sort and opens the Board tab if you're on another one. Matches "order", "arrange" and "cards" too. |

#### Look and help

| Command | Shortcut | Shown when |
| --- | --- | --- |
| **Use Glass** / **Use Solid** | | The one you aren't using. |
| **Theme: System**, **Theme: Light**, **Theme: Dark** | | The two you aren't using. |
| **Hide Sidebar** / **Show Sidebar** | <kbd>\\</kbd> | Always. The name depends on whether the sidebar is showing. |
| **Keyboard Shortcuts** | <kbd>?</kbd> | Always. |

These are the same choices as the **Appearance** menu in the sidebar footer. See [Look, themes, and project settings](08-look-and-themes.md).

If a command fails, for example because someone else changed the item a moment earlier, the server's message appears at the bottom of the page for about 6 seconds. **Copy** shows **Copied OB-8**, or **Couldn't copy OB-8** when the browser blocks the clipboard.

## Keyboard shortcuts

Press <kbd>?</kbd>, or choose **Keyboard Shortcuts** in the palette, to see the list in the app. Close it with **Close**, <kbd>Esc</kbd>, or a click outside it.

![The Keyboard Shortcuts dialog, grouped into General, Go to, and Work item](img/shortcuts.webp)

### General

| Keys | Does |
| --- | --- |
| <kbd>N</kbd> | Opens the **New Work Item** form. Needs at least one project. If the form is already open, it keeps what you typed. |
| <kbd>/</kbd> | Opens the palette (Search). |
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | Opens the palette (Search). |
| <kbd>P</kbd> | Opens the **All projects** list, showing the sidebar first if it's hidden. Needs at least one project. |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>←</kbd> | Previous project. |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>→</kbd> | Next project. |
| <kbd>\\</kbd> | Hides or shows the sidebar. |
| <kbd>?</kbd> | Shows the Keyboard Shortcuts dialog. |

### Go to

| Keys | Does |
| --- | --- |
| <kbd>G</kbd> then <kbd>H</kbd> | Home |
| <kbd>G</kbd> then <kbd>M</kbd> | My work |
| <kbd>G</kbd> then <kbd>T</kbd> | Team |
| <kbd>G</kbd> then <kbd>A</kbd> | Archived Items of the current project (the one the sidebar shows) |
| <kbd>1</kbd> | Overview (on a project page) |
| <kbd>2</kbd> | Board (on a project page) |
| <kbd>3</kbd> | Modules (on a project page) |
| <kbd>4</kbd> | Labels (on a project page) |

### Work item

These act on the item open in the task panel. They do nothing when no item is open.

| Keys | Does |
| --- | --- |
| <kbd>]</kbd> | Moves it to the next lane. Nothing happens in the last lane. |
| <kbd>[</kbd> | Moves it to the previous lane. Nothing happens in the first lane. |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> | Marks it Done: moves it to the top of the first Done lane. Nothing happens if it's already Done. |
| <kbd>R</kbd> | Rename: switches the panel to Details if needed, then selects the Title text. |
| <kbd>Esc</kbd> | Closes the panel. |

### "G" sequences

Press <kbd>G</kbd>, let go, then press the second key within 1.5 seconds. Any other key cancels the sequence, but <kbd>Shift</kbd>, <kbd>Ctrl</kbd>, <kbd>Alt</kbd>, and other modifier keys alone don't. <kbd>G</kbd> then <kbd>A</kbd> needs a current project.

### Switching projects with Alt+Shift and arrows

- <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>→</kbd> goes to the next project in the order of the space bar at the bottom of the sidebar, and <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>←</kbd> to the previous one. It wraps from the last project to the first.
- It opens the project page even from Home, My work, or Team, starting from the project the sidebar shows.
- With only one project it does nothing.
- It doesn't work while you're typing in a field, or while the palette or a dialog is open. An open menu or All projects list closes first.
- A two-finger sideways swipe over the sidebar does the same on a trackpad. See [Projects and the sidebar](03-projects-and-sidebar.md).

### When shortcuts work

Single keys, <kbd>G</kbd> sequences, and <kbd>Ctrl</kbd>+<kbd>Enter</kbd> do nothing:

- While you're typing in a text box, text area, or drop-down. That way <kbd>N</kbd> or <kbd>R</kbd> types a letter instead.
- While a menu, a dialog (including the New Work Item form), the palette, or the All projects list is open.
- While the name field of a project (new or renamed) or of a lane is open.
- Before the page has finished loading who you are.

There are two exceptions:

- <kbd>Ctrl</kbd>+<kbd>Enter</kbd> also works from the task panel's own fields, so you can mark an item Done while editing it.
- <kbd>Ctrl</kbd>+<kbd>K</kbd> always works.

Single-key shortcuts don't fire when <kbd>Ctrl</kbd>, <kbd>Cmd</kbd>, or <kbd>Alt</kbd> is held, so browser shortcuts such as <kbd>Ctrl</kbd>+<kbd>N</kbd> keep working. <kbd>Shift</kbd> is allowed, so <kbd>?</kbd> works, and letters work in either case.

The New Work Item form has its own keys: <kbd>Enter</kbd> in the title creates the item, and <kbd>Ctrl</kbd>+<kbd>Enter</kbd> creates it from any field. See [Work items](05-work-items.md).

### What Esc does

<kbd>Esc</kbd> closes one thing per press, checking in this order:

1. An open menu (lane, card, project, pinned item, Appearance, Filters, Sort, or Display). Focus goes back to the button, card, or row that opened it.
2. The **All projects** list. Focus goes back to its button.
3. An open dialog, without saving. In the theme editor, the project's saved look comes back.
4. The palette.
5. The task panel.

A name field (lane, project, new project, or new lane) handles <kbd>Esc</kbd> itself. It closes the field without saving and leaves everything else open.

<kbd>Esc</kbd> with the cursor in a field of the task panel only leaves that field, and the panel stays open. In the **Title** field it also puts back the saved title, so a half-typed title is dropped; press <kbd>Enter</kbd> to keep it. In the notes editor your draft stays. Press <kbd>Esc</kbd> again, with the cursor outside any field, to close the panel. The same goes for a lane's quick-add field: <kbd>Esc</kbd> closes the field and leaves the panel open.

## On a phone

A phone has no keyboard shortcuts unless a keyboard is attached. Use the **Search** button in the page header for the palette. Every command is also a button or a menu item somewhere on the page.
