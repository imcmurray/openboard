# Home, My work and Team

Three pages look across every project at once. Open them from the top of the sidebar, or with **G** then **H**, **G** then **M**, and **G** then **T** (press **G**, then the second key within 1.5 seconds).

| Page | Shows | Address |
|---|---|---|
| **Home** | What's overdue, due this week and in progress for the whole team, and how far each project is | no `#` part |
| **My work** | Open items assigned to you | `#me` |
| **Team** | Each person's work in progress, up next and done in a period you choose, and unassigned work | `#team` |

Admins also have **Organization** under Team: who leads and works on each project. See [Organization](#organization-admins) below.

All three show only items that aren't archived, from projects that aren't archived. They reload when anyone changes the board.

Clicking an item on any of these pages opens it in the task panel on the right. The page stays where it is. The sidebar switches to that item's project, so the panel can offer that project's lanes, labels and modules. See [Work items](05-work-items.md).

## Home

![Home page: the greeting and date, the Overdue and Due this week cards side by side, and the In progress card below](img/home-light.webp)

The title greets you by the time of day: **Good morning** (5:00–11:59), **Good afternoon** (12:00–17:59) or **Good evening** (other hours). The date under it is today in your computer's time zone, for example *Sunday, December 13, 2026*.

Home has four cards. Every row shows the item's ID (such as `OB-12`) and title. Click a row to open the item.

| Card | Lists | Order | Most rows | When empty |
|---|---|---|---|---|
| **Overdue** | Open items (not Done) whose due date is before today, in any lane, Backlog included | Earliest due date first | 8 | **Nothing overdue.** |
| **Due this week** | Open items due from today through 7 days from today (8 days in all) | Earliest due date first | 8 | **Nothing due this week.** |
| **In progress** | Items in a lane that counts as In Progress | Project order, then each project's item order | 10 | **Nothing in progress.** |
| **Projects** | One tile per project | Space bar order | all | — |

- The **Overdue** and **Due this week** rows also show the due date. In **Overdue** it's red.
- "Today" is the date on your computer. A colleague in another time zone may see a different split between the two cards.
- The cards show at most the number of rows above, with no "more" link. To see everything, use a project's board with the **Filters** menu, or search. See [Board and List](04-board-and-list.md).
- Which lanes count as In Progress or Done is set per lane with **Counts As** (see [Board and List](04-board-and-list.md)).

### Reminders and Coming up

Above Overdue, a **Reminders** card lists every reminder that came and hasn't been dismissed or snoozed. Everyone sees it, Basics included, and it shows for everyone on the team, not only the person it is for. Each row has the item's ID and title (click it to open the item; for a deleted item it is plain text), the label, "· 3 notes" when it has notes, **For** *name*, **Came** *date*, and any error in red. Rows for you are marked with an accent bar.

- **Dismiss** removes the row.
- **Snooze** opens a small menu: **1 week** or **1 month**. The reminder comes back as a plain reminder on that date, whatever it was set to do. Press `Esc` to close the menu.

A repeating reminder stays on Home after it is set for its next date, until someone dismisses it or it comes again.

Below it, **Coming up** lists the reminders due from today through the next 30 days: date, item and who for. It shows only when there are some. Setting reminders is described in [Work items](05-work-items.md#reminders).

### Project tiles

Each tile in **Projects** shows the project's icon, name and key, its lead (**Lead: Sam Lee**) when it has one, a progress bar in the project's color, the number of open items (**12 open**) and the share that's done (**40% done**).

The projects you lead come first, then the ones you're a member of, then the rest. Each group keeps the space bar order.

- Progress counts every item in the project that isn't archived, Backlog included. Done items count as done. The percentage is rounded to the nearest whole number.
- Click a tile to open that project's Board.

### When there are no projects

Home says **No projects yet**.

- Admins see **Create a project to start planning.** and a **New Project** button. The button shows the sidebar (if it's hidden) and opens the new project's name field above the space bar. See [Projects and the sidebar](03-projects-and-sidebar.md#creating-a-project-admins).
- Members see **Ask an admin to create a project for the team.**

## My work

![My work: four In progress items assigned to Ian, from projects OB, WEB and HOME](img/my-work.webp)

My work lists every open item assigned to you, from every project. An item is yours when its assignee is exactly your name as the server knows it.

Items are grouped by status, with a count beside each heading:

1. **In progress**
2. **To do**
3. **Backlog**

Done items aren't listed. A group with no items isn't shown.

Within a group, items are sorted:

1. Higher priority first (Urgent, then High, Medium, Low, None).
2. Then by due date, earliest first. Items without a due date come last.
3. Then by when the item was created, oldest first.

Each row shows the item's type icon, ID, priority, your avatar, title, and its chips: labels, due date (**Due today**, or a red **Overdue** chip), a **stale** chip for work in progress that hasn't changed in 5 days or more, and an agent chip if an agent holds it. The module chip appears only for items in the project the sidebar shows. These rows always show every part: the **Display** menu applies only to the board and list.

Click a row, or focus it and press **Enter** or **Space**, to open it in the task panel.

When nothing is assigned to you, the page says **Nothing is assigned to you** and suggests opening an item and choosing **Assign to me**, or asking a teammate to assign one to you.

To take an item, open it and click **Assign to me** in the task panel, or right-click its card on the board and choose **Assign to me**. See [Work items](05-work-items.md).

## Team

![Team page: cards for Ian (you), Sam Lee and Alex Kim with In progress and Up next sections and overdue counts, and the Unassigned card below](img/team.webp)

The Team page shows its controls, one card per person, an **Unassigned** card, and a note about what **Done** counts.

### Person cards

Cards follow the order of the team file. After them come cards for any other names still found as an assignee on open items (Backlog included) or on items finished in the chosen period: people who have since left the team. Their name is followed by **(not on the team)**. Your own card says **(you)** after your name and has an accent-colored border.

Each card shows:

- **The avatar**: the initials of the first and last word of the name (**SL** for Sam Lee, **I** for Ian).
- **A summary line**:
  - **Nothing on their plate** when nothing is in progress or to do.
  - **3 to do, nothing in progress** when only To Do items are assigned.
  - **2 in progress · 1 to do** otherwise.
- **Leads**, when they lead projects: their keys, such as **Leads OB, WEB**.
- **Badges**, when there's something to flag:
  - **N overdue**: their items past the due date in any lane except Done, Backlog included.
  - **N stale**: their In Progress items with no change for 5 days or more.
- **In progress**: their items in In Progress lanes. Empty: **Nothing in progress.**
- **Up next**: their items in To Do lanes. Empty: **Nothing to do next.**
- **Done**: the items they finished in the chosen period, newest first. The heading names the period, such as **Done · Last 7 days**, and each row says how long ago it was finished (**3 h ago**, **12 d ago**). Empty: **Nothing finished in the last 7 days.** (or the period chosen; **Nothing finished this month.** for This month).

Backlog items aren't listed on person cards, though they count toward **overdue**.

Within **In progress** and **Up next**, items are in the same order as My work: priority, then due date, then age. A section with more than 5 items shows 5, then an **and N more** button. Press it to see every row of that section on that card; the button then reads **Show fewer**. The count beside the heading is always the full number.

Click a row, or focus it and press **Enter** or **Space**, to open the item.

### Unassigned

The **Unassigned** card (*In progress or to do, and nobody has taken it.*) lists, under **Open**, every item in an In Progress or To Do lane that has no assignee. Backlog items aren't included. It has the same **and N more** button. When everything has an owner it says **Everything open has an owner.** When unassigned items were finished in the period, it also has a **Done** section.

### Done and its period

Choose how far back **Done** looks with the **Done** list at the top of the page. The choice applies to every card:

| Period | Counts items finished |
|---|---|
| **Last 7 days** (the default) | In the past 7 × 24 hours |
| **Last 14 days** | In the past 14 × 24 hours |
| **Last 30 days** | In the past 30 × 24 hours |
| **This month** | Since midnight on the 1st, by your computer's clock |

The note at the bottom of the page explains, for the chosen period: *"Done" counts items finished in the last 7 days, by assignee.* An item counts for the person it's assigned to, not the person who moved it to Done.

### Collapsing and showing everything

- Click a section heading (or focus it and press **Enter** or **Space**) to collapse or open that section on that card. A collapsed section still shows its count.
- The **In progress**, **Up next** and **Done** switches at the top do the same for everybody. A switch is on only when the section is open on every card. Turn off **In progress** and **Up next** to see only what was done.
- The Unassigned card's **Open** section closes when both **In progress** and **Up next** are off.
- **Show all cards** shows every row of every section; it then reads **Show fewer**. It doesn't open collapsed sections.

The period, what is collapsed and what shows every row are kept in this browser for each person: two people who open their own links in the same browser keep separate choices. They don't follow you to another browser.

### Reassign work by dragging

You can hand work to someone by dragging it on the Team page. Members and admins can both do this.

1. Point at any row, in any section of a card, **Done** included. The pointer shows it can be dragged (tooltip: *Drag onto a person to assign it to them*).
2. Drag it onto another person's card. The card gets an accent outline when a drop there would change something.
3. Release. The row moves at once, and the change goes to the server.

- Drop on **Unassigned** to take the assignee off the item.
- Dropping on the card it's already on does nothing.
- You can't drop on a **(not on the team)** card: the server accepts only names on the team, or nobody.
- If the server refuses the change, a message appears and the row goes back.
- The item keeps its lane. Only the assignee changes, and History records who changed it.
- Dragging a **Done** row changes who it counts for.

Dragging uses the browser's drag and drop. If it doesn't work on your device, open the item and set **Assignee** in the task panel instead.

### What counts as overdue and stale

| Cue | Rule |
|---|---|
| Overdue | The item isn't Done and its due date is before today's date on your computer. |
| Due today | The item isn't Done and it's due today. |
| Stale | The item is In Progress and its History has no change for 5 whole days or more (counted from when it was created if it has no History yet). Any change recorded in History resets it. |

Which lanes count as To Do, In Progress and Done is set by an admin per lane (**Counts As**, see [Board and List](04-board-and-list.md)).

## Organization (admins)

![Organization page: a grid with one row per project and one column per person, each cell reading Lead, Member or a dot](img/organization.webp)

The Organization page (`#org`) shows who leads and works on each project: one row per project, in space bar order, and one column per person on the team.

- Admins open it from **Organization** in the sidebar, under **Team**, or with **Go to Organization** in the `Ctrl K` palette.
- Each cell reads **Lead**, **Member**, or a dot for not on it. Click a cell to move it along: not on it, then **Member**, then **Lead**, then not on it again. The change saves at once.
- A project has one lead at most. Making someone the lead makes the old lead a member.
- Admins can also set a project's lead and members in **Project Settings…**. See [Look, themes, and project settings](08-look-and-themes.md#project-settings).
- Members don't see the sidebar entry. Opening `#org` shows them the grid read-only.
- Admins also get a **View** row under the names: **Basics** or **Everyday** for each member. See [Views: Basics, Everyday and power tools](09-roles-and-permissions.md#views-basics-everyday-and-power-tools).

### The Reminders tab (admins)

Admins see two tabs at the top of the page, **People** and **Reminders** (`#org/reminders`). Reminders lists every reminder across projects in one table with the columns Date, Status, Item, Project, For, Action, Repeat, Label and Notes. Click a column title to sort by it; click again to reverse.

- Filter by **Project**, **Person**, **Status** (Not dismissed, the default, All, Scheduled, Due, Dismissed or Error) and **Action**.
- Click an item's key to open it.
- **Dismiss** shows on a reminder that has come; **Clear** removes an item's reminder and its notes after asking. You can't edit a reminder here: open the item.
- Members and an admin using Preview As see no tabs, only People.

### Rename someone (admins)

Click the pencil beside a person's name at the top of their column, type the new name, and click **Rename** (or press <kbd>Enter</kbd>).

- Their link stays the same, and nobody has to reload: pages pick up the new name within a few seconds.
- Everything under the old name follows: items assigned to them, the projects they lead or are on, and History (the changes they made, and assignee changes naming them).
- A name is 1 to 60 characters on one line, without `"` or `\`. A name someone else on the team already has, in any capitals, is refused: "'Sam' is already someone's name on the team."
- The server keeps the new names in `people.json` beside the board's data, by a fingerprint of each link, never the link itself. The team file keeps the old name until whoever looks after it updates it. See [Admin guide](10-admin-guide.md#rename-a-person).

The grid is for organizing only. Everyone still sees and can work on every project, whoever is on it. Where it shows:

| Place | What you see |
|---|---|
| Sidebar | **Lead:** and the name, under the project's name |
| Overview | A **People** card: the lead and members, each with their open items in the project |
| Home | Your projects first, and each tile's lead |
| Team | **Leads** and the keys on each person's card |
| New Work Item | **Assignee** starts as the project's lead. See [Work items](05-work-items.md#creating-items). |

Only people in the team file appear. Someone removed from it drops out of the grid and these places; if they're added back with the same name, their places come back.

## Related pages

- [Getting started](01-getting-started.md)
- [Board and List](04-board-and-list.md)
- [Work items](05-work-items.md)
- [Project pages](06-project-pages.md) for a single project's Overview
