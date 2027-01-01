# Look, themes, and project settings

OpenBoard's look comes from two places, and they work differently:

- **Your Appearance choices** (glass or solid surfaces, and light or dark) belong to your browser. Nobody else sees them.
- **A project's theme** (its colors, tint, and grain) and its **Project Settings** (name, key, description, labels) are saved on the server. The whole team sees them. Only admins can change them.

## The Appearance menu

![The Appearance menu open from the sidebar footer, with Interface (Glass, Solid) and Theme (System, Light, Dark)](img/appearance-menu.webp)

The **Appearance** button is the small sliders icon at the bottom of the sidebar, next to your name and role (for example **Ian · admin**). Click it to open the menu, and click it again or press <kbd>Esc</kbd> to close it. The menu has two groups, and the current choice in each is checked. Below them, **Your View** has **Power Tools**, **What's in Your View…** and, for admins, **Preview As**; see [Views: Basics, Everyday and power tools](09-roles-and-permissions.md#views-basics-everyday-and-power-tools).

### Interface

| Choice | What it does |
| --- | --- |
| **Glass** (default) | Menus, the task panel, the space bar, the page header controls, and the selected rows in the sidebar are layered glass: see-through, with a blur behind them that is calmed so text stays readable. A light rim runs along the top and left edge, a darker line along the bottom, and a soft shadow in the project's color sits underneath. |
| **Solid** | The same surfaces are opaque with a plain border. Text is easier to read over busy colors, and slower computers may draw the page faster. |

### Glass

**Material.** Glass surfaces are see-through, with a blurred backing that is calmed so text stays readable. A light rim runs along the top and left edge, a darker line along the bottom, and a soft shadow in the project's color sits underneath. Menus, dialogs, the command palette, the task panel, the space bar, the page header controls and the selected rows in the sidebar have it.

**Lens.** In Chromium-based browsers (Chrome, Edge, Opera, and others), menus, dialogs, the command palette, the current space and the page header controls also bend what is behind them slightly near their edges, with a faint colour fringe. Firefox and Safari show the same glass without the bend. The lens is never on the task panel or the sidebar. It is off with Solid, and in every case listed under "When Solid applies by itself".

**Motion.** In Glass, menus, dialogs and the command palette spring open from the side they were opened from, the task panel slides in, and the header and space-bar buttons shrink slightly while pressed and spring back. Solid keeps the old motion.

**Liquid selection.** The highlight of the Board and List switch, the project tabs and the current project in the space bar slides to the new choice like a drop of liquid, and merges with a hover nearby. With Solid, reduced motion, reduced transparency, increased contrast or forced colours it stays the plain highlight. When the system asks for reduced motion (`prefers-reduced-motion`), nothing scales, blurs or slides; at most a short fade remains.

At rest, Glass does no work: no animation frames and no timers of its own. On a slow computer, choose **Solid** in Appearance.

![The WEB project with Solid surfaces: opaque menus and panels in place of the see-through glass](img/solid-look.webp)

### Theme

| Choice | What it does |
| --- | --- |
| **System** (default) | Follows the light or dark setting of your computer or phone, and changes when it does. |
| **Light** | Always light. |
| **Dark** | Always dark. |

This "Theme" is your page's light or dark mode. It is not the same as a project's theme, described below.

### When Solid applies by itself

The page uses solid surfaces, even with **Glass** checked, when:

- Your system asks for reduced transparency (for example **Reduce transparency** in macOS accessibility settings, which browsers pass on as `prefers-reduced-transparency`),
- Your browser can't blur what's behind an element (it lacks `backdrop-filter`),
- Your system asks for increased contrast (`prefers-contrast: more`). Surfaces are opaque, with a stronger 2px border, or
- Your system uses forced colors (`forced-colors: active`, for example the Windows Contrast themes). Surfaces use your system colors, with no blur or glass effects.

In all four cases the lens and the liquid selection are off too. The menu still shows your own choice. Choosing **Solid** makes no difference in these cases.

**Reduced motion does not switch to Solid.** With `prefers-reduced-motion`, Glass keeps its material and the lens and drops the motion: no springs or slides, and the plain highlight for the liquid selection. At most a short fade remains.

### From the keyboard

Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and type **use** or **theme**. The palette offers **Use Glass** or **Use Solid** (whichever you aren't using), and **Theme: System**, **Theme: Light**, and **Theme: Dark** (the two you aren't using). See [Search, commands, and shortcuts](07-search-commands-shortcuts.md).

### Where your choices are kept

Your choices are saved in this browser's local storage (`openboard.appearance.surface` and `openboard.appearance.scheme`). They last across reloads and restarts. They don't follow you to another browser, computer, or phone. If the browser can't save them (some private windows), the page uses Glass and System.

## A project's theme

Each project can tint the page with up to three colors. The sidebar gets a diagonal blend of the colors, with optional grain (a fine noise texture). The background around the page gets a lighter wash of the same colors. Switching projects blends from one theme to the next.

![The JP project's pink theme in dark mode: the tinted sidebar and the background behind the page](img/space-jp-dark.webp)

A project without theme colors uses its base color, which shows on its icon and progress bars. With no project at all, the page is plain gray. The web app has no control for a project's icon or base color.

### Edit Theme… (admins)

Open the editor in either of these ways:

- Open the project menu (**…** next to the project name in the sidebar, or right-click the name) and choose **Edit Theme…**.
- Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and choose **Edit Theme of** *project***…**.

![The Edit Theme dialog beside the tinted sidebar: two colors, the preset swatches, Mode, Intensity, and Grain](img/theme-editor.webp)

The **Edit Theme** dialog has no dark backdrop, so you can watch the sidebar and background change as you edit. On a wide screen it sits at the right. At 900 px wide or less it sits at the bottom of the screen and scrolls if it's taller than about two-thirds of the screen. Every change shows on the page at once, but nothing is saved until you click **Save**.

| Control | What it does |
| --- | --- |
| **Color 1**, **Color 2**, **Color 3** | A color picker for each color. A theme has one to three colors. The blend goes Color 1, then 2, then 3. With fewer than three, the last color fills the rest. |
| **×** (Remove color *n*) | Removes that color. Disabled when only one color is left. |
| **Add color** | Adds a color, starting as a copy of the last one. Disabled at three colors. |
| Preset swatches | Nine round swatches. Clicking one sets the color whose picker you used last, or Color 1 if you haven't used one yet. The swatches are #E5484D (red), #F76B15 (orange), #FFC53D (amber), #46A758 (green), #12A594 (teal), #0090FF (blue), #3E63DD (indigo), #8E4EC6 (purple), and #D6409F (pink). |
| **Mode: Auto** | The sidebar follows the page's light or dark mode, set by each person's Appearance **Theme**. |
| **Mode: Light** | The sidebar always draws light, even for people whose page is dark. |
| **Mode: Dark** | The sidebar always draws dark, even for people whose page is light. |
| **Intensity** | A slider from 0 to 100. How strongly the colors tint the sidebar and the background. At 0 a faint tint remains. New projects start at 50. |
| **Grain** | A slider from 0 to 100. How much noise texture shows through the sidebar tint. 0 is smooth. |
| **Cancel** | Closes without saving, and the saved look comes back. Focus starts on this button. |
| **Save** | Saves the colors, mode, intensity, and grain for everyone. Disabled while saving. |

Pressing <kbd>Esc</kbd> or clicking outside the dialog also cancels. If the save fails, the server's message shows in red in the dialog, and your edits stay so you can try again. If the project is deleted while the editor is open, the editor closes.

Other people see a new theme within about two seconds, without reloading. The board checks for changes every 1.5 seconds.

Members don't have **Edit Theme…** in the menu or the palette, and the server refuses theme changes from them.

## Project Settings

**Project Settings…** is for admins only.

Open the dialog in either of these ways:

- Open the project menu (**…** next to the project name, or right-click the name) and choose **Project Settings…**.
- Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and choose **Project Settings for** *project***…**.

![The Project Settings dialog: Name, Key with its preview, Description, and the Labels list with a New label row](img/project-settings.webp)

The dialog opens with the cursor in **Name**. If someone else changes the project while you're typing, your typing isn't overwritten.

### Fields

| Field | Rules |
| --- | --- |
| **Name** | Required. Spaces at the start and end are removed. |
| **Key** | 1 to 5 letters or digits, starting with a letter, such as `OB` or `WEB2`. It turns to capitals as you type. The line under it previews an ID: **Tasks show as OB-12**. No two projects can share a key. |
| **Description** | Optional, any length, on several lines. |
| **Lead** | **Nobody** or one person on the team. New work items in the project start assigned to them. Choosing someone who was a member makes them the lead instead. |
| **Members** | A checkbox per person on the team. The lead's box is ticked and dimmed. Lead and members are for organizing only; see [Organization](02-home-my-work-team.md#organization-admins). |
| **Labels** | One row per label in the project: its name, a color dot, a color list, and **×** to delete it. |
| **New label** row | Type a name and pick a color (default **Blue**) to add a label when you save. Leave the name empty to add none. |

The label colors are Indigo, Blue, Teal, Green, Orange, Pink, Purple, Red, Yellow, and Gray.

### Saving

1. Change what you need.
2. Click **Save**, or press <kbd>Enter</kbd> in any one-line field (Name, Key, a label name, or New label). <kbd>Enter</kbd> in Description starts a new line.

The name, key, description and labels are saved together, or none of them is. If one part is refused, for example a key another project uses, nothing changes, people included. Lead and members are saved right after the rest; if that fails, the rest stays saved and the dialog stays open with the message. The message shows in red in the dialog, and what you typed stays. Messages you may see:

- "A project key is 1 to 5 letters or digits and starts with a letter."
- "Another project already uses the key *KEY*."
- "Project name cannot be empty."
- "Label name cannot be empty." (for an existing label whose name you cleared)

**Cancel**, <kbd>Esc</kbd>, or a click outside the dialog closes it without saving.

### Changing the key

All existing work item IDs follow the new key: with key `OPS`, OB-12 becomes OPS-12. Item numbers don't change. In your own browser the address switches to the new key. Other people's bookmarks and saved links that use the old key no longer find the project.

### Deleting a label

1. Click **×** on the label's row.
2. The row asks: "Delete "*name*"? Work items keep existing; the label is removed from them."
3. Click **Delete Label**, or **Cancel**.

A deleted label is gone at once, before you click **Save** and even if you then cancel. Items that had it lose it. Board filters that used it drop it by themselves.

Members don't have **Project Settings…**, and the server refuses these changes from them. See [Roles and permissions](09-roles-and-permissions.md). To rename a project without opening the dialog, use **Rename…** in the project menu, described in [Projects and the sidebar](03-projects-and-sidebar.md).

## What is yours and what is shared

| Setting | Kept where | Who it affects |
| --- | --- | --- |
| Interface (Glass/Solid), Theme (System/Light/Dark) | This browser's local storage | You, in this browser. |
| **Display** menu (card fields, Backlog, density, Done lanes) | This browser's local storage (`openboard.display`) | You, in this browser, on every project. |
| **Sort** (the order of cards on the board and List) | This browser's local storage (`openboard.sort`) | You, in this browser, on every project. |
| Team page: Done period, collapsed sections, showing all rows | This browser's local storage (`openboard.team.<your name>`) | You, in this browser. |
| Sidebar hidden or shown | This browser's local storage (`openboard.sidebar.hidden`) | You, in this browser. |
| Folded Pinned, Modules, and Labels sections in the sidebar | This browser's local storage (`openboard.fold.pinned`, `.modules`, `.labels`) | You, in this browser. |
| **Filters** menu and the module or label filter | This tab's session storage (`openboard.filters.<project>`) | You, in this tab, per project, until the tab closes. |
| Text **Filter**, **Mine**, Board or List layout | Not kept | Reset when you reload. The text filter also clears when you switch projects. |
| Project theme, name, key, description, labels, modules, lanes, pins, project order, work items | The server | Everyone on the team. |

Browser storage belongs to the site, not to the link. If two people open their links in the same browser profile, they share the browser-side settings above. To clear them, clear this site's data in your browser settings.
