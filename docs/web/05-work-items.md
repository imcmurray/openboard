# Work items

A work item is one piece of work: a task, bug, feature, or improvement. This page covers creating items, the task panel where you read and edit them, notes, labels, assignees, archiving and deleting, History, and agent claims.

For the board, lanes, and cards, see [Board and List](04-board-and-list.md).

## What a work item has

| Field | Values | Default for a new item |
|---|---|---|
| ID | Project key, dash, number, such as `OB-12`. Given when the item is created. Never changes. | Next number in the project |
| Title | Any text. Can't be blank. Spaces at the start and end are removed. | (required) |
| Notes | Markdown text. See [Notes](#notes). | Empty |
| Lane | Any lane of the item's project. The item's status is the lane's status: Backlog, To Do, In Progress, or Done. | First To Do lane |
| Type | Task, Bug, Feature, Improvement | Task |
| Priority | None, Low, Medium, High, Urgent | None |
| Due date | A date, or none | None |
| Module | One module of the item's project, or none | None |
| Labels | Any number of the project's labels | None |
| Assignee | One person on the team, or nobody | Nobody |
| Devices | The host names of the computers the item is about: none, or up to 50. See [Device](#device). | None |

An item belongs to one project for its whole life. Labels and modules must come from the item's own project.

## Creating items

There are two ways to create an item:

- **Quick add** on the board: just a title, straight into a lane. See [Quick add](04-board-and-list.md#quick-add).
- The **New Work Item** form: every field at once, in any project.

### The New Work Item form

Open it in any of these ways:

- Choose **New Work Item** in the page header (on phones, the **+** button).
- Press `N` (when you aren't typing in a field).
- Press `Ctrl K` and run **New Work Item…**.

The form isn't offered when there are no projects. Opening it again while it's open keeps what you typed.

![The New Work Item form filled in: Title, Notes, Project, Status, Type, Priority, Due date, Module, Assignee, Labels checkboxes, Create more, Cancel and Create](img/new-item.webp)

| Field | What it holds | Starts as |
|---|---|---|
| **Title** | The item's title. | Empty. The cursor starts here. |
| **Notes** | Markdown notes ("Notes, in Markdown"). | Empty |
| **Project** | Every project. | The project you're viewing, if you're on a project page. Otherwise the first project in the list. |
| **Status** | The chosen project's lanes, in board order (Backlog first). | The project's first To Do lane, or its first lane if it has no To Do lane. |
| **Type** | Task, Bug, Feature, Improvement. | Task |
| **Priority** | None, Low, Medium, High, Urgent. | None |
| **Due date** | A date picker. | Empty |
| **Module** | **None** and the chosen project's modules. | The module the board is narrowed to, if you're on a project page with a module chosen. Otherwise **None**. |
| **Assignee** | **Nobody** and everyone on the team. | The chosen project's lead, or **Nobody** if it has none. When you change **Project**, it follows the new project's lead, until you pick an assignee yourself. |
| **Labels** | A checkbox per label of the chosen project, or "No labels in this project." | None checked |

When you change **Project**, the form loads that project's lanes, labels, and modules. Status moves to the new project's default lane, and labels and a module the new project doesn't have are unchecked. **Create** stays dimmed until they load.

To create the item:

1. Type a title.
2. Set any other fields.
3. Choose **Create**, press `Enter` in the Title field, or press `Ctrl+Enter` (`Cmd+Enter` on a Mac) anywhere in the form.

**Create** is dimmed while the title is blank, while the chosen project's lanes are loading, while the project has no lanes, and while an item is being created.

What happens next:

- The item goes at the bottom of the chosen lane.
- Without **Create more**, the form closes and the new item opens in the task panel. If you're on a project page and created the item in another project, that project opens.
- With **Create more** checked, the form stays open. Title, Notes, and Due date are cleared; every other field keeps its value. A line next to the buttons says, for example, "Created OB-16". The cursor goes back to Title.

To close the form without creating anything, choose **Cancel**, press `Escape`, or click outside the form. What you typed is lost.

If creating fails, the server's message shows in the form. If the item was created but a later step failed (for example, setting labels), the message reads "Created OB-16, but …" followed by the reason. The item exists; set the remaining fields in the task panel.

## The task panel

Click a card or a List row to open the item in the task panel on the right. You can also open an item from Home, My work, Team, the sidebar's pins, or the `Ctrl K` palette. On screens 900 px wide or less, the panel opens over the page from the right.

![OB-12 open in the task panel on the Details tab: Assignee, Lane, Priority, Type, Due with an Overdue cue, Module, label toggles, and Markdown notes with a heading, checklist, quote, code block and link](img/board-panel.webp)

The panel header shows the item's ID, the **Details** and **History** tabs, and **×** (**Close**). To close the panel, choose **×** or press `Escape`.

If the item is archived or deleted while it's open (by you or a teammate), the panel says "This item is no longer on the board."

### Details

Each field saves as soon as you change it. There is no Save button, except for notes.

| Field | How to change it |
|---|---|
| Title | The large field at the top. Type, then press `Enter` or click elsewhere to save. A blank title isn't saved. Press `R` with the item open to jump here with the title selected. |
| **Assignee** | Pick **Nobody** or a teammate. If the current assignee is no longer on the team, their name is still listed. **Assign to me** shows when the item isn't yours. |
| **Lane** | Pick any lane of the project. The item moves to the bottom of that lane and takes its status. |
| **Priority** | **None**, **Low**, **Medium**, **High**, **Urgent**. |
| **Type** | **Task**, **Bug**, **Feature**, **Improvement**. |
| **Due** | Pick a date, or clear the field to remove the due date. Next to it, **Overdue** shows in red when the date has passed and **Due today** on the day, unless the item is Done. |
| **Devices** | Type a computer's name, or paste many, in **Add device**, then press `Enter`, choose **Add**, or click elsewhere. **×** on a device removes it, and clicking its name lists its other items. See [Device](#device). |
| **Module** | **None** or one of the project's modules. |
| Labels | Every label of the project as a chip. Click a chip to add or remove that label; labels on the item are highlighted. If the project has none, it says "No labels in this project." |
| **Notes** | See [Notes](#notes). |

The footer shows **Created** and the date the item was created (in your browser's time zone), and the **Archive** button.

### Moving an item between lanes

You can move the open item in several ways:

| Way | Where it lands |
|---|---|
| The panel's **Lane** field | Bottom of the chosen lane |
| `]` (next lane) or `[` (previous lane), in board order | Top of that lane. Nothing happens at either end. |
| `Ctrl+Enter` (`Cmd+Enter` on a Mac): mark Done | Top of the project's first Done lane. Does nothing if the item is already Done. Works even while you're typing in a panel field. |
| The card menu's **Status** submenu | Top of the chosen lane |
| Dragging the card | Where you drop it |
| `Ctrl K` commands such as **Move OB-12 to Review** or **Mark OB-12 as Done** | Top of that lane |

Every move to another lane adds a **Status** entry to History. Moving into a Done lane records the completion time and ends any [agent claim](#agent-claims). Moving out of Done clears the completion time.

The single-key shortcuts (`R`, `]`, `[`) work only when you aren't typing in a field and no menu or dialog is open. See [Search, commands and shortcuts](07-search-commands-shortcuts.md) for every shortcut and the item commands in the `Ctrl K` palette.

## Notes

Notes are written in Markdown and shown formatted.

To edit them:

1. In the **Notes** section of the panel, choose **Edit**. The notes turn into a text box.
2. Change the text.
3. Choose **Save**, or **Cancel** to throw away your changes.

**Save** writes the notes only if they changed. Until you save, nobody else sees your edit.

Your draft stays while the editor is open. Changing another field of the item, a teammate's change arriving, or switching to **History** and back doesn't touch it. `Escape` in the notes only leaves the editor field; the panel and the draft stay.

Your unsaved notes are lost only if you choose **Cancel**, close the panel (**×**, or `Escape` with the cursor outside any field), or open another item.

An item without notes shows "No notes."

### Markdown you can use

| You type | You get |
|---|---|
| `## Heading` (one to six `#`) | A heading |
| `**bold**`, `*italic*`, `~~strike~~` | **bold**, *italic*, ~~strike~~ |
| `- item` or `1. item` | A bulleted or numbered list |
| `- [ ] to do` and `- [x] done` | A checklist you can tick: see [Checklists](#checklists). |
| `> quote` | A block quote |
| `` `code` `` | Inline code |
| A block fenced with three backticks | A code block (no syntax colors) |
| Rows of cells separated by `\|`, with a `---` line under the header row | A table |
| `---` on its own line | A horizontal rule |
| `[text](https://example.com/page)` or `<https://example.com/page>` | A link |

A bare web address without `[text](…)` or `<…>` stays plain text.

An item ID of any project, such as `WEB-12`, becomes a link. Choosing it opens that item in the panel and, on a project page, goes to its project. Hold `Ctrl` (or `Cmd`) to open the project in a new tab instead. An ID inside code or inside another link stays text. If the item was archived or moved to another project, a message says it isn't open.

### Checklists

Anyone who can open the item can tick a checklist box straight from the notes, with no need to choose **Edit**. Choose the box again to untick it. A ticked item is struck through.

Each tick adds a **Checked:** *item* entry to History, and each untick an **Unchecked:** *item* entry, with who did it, so a hand-off shows who finished each step and when.

If someone changed the notes after you opened them, the tick is refused with "These notes changed since they were shown. Look again and retry." and the panel shows the current notes.

### Safety rules for notes

Anyone on the team can write notes, so the page shows them safely:

- **Raw HTML shows as text.** A `<script>` tag or any other HTML in a note appears as the characters you typed. It never runs.
- **Links go only to safe places:** `http:`, `https:`, and `mailto:` addresses, and relative or in-page links (such as `#steps`). A link to anything else, such as `javascript:` or `data:`, goes nowhere (`#`).
- **Images become links.** `![diagram](https://example.com/d.png)` shows as a link named "diagram". The picture isn't loaded, so opening an item never contacts another site.

## Labels

Labels are colored tags defined per project. An item can have any number of its project's labels.

To add or remove labels:

- In the task panel, click a label chip to turn it on or off.
- In the card menu, open **Labels** and check or uncheck one.
- In the New Work Item form, check the boxes under **Labels**.

Each change adds a **Labels** entry to History, listing the labels before and after, in alphabetical order.

Admins create, rename, recolor, and delete labels in **Project Settings…**. Deleting a label removes it from every item. See [Look and themes](08-look-and-themes.md) and the Labels page in [Project pages](06-project-pages.md).

## Assignee

An item is assigned to one person on the team, or to nobody.

To assign an item:

- In the task panel, pick a name under **Assignee**, or choose **Assign to me**.
- In the card menu, choose **Assign to me**, or a name under **Assignee**.
- On the Team page, drag a row onto a teammate's card. See [Home, My work and Team](02-home-my-work-team.md).
- In the New Work Item form, pick a name under **Assignee**. It starts as the project's lead (see [Organization](02-home-my-work-team.md#organization-admins)).
- In the `Ctrl K` palette, run **Assign OB-12 to** *name* or **Unassign OB-12**.

The server accepts only names on the team. Anything else is refused with a message such as "'Pat' is not on the team. Pick one of: Ian, Sam Lee, Alex Kim." Each change adds an **Assignee** entry to History.

If someone leaves the team, items assigned to them keep their name until you change it. The name still appears in the Assignee choices for those items.

Members and admins can both assign items to anyone on the team.

## Device

An item can record which computers it is about, by their device names (host names), such as `ACME-LT-042`. The **Devices** row is in the task panel, after **Due**, in every view. An item has up to 50 devices, shown in the order they were added.

**Add** devices in the **Add device** box:

- Type a name and press `Enter`, choose **Add**, or click elsewhere.
- To add many at once, paste a list. Commas, spaces, tabs and new lines all separate names, typed or pasted, so `ACME LT` is two names. A paste of two or more names is added at once.
- A name uses only letters (A to Z), digits and hyphens, at most 63 characters. It is stored in upper case, so `acme-lt-042` and `ACME-LT-042` are the same device. A name the item already has is skipped.
- The valid names are added. The others stay in the box to be corrected, with a message naming each one and why: "A device name can use only letters (A to Z), digits and hyphens.", "A device name is at most 63 characters." or "An item can have at most 50 devices."
- `Escape` empties the box without saving.
- As you type, the box suggests names already used by items on the boards.

**Remove** a device with the **×** beside it.

A long name is shortened in the panel. Point at it to see the whole name.

Click a device's name to list the other items for it, open and closed, newest first, with their counts ("3 open · 5 closed"; closed means Done). Each row shows the item's ID, title, status and created date, and opens the item. One list is open at a time. Archived items, and items of archived projects, are left out of the list, the counts and the suggestions, as they are from the board and search.

An admin can set [device types](10-admin-guide.md#device-types): name prefixes that stand for a kind of computer. The type, such as **Laptop**, then shows beside each matching name, and you can [filter the board](04-board-and-list.md#filters-menu) by it. A name that matches no prefix is accepted and shows no type.

Devices stay with the item when it moves to another lane or project, and through archive and restore. Each device added or removed is recorded in History.

## Move to another project

The project an item belongs to says which area the work is in, and the assignee says who does it. When you create an item, pick its **Project** in the New Work Item form: the form then offers that project's lanes, modules and labels. If an item ended up in the wrong project, an admin can move it:

- In the card menu, choose a project under **Move to Project**.
- In the `Ctrl K` palette, run **Move OB-12 to Project** *project*.

The item goes to the top of the first lane in the new project with the same status (Backlog if there is none), and gets that project's next number, so `OB-12` becomes, say, `WEB-31`. A message says "Moved to Website as WEB-31", and the task panel closes, since the item has left the board.

It keeps its title, notes, type, priority, due date, assignee, devices and history. It keeps a label or module only when the new project has one of the same name; the rest are dropped. A pin on it is removed. History adds **Project:** *old ID* → *new ID*. The old ID no longer finds it. Archived items can't be moved: restore them first.

Moving is for an item that belongs in the other project for good. For a hand-off that comes back, see the next section.

## Hand-offs and linked items

To get someone's help on your item and have it come back to you, keep it in your project and change its **Assignee**. It shows in their **My work**, they do their part, and they assign it back. History records each change.

When their part is work of its own that their project should track, create a linked item instead:

- In the card menu, choose a project under **Create Linked Item in**.
- In the `Ctrl K` palette, with the item open, run **New Item in** *project* **Linked to OB-12…**.

The New Work Item form opens as **New Item Linked to OB-12**, in that project, with the item's title already selected so typing replaces it, and "For OB-12" in the notes. When you create it, a checklist line such as `- [ ] WEB-31 Open the switch port` is added to the end of OB-12's notes. Each ID links to the other item, and ticking the line in OB-12 once WEB-31 is done records it in History. Members and admins can both create linked items.

## Links

The **Links** section of the task panel, between the labels and the notes, joins an item to others and to evidence outside the board. It lists:

| Shown as | Meaning |
|---|---|
| **Blocked by** *OB-3 Title* | OB-3 has to be finished first. Shown in orange. |
| **Blocks** *OB-9 Title* | This item holds up OB-9. |
| **Related to** *OB-5 Title* | The two items are about the same thing. Both list it. |
| **Evidence** *address or path* | A ticket, change record or file that backs the item up. A web or mail address opens in a new tab; a file path such as `\\files\it\change-42.pdf` shows as text to copy. |

To add one, pick **Blocks**, **Blocked by**, **Related to** or **Evidence**, type an item ID (`WEB-12`, any project, any case) or the address, and choose **Add** or press `Enter`. **×** removes a link. Both items' History records each link added or removed, such as "Linked: blocked by OB-3" or "Unlinked: relates to OB-5".

The app refuses a link to the item itself, the same link twice (a **Related to** link counts both ways), and a **Blocks** link that would close a loop ("OB-9 already waits on OB-3, so it can't block it").

An item that an open item blocks shows an orange **Blocked** chip on its card until every item blocking it is Done or archived. Links stay when an item is archived or moved to another project, and go when an item is deleted.

Everyone sees the links. Adding and removing them comes with the Everyday view, like **Create Linked Item in** (see [Roles and permissions](09-roles-and-permissions.md#views-basics-everyday-and-power-tools)).

## Reminders

The **Reminder** section of the task panel, right after Links, sets one reminder on an item: "remind Sam Lee on 2027-12-01 to renew the cert". It is separate from the item's lane, so it can be a year or more ahead. The server checks every 15 minutes and fires the reminders whose date has come.

The section starts as one line, a button that summarizes the reminder: "Reminder · None", or "Reminder · 2027-12-01 · just remind · Sam Lee · every year", with the label after it (cut at 40 characters) and a **Due** or **Error** chip when the reminder has come or failed. Click it to open the section; every item opens it closed again.

In the Everyday view (and for admins) the open section has:

- quick dates **1 month**, **6 months**, **1 year** and **2 years**, which fill in the date counted from today;
- **Date**, and **For**, the teammate who gets it (it starts as you);
- **Label**, one line of up to 200 characters;
- what happens when the date comes: **Just remind me**, **Bring this item back (keeps checklist ticks)** or **Create a new item (checklists unticked)**;
- **Repeat every**: no repeat, 1, 3 or 6 months, 1 or 2 years;
- **Save**, and **Clear** once the item has a reminder. Setting a reminder again replaces the old one: an item has one.

Below the form is the reminder's **notes**: a log of one-line notes, newest first, each with who wrote it and the date. Type in **New note** and press `Enter` or **Add note** (up to 500 characters; not saved with the reminder form). Only the person who wrote a note, or an admin, sees **×** to delete it. Notes stay with the reminder: they carry over when a repeating reminder creates a new item, go when the reminder is cleared, and travel in export files. History records "Reminder note added: …" and "Reminder note removed: …".

An item with a reminder that hasn't come yet shows a bell chip with the date on its card, whatever Display says. In the Basics view the opened section shows the reminder as one line of text and its notes, with nothing to change ("No reminder." when there is none).

When the date comes:

- **Just remind me** only shows the reminder on Home.
- **Bring this item back** restores an archived item, then moves a Done item to the top of the project's first To Do lane. An item that is already open stays where it is. Ticked checklist lines stay ticked.
- **Create a new item** makes a copy at the top of the first To Do lane with the same title, type, priority, labels, module, assignee and devices. Checklist lines are unticked, and the due date, cycle, commit, agent and pins aren't copied. The two items get a **Related to** link.
- A repeating reminder is set again for the next date, counted in months from the last one (a 31st becomes the month's last day). With **Create a new item** the reminder moves to the new item, so the old one has none.
- A project with no To Do lane can't bring an item back or copy it: the reminder still comes, with the error shown on Home.
- A reminder for an item that was deleted only reminds.

Everything a firing writes to History is by **Reminder**: "Reminder fired: Created OB-14" on the old item, "Reminder fired: Created from OB-12" on the new one. History also records "Reminder: 2027-12-01 for Sam Lee (just remind)" when one is set, "Reminder cleared", "Reminder dismissed" and "Reminder snoozed until 2027-12-08". None of these can be undone.

A reminder fires on the server's date. The server uses UTC unless `OPENBOARD_TZ_OFFSET_MINUTES` (minutes east of UTC, -840 to 840) is set; see the [Admin guide](10-admin-guide.md). Deleting an item deletes a reminder that never came; one that came stays on Home, under the item's old key and title, until someone dismisses it.

Home lists the reminders that came and what is coming: see [Home](02-home-my-work-team.md#reminders-and-coming-up).

## Archive, restore and delete

### Archive

Archiving hides an item from the board, List, search, Home, My work, and Team without deleting it.

- In the task panel, choose **Archive** in the footer.
- In the card menu, choose **Archive**.
- In the `Ctrl K` palette, run **Archive OB-12**.

There is no confirmation. The panel closes. Archiving also:

- hides the item's pin from the sidebar until the item is restored, and the pin then comes back in the same place;
- ends any [agent claim](#agent-claims) on it;
- adds an **Archived** entry to its History.

Members and admins can both archive.

### Restore

Archived items are listed on the project's **Archived Items** page (project options menu **…** › **Archived Items**, or press `G` then `A`). Choose **Restore** on a row to put the item back in the lane it left, with a **Restored** entry in its History. Members and admins can both restore. See [Project pages](06-project-pages.md).

### Delete (admins)

Deleting removes an item and its History for good. It can't be undone. Prefer archiving.

Admins can delete:

- from the card menu: **Delete…**, then **Delete** in the dialog "Delete OB-12 for good? This can't be undone.";
- from the `Ctrl K` palette: **Delete OB-12…**;
- from the Archived Items page: **Delete…**, then **Delete Task** in the dialog that asks **Delete “*title*”?** and warns "You can't undo this."

Members don't see these choices, and the server refuses a delete from a member.

## History

The **History** tab of the task panel lists every recorded change to the item, newest first.

![The History tab of a work item, listing changes with who made them and when](img/panel-history.webp)

Each entry shows what changed, then who made the change and when: "just now", "5 min ago", "3 h ago", "2 d ago", and after a week the date. The list reloads whenever the board does, so new changes appear on their own. It says "Loading…" while it loads and "No changes yet." if there are none.

### Undo

The newest entry for each of these fields has an **Undo** button: title, notes, type, priority, due date, module, labels, lane (**Status**) and assignee. **Undo** puts that field back as it was before the change. The undo is a change of its own: History adds a new entry with your name, and you can undo that too.

Devices are undone one by one. A **Device** entry has **Undo** unless a newer entry names the same device. Undo takes off the device the entry added and puts back the one it removed, whatever other devices the item has. It is refused when the added device is already gone or the removed one is already back, and when putting one back would make more than 50.

Undo is refused, with a message, when:

- the field changed again since that entry ("It changed again since; it's now “Printer jam”."), so it never overwrites a newer change;
- what the entry named is gone: a deleted lane, module or label;
- the assignee it would put back is no longer on the team.

**Created**, **Project**, **Archived**, **Restored**, **Checked**, **Links** and **Agent** entries have no **Undo**. Members and admins can both undo.

### What History records

| Entry | When |
|---|---|
| **Created** | The item was created. |
| **Title:** *old* → *new* | The title changed. |
| **Notes edited** | The notes changed. The text itself isn't shown. |
| **Checked:** *item* / **Unchecked:** *item* | Someone ticked or unticked a checklist box in the notes. |
| **Status:** *old lane* → *new lane* | The item moved to another lane, by any means, including when an admin deleted its lane. Shows lane names. |
| **Type:** *old* → *new* | The type changed. |
| **Priority:** *old* → *new* | The priority changed. "No priority" stands for none. |
| **Due date:** *old* → *new* | The due date was set, changed, or removed. |
| **Module:** *old* → *new* | The module changed. |
| **Labels:** *old list* → *new list* | Labels were added or removed. |
| **Linked:** *link* / **Unlinked:** *link* | A [link](#links) was added or removed, such as "Linked: blocks OB-9". |
| **Assignee:** *old* → *new* | The assignee changed. |
| **Device:** *name* | A device was added. |
| **Device:** *name* → none | A device was removed. |
| **Device:** *old* → *new* | A device was replaced by another. |
| **Project:** *old ID* → *new ID* | An admin moved the item to another project. |
| **Archived** / **Restored** | The item was archived or restored. |
| **Agent:** *old* → *new* | An agent claimed, released, or changed its session on the item. |

When a value goes from nothing to something, only the new value shows ("Assignee: Sam Lee"). When it goes from something to nothing, the entry ends in "→ none".

Some changes are not recorded: reordering an item within its lane, and an admin changing what a lane counts as.

Several quick edits to the title, or to the notes, by the same person within a minute show as one entry. If you type a title back to what it was, the entry goes away.

### Who made the change

| Shown as | Meaning |
|---|---|
| A name, such as **Sam Lee** | A person on the team, using the web app. The name is the one in the team list, tied to their personal link. |
| An agent or tool name, such as **cli** or the name of an MCP client | A change made through the `openboard` command or its MCP server. |
| **the app** | A change made in an OpenBoard desktop app, which records no name. |

## Agent claims

An AI coding agent (such as Claude Code or Codex) can work on items through OpenBoard's command or MCP server, which use the same data as the web app. Before starting, an agent *claims* an item: the item moves to In Progress and is marked as held by that agent.

In the web app:

- A card or row held by an agent shows a chip with the agent's name and session, such as **claude · working**, **claude · blocked** (the agent is stuck and still holds it), or **claude · idle**.
- The **History** tab shows each change as an **Agent** entry, such as "Agent: claude · Working → claude".
- The web app has no controls to claim or release an item. Agent claims are managed by the agents themselves.
- Editing a held item in the web app (title, fields, labels, assignee, or moving it) never changes or removes the claim.
- Moving the item into a Done lane, or archiving it, ends the claim. The chip goes away, and History keeps the agent's name.

For how agents use claims, see the "Working with OpenBoard tasks" part of [AGENTS.md](../../AGENTS.md).

## Who can do what

| Action | Member | Admin |
|---|---|---|
| Create items (form or quick add) | Yes | Yes |
| Edit any field, labels, notes; move between lanes | Yes | Yes |
| Assign to anyone on the team | Yes | Yes |
| Archive and restore | Yes | Yes |
| See History; undo a change | Yes | Yes |
| Add and remove links | Yes (Everyday view) | Yes |
| Pin an item to the sidebar | No | Yes |
| Delete an item for good | No | Yes |

The full list is in [Roles and permissions](09-roles-and-permissions.md).
