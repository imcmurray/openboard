# Board and List

The **Board** tab of a project shows its work items as cards in lanes. The same items can also be shown as a **List**, grouped by lane. This page covers both views, the lanes, the cards, and the header tools that narrow what you see.

To open the Board tab, pick a project in the sidebar and choose **Board** under its name, press `2` on a project page, or go to the address `#KEY` (for example `https://openboard.example/u/<your-token>/#OB`). See [Projects and the sidebar](03-projects-and-sidebar.md) and [Project pages](06-project-pages.md) for the other tabs.

![The OpenBoard App board in the light look: Backlog, To Do, In Progress and Review lanes of cards, with the Filter box, Mine, Filters, Display, Board/List, New Work Item and Search in the header](img/board-light.webp)

## The header tools

These controls show in the page header only while the Board tab is open:

| Control | What it does |
|---|---|
| **Filter** box | Shows only items whose ID or title contains every word you type. See [Text filter](#text-filter). |
| **Mine** | Shows only items assigned to you. Highlighted while on. |
| **Filters** | Opens the Filters menu (type, priority, labels, module, device type). A number badge shows how many filters are on. |
| **Sort** | Orders the cards in every lane and in the List. See [Sort](#sort). |
| **Display** | Opens the Display menu (what cards show, Backlog lane, density, how far back Done lanes go). |
| **Board** / **List** | Switches between the two views. |

**New Work Item** and **Search** (`Ctrl K`) are in the header on every page. See [Work items](05-work-items.md) and [Search, commands and shortcuts](07-search-commands-shortcuts.md).

On a phone-sized screen (600 px wide or less) the **New Work Item** button shows only its **+** icon.

## Lanes

Every project has one **Backlog** lane and any number of board lanes. The Backlog always comes first. Each board lane *counts as* one of three statuses: **To Do**, **In Progress**, or **Done**. A work item's status is always the status of the lane it sits in, so moving an item to another lane changes its status.

A lane can have any name. For example, the sample project has a **Review** lane that counts as In Progress.

### The lane header

Each lane header shows, from left to right:

- The status icon: a dashed circle for Backlog, an empty circle for To Do, a half-filled circle for In Progress, and a filled circle with a check for Done.
- The lane name.
- The number of cards in the lane, after the filters are applied.
- **+** (button name **Add a task to** *lane name*): opens the quick-add field at the top of the lane. Everyone sees it.
- **…** (**Lane options**): opens the lane menu. Only admins see it.

Admins can also right-click the lane header to open the same menu. For members, right-clicking the header shows the browser's own menu.

![A member's view of the board in the dark look: lane headers have the + button but no … lane options button](img/member-board-dark.webp)

### The lane menu (admins)

![The Lane options menu for the To Do lane: Rename…, Counts As with To Do, In Progress and Done, Move Left, Move Right, and Delete Lane…](img/lane-menu.webp)

| Item | What it does |
|---|---|
| **Rename…** | Turns the lane name into a text field with the name selected. Press `Enter` to save. `Escape`, or clicking away, cancels. A blank name, or the same name, saves nothing. |
| **Counts As** | Choose **To Do**, **In Progress**, or **Done**. The current choice is checked. The note under it reads: "Tasks in this lane count as this status in progress, Home, and completion dates." Not shown for the Backlog. |
| **Move Left** / **Move Right** | Moves the lane one place among the board lanes. Dimmed at either end. The Backlog never moves, so both are always dimmed on it. |
| **Delete Lane…** | Opens a confirmation. Not shown for the Backlog. |

What changing **Counts As** does:

- Every item in the lane takes the new status at once.
- Items that become Done get today's completion time. Items that stop being Done lose their completion time.
- Items that become Done also end any agent claim on them. See [Agent claims](05-work-items.md#agent-claims).
- The change is not written to each item's History.

The menu keyboard: `↑` and `↓` move through the items, `Home` and `End` jump to the first and last, `→` opens a submenu and `←` goes back, `Enter` or `Space` chooses, and `Escape` or `Tab` closes the menu. A menu also closes when you click outside it or resize the window.

### Deleting a lane (admins)

**Delete Lane…** opens a dialog titled, for example, **Delete the “Review” lane?** with one field:

- **Move its tasks to**: every other lane of the project, Backlog first. It starts on the board lane to the left of the one you delete. If there is none, it starts on the lane to the right. If there are no other board lanes, it starts on the Backlog.

Choose **Delete Lane** to confirm, or **Cancel**. The lane's items go to the end of the lane you chose and take its status. Each moved item's History gets a **Status** entry, for example "Status: Review → In Progress". The Backlog can't be deleted.

### Adding a lane (admins)

Admins see a round **+** button (**Add lane**) after the last lane.

1. Choose **Add lane**. A **Lane name** field opens.
2. Type the name and press `Enter`.

`Escape`, or clicking away, cancels. The new lane counts as **To Do**. It goes in front of the first Done lane, so Done lanes stay at the end. Use the lane menu to rename it, change what it counts as, or move it.

## Quick add

Use quick add to create an item from just a title.

1. Choose the lane header's **+** to add at the top of the lane, or **+ Add item** at the bottom of the lane to add at the bottom.
2. Type the title (the field says "Title, then Enter") and press `Enter`.

The item is created in that lane, and the field stays open and empty so you can type the next one. While a [sort](#sort) is on, the new card appears in its sorted place, which may not be where you added it. Press `Enter` on an empty field, press `Escape`, or click away to close it. A lane has only one quick-add field open at a time.

A quick-added item has type **Task**, no priority, no labels, no module, nobody assigned, and the lane's status. To set more fields as you create an item, use the [New Work Item form](05-work-items.md#the-new-work-item-form).

Members and admins can both quick add.


## Cards

A card shows one work item. Click it, or focus it and press `Enter`, to open the item in the task panel. See [The task panel](05-work-items.md#the-task-panel).

### What a card shows

**Top row, left:**

- The **type icon** (Task, Bug, Feature, or Improvement). Hover it to see the type's name.
- The **ID**, such as `OB-12`: the project key, a dash, and the item's number. IDs never change.

**Top row, right:**

- The **priority icon**: three bars, with one, two, or three filled for Low, Medium, and High. No priority shows three empty bars. Urgent shows a red square with "!". On a Done item the icon is drawn in gray; its priority and tooltip stay the same.
- The **assignee**: a circle with the person's initials (the first letters of the first and last words of their name). Hover it to see the full name. Nothing shows when nobody is assigned.

**Middle:** the title.

**Chips row**, in this order:

| Chip | When it shows |
|---|---|
| Module | The item is in a module. Shows a four-squares icon and the module name. |
| Labels | One colored chip per label. Three or more labels collapse into one chip, such as **3 labels**. Hover it to see the names. |
| Blocked | An open item [blocks](05-work-items.md#links) it. Orange, until every item blocking it is Done or archived. |
| Due date | The item has a due date. **Due 2026-12-20** normally. **Due today** on the day it's due. **Overdue 2026-12-10**, in red, when the date has passed. Under the [Due date sort](#sort), an item that isn't Done and is due within 7 days shows **Due 2026-12-20** in orange; hover it for "Due within 7 days". |
| Stale | The item is In Progress and nothing has changed on it for 5 days or more. Shows **stale 6 d**. Hover it for "No change for 6 days". |
| Agent | An AI agent holds the item. Shows the agent name and its session, such as **claude · working** or **claude · blocked**. See [Agent claims](05-work-items.md#agent-claims). |

When the cues apply:

- **Overdue** and **Due today** apply to items that are not Done, Backlog included. On a Done item the due date shows plain. "Today" is your browser's local date.
- **Stale** counts from the item's latest History entry, or from when it was created. Reordering an item within its lane doesn't count as a change. The stale chip appears a moment after the board loads, once the change times arrive.

You can hide the ID, priority, due date, labels, module, and assignee with the [Display menu](#display-menu). The blocked, stale and agent chips always show.

### New items

An item someone else added to the project in the last 24 hours has a soft accent-colored glow around its border. That includes items an admin moved in from another project. The glow is full for the first hour, then fades evenly until it's gone at 24 hours. Hover the card for "New · 2 h ago, from Sam Lee". Items you added yourself don't glow.

An item someone else assigned to you in the last 24 hours glows the same way, whoever added it and however old it is: hover for "Assigned to you · 2 h ago, by Sam Lee". Assigning an item to yourself doesn't make it glow.

The glow shows on board cards, List rows, and the rows on Home, My work and Team. It looks different from a selected card, which has a crisp accent ring. To turn it off for your browser, clear **Highlight new items** in the [Display menu](#display-menu).

### Dragging cards

Drag a card to move it to another lane or to another place in its lane.

- As you drag, a dashed gap opens where the card will land. Over the top half of a card, the gap opens above it. Over the bottom half, below it. Over the rest of a lane, at the end of the lane.
- When you let go, the card moves at once and glides into its place. The server then saves the move. If the move is refused, an error appears and the board puts the card back.
- Moving to another lane changes the item's status and adds a **Status** entry to its History, such as "Status: To Do → In Progress". Moving into a Done lane sets the completion time and ends any agent claim. Reordering within a lane adds no History entry.
- The board doesn't reload while you drag, so a teammate's change waits until you drop.
- With the system's reduced-motion setting on, cards move without gliding.

Members and admins can both drag cards. Cards move only between lanes of the same project.

While a [sort](#sort) is on, the sort decides where cards sit, so dragging works a little differently:

- No gap opens. The outline around a lane shows where the card will go.
- Dropping a card in another lane moves it there, and it shows at its sorted place. In the stored order it goes to the end of that lane, so it is last there when you return to Manual order. The other cards keep their order.
- With [rows](#rows), dropping a card in another row still sets the row's value.
- Dragging within a lane (and row) changes nothing. A short message says "Manual order is off" and names the sort, with a **Use manual order** button and a **×** (**Dismiss**). It goes away by itself after about 6 seconds.

If dragging isn't practical (for example on a touch screen or from the keyboard), change the lane with the card menu's **Status** submenu, the task panel's **Lane** field, or the `]` and `[` keys. See [Work items](05-work-items.md#moving-an-item-between-lanes).

### The card menu

Right-click a card, or focus it and press `Shift+F10` or the `ContextMenu` key, to open its menu. The same menu opens on rows in the List view.

![The card menu: Open, Pin to Sidebar, Status, Priority, Type, Labels, Assign to me, Assignee, Copy ID, Archive and Delete…](img/card-menu.webp)

| Item | Who sees it | What it does |
|---|---|---|
| **Open** | Everyone | Opens the item in the task panel. |
| **Pin to Sidebar** / **Unpin from Sidebar** | Admins | Pins the item to the project's sidebar for the whole team, or removes the pin. |
| **Status** ▸ | Everyone | Lists every lane, Backlog first, with its status icon. The current lane is checked. Choosing another lane moves the item to the top of that lane. |
| **Priority** ▸ | Everyone | **None**, **Low**, **Medium**, **High**, **Urgent**. |
| **Type** ▸ | Everyone | **Task**, **Bug**, **Feature**, **Improvement**. |
| **Labels** ▸ | Everyone, when the project has labels | A checkbox per label. Each choice adds or removes that label. |
| **Assign to me** | Everyone, unless the item is already yours | Assigns the item to you. |
| **Assignee** ▸ | Everyone | **Nobody**, then everyone on the team. If the item's assignee is no longer on the team, that name is listed too. |
| **Create Linked Item in** ▸ | Everyone | Lists every project. Opens New Work Item there, linked to this item: see [Hand-offs and linked items](05-work-items.md#hand-offs-and-linked-items). |
| **Move to Project** ▸ | Admins, when there is another project | Lists the other projects. Choosing one moves the item there: see [Move to another project](05-work-items.md#move-to-another-project). |
| **Copy ID** | Everyone | Copies the ID, such as `OB-12`. A message says "Copied OB-12". If the browser has no clipboard access, it says "Couldn't copy OB-12". Browsers allow copying only on pages served over HTTPS. |
| **Archive** | Everyone | Archives the item at once, with no confirmation. It leaves the board, and the panel closes if it showed that item. See [Archive, restore and delete](05-work-items.md#archive-restore-and-delete). |
| **Delete…** | Admins | Asks "Delete OB-12 for good? This can't be undone." Choose **Delete** to delete, or **Cancel**. |

The menu's title, for screen readers, is "Actions for OB-12". It uses the same keyboard as the lane menu. The menu doesn't open while a card is being dragged.

## List view

Choose **List** in the header, or run **Show as List** from the `Ctrl K` palette, to see the items as rows.

![The List view: rows grouped under Backlog, To Do, In Progress and Review headings, each row showing type, ID, title, priority, assignee and chips](img/list.webp)

- Rows are grouped by lane, in board order. Each group heading shows the status icon, the lane name, and the number of rows.
- Within a group, rows follow the [sort](#sort), as the board's cards do.
- Lanes with no matching items are left out. If nothing matches at all, the page says "No work items match."
- Each row shows the same parts as a card. The Display menu applies to rows too.
- Click a row, or focus it and press `Enter` or `Space`, to open the item. Right-click, `Shift+F10`, or the `ContextMenu` key opens the [card menu](#the-card-menu).
- Rows can't be dragged. Use the card menu's **Status** submenu or the task panel to change the lane.
- On screens 600 px wide or less, each row stacks its parts on three lines.

The **Filter** box, **Mine**, **Filters**, and the Done window of **Display** all apply to the List. The List doesn't show the "older hidden" note that the board shows under a Done lane.

The choice of Board or List isn't saved. It stays as you switch projects, and returns to **Board** when you reload the page. Commands **Show as Board** and **Show as List** are also in the `Ctrl K` palette.

## Sort

Choose **Sort** in the header to order the cards in every lane, in every cell when the board has [rows](#rows), and in the List.

| Choice | Order |
|---|---|
| **Manual order** (the default) | The order the cards were dragged into. |
| **Priority high to low** | Urgent, High, Medium, Low, then no priority. |
| **Priority low to high** | Low, Medium, High, Urgent, then no priority. |
| **Due date** | The earliest date first, so overdue items lead, then the soonest. No due date is last. |
| **Newest first** | By when the item was created, latest first. |
| **Oldest first** | By when the item was created, earliest first. |
| **Recently updated** | By the latest History entry, or when the item was created if it has none. Reordering within a lane doesn't count as a change. |

- Items that tie are ordered by due date, with no due date last, and then by their manual order.
- Items with no priority are last in both priority sorts.
- Done lanes keep their manual order under both priority sorts and **Due date**. They are sorted under **Newest first**, **Oldest first** and **Recently updated**.
- While a sort is on, the button names it, such as **Sort: Due date**, and is highlighted. To return to Manual order, choose the **×** beside it (**Back to manual order**), or **Manual order** in the menu.
- Sort only changes what you see. The stored order stays as it is. See [Dragging cards](#dragging-cards) for what a drag does while a sort is on.
- The choice is yours alone and is kept in this browser (local storage). It applies to every project, and to the board and List only, not Home, My work or Team.
- **Sort** shows in the same views as **Mine** and **Filters**. In a view without it (see [Views](09-roles-and-permissions.md)), cards are in manual order and your choice is kept.

With power tools on, the `Ctrl K` palette also has a **Sort:** command for each choice.

## Narrowing what you see

The text filter, **Mine**, the **Filters** menu, and a module or label chosen in the sidebar all apply together: an item shows only if it passes every one of them. They change only what you see, never the items.

### Text filter

Type in the **Filter** box to show only items whose ID or title contains every word you type, in any order, ignoring case. For example, `ob-12` finds OB-12, and `drag lanes` finds "Drag lanes to reorder them". The filter doesn't search notes. To search notes and every project, use `Ctrl K` (see [Search, commands and shortcuts](07-search-commands-shortcuts.md)).

The text filter is cleared when you switch to another project. It isn't saved.

### Mine

Choose **Mine** to show only items assigned to you (by your name on the team). Choose it again to turn it off. **Mine** stays on as you switch projects and turns off when you reload the page.

### Filters menu

![The Filters menu: Type checkboxes, Priority checkboxes, and Labels and Module submenus](img/filters-menu.webp)

| Section | Choices |
|---|---|
| **Type** | **Task**, **Bug**, **Feature**, **Improvement** |
| **Priority** | **None**, **Low**, **Medium**, **High**, **Urgent** |
| **Labels** ▸ | A checkbox per label of the project. Shown only when the project has labels. |
| **Module** ▸ | **Any**, then one choice per module. Shown only when the project has modules. |
| **Device Type** ▸ | A checkbox per [device type](05-work-items.md#device) label, such as **Laptop**. Shown only when the server has [device types](10-admin-guide.md#device-types) set. |

How the choices combine:

- Within one section, an item needs to match any of the choices. Checking **Bug** and **Feature** shows bugs and features.
- Across sections, an item must match each section in use. Checking **Bug** and **High** shows only high-priority bugs.
- An item with labels passes the Labels section if it has any of the checked labels.
- **Device Type** shows items where any of the device names has one of the checked types. An item with no devices, or whose names match none of the checked types, doesn't pass while a type is checked.
- **Module** picks one module, or **Any**. It is the same setting as choosing a module in the sidebar. Choosing a module here replaces a module or label chosen in the sidebar, and choosing **Any** clears it.

What the header shows while filters are on:

- The **Filters** button gets a badge with the number of Type, Priority, Labels, and Device Type sections in use, plus one if a module or label is chosen.
- A chip for each section in use, such as **Type: Bug, Feature**, **Priority: High**, **Labels: Design, Docs**, or **Device type: Laptop, Server**. Its **×** button clears that section (**Clear type filter**, **Clear priority filter**, **Clear labels filter**, **Clear device type filter**).
- A chip for the chosen module or label, such as **Module: Board** or **Label: Rust**, with an **×** (**Clear module filter** or **Clear label filter**).
- **Clear all**, once two or more filters are on (counted as the badge counts them). It clears the Filters sections and the module or label.

![The board with a Priority: High chip and a badge of 1 on the Filters button](img/filters-active.webp)

Where filters are kept:

- Filters and the chosen module or label are kept per project, in this browser tab only (the browser's session storage). Each project remembers its own. They survive a reload of the tab and are lost when you close the tab. Other people never see your filters.
- If a label you filter by is deleted, it drops out of the filter. If the chosen module or label is deleted, that choice is cleared. A device type the server no longer has drops out when the board loads.

### Display menu

![The Display menu: Show on cards checkboxes, the Backlog toggle, Density and the Done lane choices](img/display-menu.webp)

| Section | Choices | Default |
|---|---|---|
| **Show on cards** | **ID**, **Priority**, **Due date**, **Labels**, **Module**, **Assignee**. Each is a checkbox. | All on |
| (no heading) | **Backlog**: shows or hides the Backlog lane. **Highlight new items**: the glow on items others added in the last day (see [New items](#new-items)); it also applies to the rows on Home, My work and Team. | On, On |
| **Density** | **Comfortable** or **Compact**. Compact uses smaller gaps, padding, and chips. | Comfortable |
| **Rows** | **No rows**, **By assignee**, **By module** or **By priority**: a row per person, module or priority (see [Rows](#rows)). | No rows |
| **Done lanes** | **Shown**; **Collapsed**, a narrow strip with the lane's name and count, which opens when you choose it and still takes dropped cards; or **Hidden**. | Shown |
| **Done items shown** | **All**, **Last 7 days**, or **Last 30 days**. | All |

Notes:

- Turning off **ID** hides the ID text. The type icon stays.
- With **Last 7 days** or **Last 30 days**, a Done lane shows only items completed within that many days before now. Items without a completion time always show. Under the lane, a note such as "3 older hidden · last 7 days shown" counts the hidden ones. The lane header count includes only the items shown.
- Turning off **Backlog** hides the Backlog in both Board and List.
- A collapsed Done lane you open stays open until you reload the page. With Done lanes **Hidden**, finish an item with `Ctrl/Cmd+Enter`, the card menu's **Status**, or the panel's **Lane** field.

### Rows

**Rows** groups the board into rows, each with every lane. Choose **By assignee**, **By module** or **By priority**. In every kind of row:

- The row header shows the item count. Choose it to fold the row away or open it again (until you reload).
- Dragging a card into another row sets that row's value, and into another lane moves it as well. History records both.
- **+** or **+ Add item** in a row creates the item with that row's value.
- Lane counts are per row, and the "older hidden" note doesn't show. **Add lane** appears only without rows.

Rows apply to the Board, not the List. The [sort](#sort) orders the cards within each lane of each row.

#### Rows by assignee

With **Rows** › **By assignee**, the board shows one row per person:

- First the project's lead and members, in their order on the [Organization page](02-home-my-work-team.md#organization-admins), even with nothing assigned, then anyone else with items here, by name, then **Unassigned**.
- The row header shows the person's initials and name.
- Dragging a card into a person's row assigns it to them. Dragging into **Unassigned** clears the assignee.
- **+** or **+ Add item** in a person's row creates the item assigned to them.

#### Rows by module

With **Rows** › **By module**, the board shows one row per module of the project, in the order of the modules list (for example "Board" then "Docs"), then **No module**:

- Every module has a row, even with no items. The row header shows the module symbol and name.
- Items whose module isn't available here show in **No module**.
- Dragging a card into a module's row puts it in that module. Dragging into **No module** clears the module.
- **+** or **+ Add item** in a module's row creates the item in that module.

#### Rows by priority

With **Rows** › **By priority**, the board shows five rows: **Urgent**, **High**, **Medium**, **Low** and **No priority**, even with no items.

- Dragging a card into a row sets its priority. Dragging into **No priority** clears it.
- **+** or **+ Add item** in a row creates the item with that priority.

Display choices apply to the Board and List of every project. They don't change My work or Team. They are saved in this browser (local storage) and stay after you close it. They are yours alone, and a different browser or computer has its own.

## Changes from others

The page checks the server every 1.5 seconds. When someone else changes anything, the board reloads and shows it. The board waits to reload while you drag a card or rename a lane, and while cards are gliding into place.

When a change you make is refused (for example, an action only admins may take), a message appears at the bottom of the page for about 6 seconds. Choose **×** (**Dismiss**) to close it sooner. The board then reloads, which undoes anything it showed early, such as a moved card. See [FAQ and troubleshooting](11-faq-troubleshooting.md).

## On phones and narrow windows

At 900 px wide or less:

- The sidebar moves to a strip above the page. See [Projects and the sidebar](03-projects-and-sidebar.md).
- Lanes keep their width, and the board scrolls sideways.
- The lane **+** and **…** buttons get larger touch targets.
- The task panel opens over the page from the right, up to 440 px wide.
- The **Filter** box is narrower.
- The header controls wrap onto more lines. **Sort** and its **×** stay together, and the Sort menu scrolls if it doesn't fit.

At 600 px wide or less, List rows stack, and **New Work Item** shows only its icon.

![The board on a phone, 400 px wide, with the sidebar strip on top and one lane in view](img/phone-board.webp)

## Who can do what

| Action | Member | Admin |
|---|---|---|
| Quick add, drag cards, use the card menu's Open, Status, Priority, Type, Labels, Assign, Copy ID, Archive | Yes | Yes |
| Text filter, Mine, Filters, Sort, Display, Board/List | Yes | Yes |
| Lane menu (rename, Counts As, move, delete) | No | Yes |
| Add lane | No | Yes |
| Pin to Sidebar / Unpin from Sidebar | No | Yes |
| Delete an item | No | Yes |
| Move an item to another project | No | Yes |

The full list is in [Roles and permissions](09-roles-and-permissions.md).
