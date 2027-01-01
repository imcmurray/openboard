# FAQ and troubleshooting

Short answers to common questions, with links to the pages that cover each topic in full. If the answer here doesn't help, contact one of your board's admins. Admins will find the server-side fixes in the [Admin guide](10-admin-guide.md).

## Links and signing in

### I lost my link, or it stopped working.

There's no password reset, because the link is your sign-in. Ask an admin for your link. An admin can print everyone's link again from the server, or give you a new one.

If your old link now shows a page that says **This link is not valid**, an admin has replaced it (or removed you from the team). Ask for the new one. Your work items, assignments, and History are kept. They're stored by your name, not by your link.

### Someone else may have seen my link.

Tell an admin right away. Anyone with the link can act as you, and their changes show your name in History. The admin replaces the link, and the old one stops working once the server restarts. See the [Admin guide](10-admin-guide.md#replace-a-leaked-link).

### The page says "Open the board from your personal link."

The address doesn't contain a personal link. Open the board from your bookmark or the link IT sent you. It looks like `https://openboard.example/u/<your token>/`.

### The page stays on "Loading…".

The page couldn't load who you are. A message at the bottom of the page usually says why:

- "Can't reach the server.": check your network connection (and VPN, if you use one), then reload.
- "The server answered oddly: …": the server is probably restarting, for example during an upgrade. Wait a minute and reload.

### My browser warns that the connection isn't private.

The server's certificate comes from a certificate authority your computer doesn't trust yet. This happens when the stack uses its own built-in certificate instead of one from your organization's CA, for example on a test or preview server. Don't click past the warning on a shared or unknown network. Tell an admin, who can install a proper certificate or have the server's root certificate pushed to your PC.

### Can I use the board on my phone, or in two browsers?

Yes. Open your link in each one. Your Appearance choices, Display menu choices, Sort, sidebar folding, and hidden sidebar are saved per browser, so set them up again on each device. See [Look, themes, and project settings](08-look-and-themes.md#what-is-yours-and-what-is-shared).

## "Refused" changes and error messages

Error messages appear at the bottom of the page for about 6 seconds. Click **×** to dismiss one sooner. Short confirmations, such as **Copied OB-8**, disappear after about 2 seconds. In a dialog (Project Settings, Edit Theme), the error shows in red inside the dialog instead, and what you typed stays.

### "Only an admin can use '…'."

Your role is `member`, and that action is for admins only. Members normally don't see admin-only buttons, so this usually means one of these:

- An admin changed your role while your page was open. Reload the page.
- You ran a command that members can't use.

The full list is in [Roles and permissions](09-roles-and-permissions.md). If you need the action done, ask an admin.

### "'…' is not on the team. Pick one of: …"

Work can be assigned only to people on the team. That person may have been removed or renamed since the page loaded. Reload the page and pick someone from the list.

### "Another project already uses the key …" or "A project key is 1 to 5 letters or digits and starts with a letter."

These come from **Project Settings…**. A key is 1 to 5 letters or digits, starts with a letter, and no two projects can share one. Nothing was saved. Fix the key and click **Save** again. See [Look, themes, and project settings](08-look-and-themes.md#project-settings).

### "Couldn't copy OB-8"

The browser refused the clipboard. This happens when the page isn't served over HTTPS, or when the browser asks for clipboard permission and it was denied. Select the ID in the task panel and copy it yourself.

### "Couldn't download OB.json"

The browser blocked the download from **Export Project**. Allow downloads for the site and try again.

## A work item vanished

Check these in order:

1. **It was archived.** Open the project menu (**…** next to the project name in the sidebar) and choose **Archived Items**, or press <kbd>G</kbd> then <kbd>A</kbd>. Anyone can click **Restore**. See [Project pages](06-project-pages.md#archived-items-page).
2. **The board is filtered.** Look at the page header:
   - Text in the **Filter** box.
   - **Mine** highlighted, which shows only items assigned to you.
   - A number on **Filters**, or chips such as **Priority: High**, **Labels: Bug**, **Module: Board**, or **Label: Bug**. Click a chip's **×**, or **Clear all** when two or more filters are on.
3. **The Display menu hides it.** With **Backlog** unchecked, the Backlog lane is hidden. With **Done lanes** set to **Hidden**, the Done lanes don't show, and with **Collapsed** each is a narrow strip until you open it. With **Done items shown** set to **Last 7 days** or **Last 30 days**, older Done items are hidden. The Done lane then shows a line such as "3 older hidden · last 30 days shown". See [Board and List](04-board-and-list.md).
4. **It moved.** Someone may have moved it to another lane or marked it Done. Search for it with <kbd>Ctrl</kbd>+<kbd>K</kbd>. Search covers every project, but not archived items.
5. **It was deleted.** Admins can delete items for good. A deleted item is gone from the board. An admin can find it in a backup made before the deletion.

The item's History tab shows who changed what and when, so check it once you find the item. See [Work items](05-work-items.md).

### My cards aren't in the order I left them.

A [sort](04-board-and-list.md#sort) is probably on: the header button reads, for example, **Sort: Due date**. Choose the **×** beside it (**Back to manual order**). Sorting never changes the stored order, so your order comes back. A card you moved to another lane while sorted is at the end of that lane. Someone else may also have reordered the lane, since the stored order is shared.

### My filters disappeared.

The **Filters** menu and the module or label filter are kept per project only for the current browser tab, until the tab closes. A new tab, or a link opened in a new window, starts with no filters. The text **Filter** box and **Mine** reset when you reload, and the text filter also clears when you switch projects.

### The Overview numbers don't match the board.

The Overview, Modules, and Labels pages count every item in the project that isn't archived, whatever the board's filters and Display settings. The board shows only what passes its filters.

## Changes and updates

### I don't see a colleague's change.

The page checks the server for changes every 1.5 seconds and updates by itself. A change normally shows within about 2 seconds. The update waits while you're dragging a card or typing a lane name, and catches up when you finish. If nothing updates for a while:

- Look for a "Can't reach the server." message, and check your connection.
- Reload the page.

### My change jumped back.

The server refused it, or someone else changed the same thing first. A message at the bottom of the page says why, and the board reloads to show what the server has. Try again if it still makes sense.

### An item shows as overdue for me but not for a colleague, or the other way around.

"Overdue" and "Due soon" use the date on each person's own computer or phone. Near midnight, or across time zones, two people can see different results for an hour or so.

### Who changed this?

Open the item and choose the **History** tab. Each entry shows the person (or agent) who made the change and when. See [Work items](05-work-items.md).

## Look and layout

### The board looks different on a colleague's screen.

The light or dark mode, Glass or Solid, card fields, density, and the Backlog and Done settings are each person's own browser choices. The project theme (colors, tint, grain) is the same for everyone. A theme's **Mode** can force the sidebar light or dark for everyone, whatever their own setting. See [Look, themes, and project settings](08-look-and-themes.md).

### The menus are hard to read over the colors.

Open **Appearance** (the sliders icon at the bottom of the sidebar) and choose **Solid**. Solid also applies by itself when your system asks for reduced transparency.

### Is Glass slow on older or office computers?

It shouldn't be. When nothing moves, Glass does no work: in a test it ran for over a minute with no animation frames, no long tasks and no redrawing of its lenses. Opening a menu took about 24 ms in Glass, about 25 ms with the graphics card turned off, and about 16 ms in Solid. If the page still feels slow, open **Appearance** and choose **Solid**. See [Glass](08-look-and-themes.md#glass) for what Glass draws.

### The sidebar is gone.

You hid it with <kbd>\\</kbd> or **Hide Sidebar**. Press <kbd>\\</kbd> again, or click the **Show sidebar** button (three lines) at the top left of the page. The choice is saved in this browser. See [Projects and the sidebar](03-projects-and-sidebar.md).

![The board with the sidebar hidden and the Show sidebar button at the top left of the page](img/sidebar-hidden.webp)

### I can't find a lane's … menu, Add lane, or Delete.

Those are for admins. Members see the **+** on each lane, but not the **…** menu. See [Roles and permissions](09-roles-and-permissions.md).

## Phones and narrow windows

![The board on a 400 px wide phone: the sidebar on top with the project tabs, then the board's header controls and lanes](img/phone-board.webp)

### Why does the page look different on my phone?

The layout changes with the window width:

- **900 px wide or less** (phones, tablets, a half-screen window): the sidebar sits on top of the page. It takes at most 45% of the screen height and scrolls inside itself, with the space bar fixed at its bottom. The task panel opens over the page from the right, up to 440 px wide (the full width on a phone). Buttons and rows get larger for touch.
- **699 px or less:** Home, Overview, Modules, and Labels stack their cards in one column.
- **600 px or less:** List rows stack their parts, the **New Work Item** button shrinks to a **+** icon, and the New Work Item form uses one column.

To give the board more room on a phone, hide the sidebar with the **Hide Sidebar** command in the palette (tap **Search**). Bring it back with the **Show sidebar** button.

### How do I switch projects on a phone?

Tap a project icon in the space bar at the bottom of the sidebar, or tap **Search** and choose **Switch to** *project*. A two-finger sideways swipe over the sidebar works on trackpads. See [Projects and the sidebar](03-projects-and-sidebar.md).

### Dragging cards doesn't work on my phone.

Some phone browsers don't support dragging. Open the item and change its **Lane** in the task panel. Or open the item, tap **Search**, and choose **Move** *ID* **to** *lane* or **Mark** *ID* **as Done**.

## Keyboard

### A shortcut doesn't do anything.

Shortcuts are off while you're typing in a field, while a menu, dialog, or the palette is open, and while a name field is open. Click an empty part of the page, or press <kbd>Esc</kbd>, then try again. Number keys <kbd>1</kbd>–<kbd>4</kbd> work only on a project page, and <kbd>]</kbd>, <kbd>[</kbd>, <kbd>R</kbd>, and <kbd>Ctrl</kbd>+<kbd>Enter</kbd> need a work item open in the panel. The full rules are in [Search, commands, and shortcuts](07-search-commands-shortcuts.md#when-shortcuts-work).

### I pressed Esc in the Title field and my new title is gone.

In the **Title** field, <kbd>Esc</kbd> means "never mind": it puts back the saved title and leaves the field, and the panel stays open. To keep a new title, press <kbd>Enter</kbd> or click outside the field. Then type it again.

## Data and safety

### Is the board backed up?

Yes. The server makes a backup every 24 hours and keeps the newest 14. If something was deleted or overwritten by mistake, ask an admin. Restoring brings back the state at the time of a backup. See the [Admin guide](10-admin-guide.md#backups).

### Can I download a project?

Yes. Open the project menu and choose **Export Project**. The browser downloads `KEY.json` with the project's items, lanes, labels, modules, and History. It holds the project's work, so store it as carefully as the board itself. Only admins can load a file back into the board.

### Does anything I do stay only in my browser?

Only display choices. Every work item, note, assignment, and project change is saved on the server at once, so closing the tab never loses work, except a title or notes edit you haven't saved yet.
