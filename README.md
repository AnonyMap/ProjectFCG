# ProjectFCG

A project scheduler for Linux, Windows, macOS and the browser whose scheduling engine follows Microsoft Project's rules. It also has a Jira-style board for teams that plan in sprints, and a risk register. It is free, open source (MIT) and saves to an open JSON format.

*FCG* stands for Fast, Cheap, Good: pick two.

![ProjectFCG: Detail Gantt with Task Path (driving predecessors in orange) and the Task Inspector](docs/screenshot.png)

> **About how it was made:** ProjectFCG was written with AI. The code is open, so you can read, test and audit it yourself. See [Built with AI](#built-with-ai) below.

## Install

Download the latest file for your system from the [Releases page](https://github.com/AnonyMap/ProjectFCG/releases).

**Linux (AppImage)**

- *With Gear Lever* (preinstalled on Bazzite): open the downloaded `ProjectFCG-…-linux-x86_64.AppImage` in Gear Lever. This adds ProjectFCG to the app menu, and *Check for updates* finds new versions by itself.
- *Without Gear Lever:*
  ```sh
  chmod +x ProjectFCG-*-linux-x86_64.AppImage
  ./ProjectFCG-*-linux-x86_64.AppImage
  ```
- **Requirements:** any distribution from 2022 or later (glibc 2.35+). It runs natively on Wayland and X11 and uses your system's graphics drivers. It doesn't need `libfuse2`; if FUSE isn't available, add `--appimage-extract-and-run`.

**Windows**

- Run `ProjectFCG-…-windows-x86_64.exe`. It's a single file with nothing to install.
- The file isn't code-signed, so SmartScreen will warn you. Choose **More info ▸ Run anyway**.

**macOS**

- Open `ProjectFCG-…-macos-universal.dmg` and drag the app to Applications. It runs on Apple Silicon and Intel, macOS 11 or later.
- It isn't notarized, so the first time you open it, go to **System Settings ▸ Privacy & Security ▸ Open Anyway**.

**In a browser, with nothing to install**

- **Online:** open [anonymap.github.io/ProjectFCG](https://anonymap.github.io/ProjectFCG/) in Chrome or Edge (add `?sample` for the sample plan). There's no account and no sign-in, and it's always the latest version from `main`. Your plans are opened from and saved to your own disk, and never uploaded: GitHub only serves the app. It needs a connection to start.
- **Offline:** download `ProjectFCG-…-web.html` and double-click it. It opens in Chrome or Edge straight from disk, with no web server and no internet connection. It's the whole app in one HTML file, so it works where installing software isn't allowed.
- **Saving works as on the desktop in Chrome and Edge.** Ctrl+S writes back to the file you opened (the browser asks once per file for permission to save to it), and **AutoSave** then keeps the file saved in the background a few seconds after each change. Unsaved work is also kept in the browser and offered back if the tab closes, and closing the tab with unsaved changes asks first.
- **Firefox and Safari can't write into files.** They don't have the File System Access API, so a web page can only hand them a download. There, each Save downloads a new copy and AutoSave can't keep a file up to date. Use Chrome or Edge, or the desktop app. In Brave, turn on `brave://flags/#file-system-access-api`.
- **What's different:**
  - Ctrl+N, Ctrl+W and Ctrl+T belong to the browser, so use File ▸ New.
  - Very large plans pause the page while they level.
- More detail is in [web/README.md](web/README.md).

**From source**

```sh
cargo run --release -- --sample
```

You need Rust. Building, testing and packaging are covered in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

**Command-line options**

| Option | What it does |
|---|---|
| `ProjectFCG plan.pfcg` | Open a plan |
| `ProjectFCG plan.mpp` | Import a Microsoft Project MPP14 file as a new plan |
| `ProjectFCG plan.xml` | Import a Microsoft Project XML file |
| `--sample` | Open a sample software-release schedule |
| `--sample-agile` | Open a sample with sprints, tickets and a backlog |
| `--self-test` | Check the scheduling engine without a window |

**Where it keeps things**

| What | Linux | Windows | macOS |
|---|---|---|---|
| Preferences | `~/.config/projectfcg/` | `%APPDATA%\ProjectFCG` | `~/Library/Application Support/ProjectFCG` |
| AutoRecover copies and crash reports | `~/.local/state/projectfcg/` | `%LOCALAPPDATA%\ProjectFCG` | `~/Library/Application Support/ProjectFCG` |

On macOS, read Ctrl as Cmd throughout this README.

> **Older versions:** the app was once called *Gantry* and then *Ganttry*. It still opens `.gantry` and `.ganttry` files and picks up their preferences.

## What it does

You describe the work: the tasks, how long each takes, what depends on what, and who does it. ProjectFCG works out the dates. It finds the critical path (the chain of tasks that sets the finish date), shows where people are overbooked, and keeps the plan up to date as work is reported against it.

It's built for people who know Microsoft Project, or who need its kind of plan, but don't have Project, use Linux, or want their plans in an open format. Plans travel to and from Project as Microsoft Project XML.

Its two additions to Project are:

- **A board for agile teams.** Sprints are bars on the Gantt chart, and the stories inside them live on a Kanban board. Schedule tasks can wait on stories, and stories can wait on tasks.
- **A risk register** that can follow the DoD or PMI rating rules, with a risk matrix.

## Features

### Scheduling (the engine follows Microsoft Project's rules)

- **Durations:** minutes to months, elapsed time (`3ed`) and estimates (`1 day?`).
- **Dependencies:** finish-to-start, start-to-start, finish-to-finish and start-to-finish, with lead, lag or a percentage lag (`3FS+50%`).
- **Constraints and deadlines:** Start No Earlier Than, Must Finish On and the others, plus deadlines.
- **Schedule from the start or from the finish:** start from a start date, or from a finish date that the plan works backward from.
- **Task modes:** auto-scheduled tasks are placed by the engine, and manually scheduled tasks are pinned where you put them.
- **Special tasks:** summary tasks, milestones, recurring tasks, and inactive tasks for what-if planning.
- **Working-time calendars:** for the project, for each resource and for individual tasks (24 Hours, Night Shift or your own), with holidays and exceptions.
- **Analysis:** critical path (one or several), total and free slack, negative slack when a date can't be met.
- **Explanations:** the **Task Inspector** says why a task starts when it does. *Task Path* highlights what drives the selected task.

### Splitting a task

Double-click a task and use **General → Split task**. For a four-day task, enter `1d + 2d` to pause for two working days after the first day of work. Enter `1d + 2d, 3d + 4h` to pause again after three days of productive work. Clear the field to join the segments. Moving the task moves the pauses with it.

The Gantt chart and PDF show separate bars. A pause frees the assigned people for other work, moves dependent dates and leaves the task's productive duration unchanged. Use working-time durations for split tasks. XML carries the first stop and resume dates. ProjectFCG also preserves the full pattern in XML comments, which other applications may discard.

### Master schedules and comparisons

- **Project → Insert project** embeds the selected schedule under a top-level summary. Repeat for each project, then use the Predecessors column or Link Tasks between their rows. Dates, cost totals and leveling are calculated together. The master owns the copies. There is no live link to the original files. Board tickets, risks and diagrams stay in their source plans.
- **Project → Update pool** reads resources from another plan. Matching names share one resource across the master. Inserting a project keeps the master's rates and calendars. Explicitly updating the pool replaces the matching definitions. Check for different people with the same name first. Undo reverses the import.
- **Project → Compare** opens an earlier revision and shows additions, removals and changes to dates, durations, links, constraints, critical status, assignments, progress and costs. Use **Copy report** to paste the result into a document. Compare revisions descended from the same file because matching uses task UIDs.

### Monte Carlo simulation

Open [the software release sample](https://anonymap.github.io/ProjectFCG/?sample) and choose **Reports ▸ Monte Carlo ▸ Run simulation**. You can also start from **Project** or the Risk Register. The sample has eight task estimates, a possible migration delay, an opportunity to reuse the design system and a chance of an app store delay.

- **Finish by** shows the percentage of trials that deliver by the end of your chosen day. **P80** is the earliest date by which at least 80% finish. Hover over the histogram for counts and cumulative percentages.
- Start with 1,000 trials and seed 42. Rerun with **Include linked risks** off to compare the same duration draws. The sample gives a P80 of January 21, 2027 with risks and January 12 without them.
- Under **Task estimates**, set a low and high percentage of remaining duration. The planned value is the most likely point in a triangular distribution. The defaults are 90% and 125%. Set both to 100% for a fixed estimate. Custom ranges are saved in the plan. Each drag adds one Undo step. Running trials leaves the plan unchanged.
- Each eligible task varies independently. Each open risk with a positive schedule impact is sampled once per trial using its probability or likelihood. The full delay applies to each linked eligible task. Opportunities shorten work and issues are certain. Closed and realized events are excluded. Keep these impacts out of the duration ranges to avoid counting them twice.
- The forecast uses start-scheduled projects, existing calendars, dependencies and leveling delays. It does not rerun resource leveling. The event comparison shows an association in the simulated trials. A rare event can have too few observations to give a reliable difference.

### Reports and change control

- **Reports ▸ Schedule Health** lists issues like missed deadlines, negative slack and missing actual dates. Choose a finding to go to the task.
- **Cash Flow** and **Capacity** show monthly costs and resource demand for up to ten years. Capacity is also on the Resource tab. **Portfolio** compares top-level phases or inserted projects. **Executive Report** summarizes status and priority actions. Copy a report into a status update without creating a file.
- **Project ▸ Scenarios** stores named copies in your ProjectFCG file. Compare the sample’s *Quality-first release* against the current schedule. Restoring a scenario is undoable and preserves the change register and other scenarios.
- **Project ▸ Change Register** tracks requests, owners, dates, scope and budget or schedule impacts. Try the sample request for a second performance test environment. Approving a request records the decision. Apply the scheduling changes separately.

### Working with several plans

- On desktop, choose **File ▸ New Tab**, then **Open** in the blank tab. Each plan keeps its own edits, undo history and recovery copy. If you move an open file, its old path stays reserved by that tab. AutoSave pauses when the file is missing or another tab owns the destination. Use **Save As** to choose a new path. In the web app, open another browser tab.
- **File ▸ Version History** on desktop lets you compare saved versions and available recovery copies with the current plan. Open a copy in a new tab and save it under a new name to keep both.
- **View ▸ Workspace Layouts** saves the view, columns and widths, zoom, sort order, outline and timeline settings, and standard filter under a name. Resource-specific and custom filters stay out of saved layouts.
- **File ▸ Custom Shortcuts** assigns an unused Ctrl+Shift letter (Command+Shift on Mac) to a command. The web app offers a smaller set of shortcuts to avoid browser commands. Layouts, shortcuts and report templates are personal preferences.

### Editing a block of cells

Select a task cell and extend the selection with Shift+click or Shift+arrow keys. **Ctrl+D** fills the selected editable columns down from the first selected row. **Ctrl+C** copies a cell range as tab-separated text, including a vertical range in one column. Ctrl+click adds cells in the same column. Ctrl+click in another column starts a new selection. To copy whole tasks with their internal links, select the row headers. Whole-task pastes stay within the source plan because task IDs and resource IDs are local to each plan. To transfer values between plans, copy a range of cells. To combine schedules, use **Insert Project**.

**Ctrl+X** cuts a cell range without removing the task rows. Cleared cells return to their defaults. If any column cannot be cleared, the whole block stays unchanged. Use the row headers to select entire tasks.

Use **Ctrl+V** to paste a spreadsheet block starting at the selection’s upper left. A single pasted row repeats across the selected rows. Clear sorting, grouping and filters before pasting extra rows at the bottom. If a value fails validation, the whole paste is cancelled. Undo reverses the block in one step.

### Sharing a schedule

- **File ▸ Open** reads the first worksheet of an Excel workbook (`.xlsx`) into an unsaved plan. Use **Export Excel** in the File tab’s Share group for a starter workbook. Include a `Name` or `Task Name` column. Individual names can be blank. Use durations like `2d`, completion values from 0 to 100 and one-based task row numbers in `Predecessors`. Keep the task rows consecutive and number the optional ID column from 1 in order. Exports include the project’s minutes per day, minutes per week and days per month. Keep these settings consistent across rows. Durations and dependency lags that would lose precision are written in minutes. The scheduler calculates finish dates before applying progress. Keep the native project file for board links, resources, calendars, baselines and other data outside the task table.
- **Export Calendar** creates an `.ics` file with active, non-summary tasks in local time. Split work exports as separate events around each pause. Ordinary saves, project title edits and date changes preserve event IDs. **Open copy** in Version History and **Save As** to a different path give the new plan its own IDs. If you move a file outside the app, reopen the moved file to keep its IDs. In browsers that download files, use **Save** for ongoing updates and **Save As** for a separate copy. Reimporting identical source files keeps the same IDs. A changed external file starts a new set of IDs, so use the native project for ongoing calendar exports. How repeat imports are handled depends on your calendar app. **Milestone Timeline** creates an SVG for presentations with milestones and tasks added to the timeline.
- **Reports ▸ Report Templates** lets you save a heading and a choice of executive, portfolio, cash flow, capacity and schedule health sections. Generate the report again to pick up changes to the active plan.
- **File ▸ Options** controls currency placement, decimal places, thousands grouping and custom number precision for this project.
- In **File ▸ Print**, turn on **Preview** to page through the PDF layout. Set **Rows per page** or choose **New page per phase**. Preview fonts can differ slightly from the PDF.

### Search

The title bar has **Tell me** for commands. **Search the plan** (Ctrl+E) opens beside it when you press Ctrl+E, and can stay in the title bar if you turn that on in Options. **Ctrl+F** is Find, as in Project.

**Search the plan (Ctrl+E)** finds tasks, tickets, people and risks by name, ID, ticket key or anything written in them:

- **IDs and keys:** "7" or "#7" is task 7, "APP-12" a ticket, "R-003" a risk.
- **Text:** words in notes, ticket descriptions and labels, assignees and risk statements count too.
- **People:** a person's name finds them first, then their tasks, tickets and risks.
- **Results** are grouped by kind with counts, best match first. Click a kind, or press Tab, to see only that kind.
- **Enter goes to it:** the task in the Gantt Chart (opening its summary, and clearing a filter that hid it), the ticket on the Board in its sprint, the person in the Resource Sheet, the risk in the Risk Register.
- **Shift+Enter opens it:** Task Information, the ticket, Resource Information.

**Tell me what you want to do (Alt+Q)** finds commands:

- **Your own words:** type what you want to do; you don't need to know the command's name or which tab it's on.
- **What it finds:** every ribbon command, plus every view, table, filter, group, sort and timescale.
- **Forgiving matching:** each action carries other words people use for it ("remove" finds Delete, "dependency" finds Link, "holiday" finds Change Working Time). Plurals, small typos and whole sentences ("how do I add a milestone") work too.
- **Each result shows** where the command lives and its shortcut, so you learn the faster way. Settings show whether they're on, and actions that can't run yet are greyed with the reason.
- **Before you type,** it lists your recently used actions and a few suggestions. When no command matches, it offers to search the plan for your words instead.
- **Keyboard:** ↑/↓ and Enter pick a result, and Esc closes the list.

![Search the plan: "lena" finds the person, her task and the risks that mention her](docs/item-search.png)

![Tell me: "add dependency" finds Link Tasks, with its ribbon location and shortcut](docs/search.png)

### Views

**Switching views:** the status bar has a button for each view, and **Ctrl+Shift+1** to **0** switch from anywhere, even mid-typing:

| Ctrl+Shift+ | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 0 |
|---|---|---|---|---|---|---|---|---|---|---|
| View | Gantt | Board | Calendar | Network | Task Usage | Resource Sheet | Resource Usage | Risk Register | Earned Value | System Diagram |

The Board tab is a workspace: it opens the board, and going back to the Task, Resource, Project or Format tab returns to the view you were on.

- **Gantt Chart, Tracking Gantt, Detail Gantt and Leveling Gantt**, with a Timeline above them.
- **Network Diagram** and **Calendar**.
- **Resource Sheet, Resource Usage and Task Usage**, with hours per day, week or month.
- **Board** (sprints, backlog, burndown, velocity, cumulative flow), **Risk Register** and **Earned Value**.
- **Tables:** Entry, Schedule, Tracking, Cost, Work, Variance, and Project's three earned value tables (Earned Value, Cost Indicators, Schedule Indicators), plus more than 20 insertable columns and custom fields (Text, Number, Flag, Date and Cost).
- **Built-in and custom filters, Group By, Sort, highlights, Find and Replace.**
- **Formatting:** bar styles, text styles, gridlines, timescales and Gantt chart styles, saved with the plan.
- **Themes:** six colour themes, light and dark mode (following the desktop), and adjustable text size and zoom.

### Resources and cost

- **Resource types:** work (people), material and cost resources, with rates, cost per use and maximum units.
- **Assigning:** type `Ana, Ben[50%]` in the Resource Names column, or use the Assign Resources window.
- **Work = Duration × Units,** with Project's three task types (Fixed Units, Fixed Duration, Fixed Work) and effort-driven scheduling.
- **Overallocation and leveling:** overallocations show in red. **Leveling** delays tasks until nobody is overbooked; big plans level in the background, with Cancel.
- **Costs** from rates, quantities and fixed costs, rolled up to the project total.

In **Task Information → Resources**, select a work contour to spread an assignment's hours across its productive time. Flat, back loaded, front loaded, double peak, early peak, late peak, bell and turtle are available. The non-flat shapes use eight weighted periods. Check Resource Usage for peaks that exceed capacity.

Set the overtime rate in Resource Information → Costs. Enter overtime minutes on the assignment in Task Information → Resources. For 480 minutes of work with 60 marked overtime, the cost uses seven regular hours and one overtime hour. This reclassifies time within the scheduled work and leaves dates unchanged.

### Tracking

- **Baselines:** 0–10, with slippage lines and progress lines.
- **Progress:** % complete, actual and remaining duration, and actual dates, with *Update Project* and *Mark on Track*.

### Earned value

Earned value is calculated the way Microsoft Project does it, at the status date and against the baseline you choose.

- **In PMI or DoD terms, or both:** PV, EV, AC (PMI); BCWS, BCWP, ACWP (DoD EVMS); or "PV (BCWS)" as Project shows them. Every column, report and dialog follows the choice (Options, or the Earned Value view).
- **Project's options:** the baseline earned value is measured against (Baseline or Baselines 1–10), and each task's method, % Complete or Physical % Complete.
- **DoD's discrete techniques too:** 0/100, 50/50 and level of effort, which set when value is planned as well as when it's earned.
- **Planned value is timephased like Project's.** A resource whose cost accrues at the start or at the end is planned then, and the rest is spread over the baseline's working time.
- **The figures:** SV, SV%, CV, CV%, SPI, CPI, BAC, EAC, ETC, VAC, TCPI, and TCPI to the EAC. EAC can be forecast four ways: Project's CPI formula, CPI × SPI, at the budgeted rate, or the scheduled cost (bottom-up).
- **The Earned Value view** (View or Project tab) has:
  - the S-curve of PV, EV and AC over time, with the EAC projected to the forecast finish;
  - every index at a glance, with a sentence saying where the plan stands;
  - a period report laid out like the DoD's IPMDAR / CPR Format 1: current period (a week or a month), cumulative to date and at completion, by outline level.

![The Earned Value view in DoD terms: the S-curve, the indices and a Format 1 period report](docs/earned-value.png)

### Agile board

- **Tickets:** stories, tasks, bugs, epics and sub-tasks, with story points, priorities, labels and links.
- **Sprints:** start and complete them, with a goal and committed scope. Columns are editable and can have WIP limits, and the board can use swimlanes.
- **Progress feeds the schedule:** a sprint's % complete comes from its tickets, and an epic can drive a Gantt task's % complete.
- **Releases (fix versions):** each has a projected date and can stand behind a Gantt milestone.
- **Jira CSV:** import and export.

### Risk register

- **One register** for risks, opportunities and issues. Each can be tied to tasks, resources, releases or the whole project, and tasks with open risks show an indicator.
- **No standard, or the DoD or PMI rules.**
  - **DoD** (RIO Guide 2023): *If … then …* statements, consequence rated separately for cost, schedule and performance, Accept / Avoid / Transfer / Control handling, and a burn-down of the handling steps.
  - **PMI:** cause → risk → effect statements, probability × impact scores, response strategies, triggers, contingency and fallback plans.
- **A 5×5 risk matrix,** with an arrow from each risk to its target rating. Click a cell to filter the register.
- **Every risk has** an owner, status, dates, cost and schedule impact and EMV, and the register exports as CSV.

![The Risk Register: a DoD register, the 5×5 risk and opportunity matrices, and a risk's If/then statement](docs/risks.png)

### System diagram (experimental)

Cost and schedule say whether the work is on time and on budget, not whether the thing being built will work. The system diagram maps what the project is building, and ties the work to its parts. Turn it on in **File ▸ Options ▸ Experimental features**, then open **View ▸ System Diagram**.

- **Freeform:** systems, subsystems, components, software, external systems, functions, groups and notes, placed anywhere. An element dropped inside a system, subsystem or group belongs to it and moves with it.
- **Interfaces** between elements (data, signal, power, mechanical, fluid, thermal, human), one-way, both ways or undirected, with a name. Drag a selected element's round handle onto another to connect them.
- **Tie the work to the parts:** Gantt tasks (a summary brings its subtasks), Board tickets (stories, epics, bugs) and risks. Their progress, lateness and ratings roll up into the element and into whatever it sits in. A System Elements column shows each task's parts.
- **Measures:** technical performance measures (range, weight, latency…) with a current value, a target and a threshold, more or less being better.
- **Health at a glance:** each element is on track, needs watching or is in trouble, from its late tasks, its worst open risk and its worst measure. Colour the diagram by kind, health or state (concept to fielded).
- The sample plan has a small diagram to explore.

![The System Diagram: the sample's parts coloured by health, with the API service's work, risk and latency measure](docs/system-diagram.png)

### Files and sharing

- **Native files:** `.pfcg`, which is readable JSON.
- **Microsoft Project MPP14** opens directly with File → Open on desktop and web. Review the import report and recalculated dates before saving to a new `.pfcg` file. No Java installation or upload is required. Use XML for older or unsupported files.
- **Microsoft Project XML** in and out. Project, ProjectLibre and other MPXJ-based tools open it.
- **Print or PDF:** the view as it is, on as many pages as it needs. Unicode fallback glyphs are embedded and searchable. Complex script shaping, right-to-left layout and emoji coverage are limited.
- **Copy Picture** of the view, and **CSV** export of the tasks or the risk register.
- **Desktop version history** keeps the ten previous distinct saves beside the plan, including AutoSave changes. For `Apollo.pfcg`, open `Apollo.pfcg.versions` and use File → Open on a timestamped revision, then Save As to restore it. These copies remain on disk after closing or deleting the original. They share the original folder's location, including network or synced folders. The browser uses AutoRecover only.
- **AutoSave** (File tab) saves a plan that has a file a few seconds after each change. It's on by default in the browser and off on the desktop.
- **Reliability:** AutoRecover, saves that can't leave a half-written file, and recovery from internal errors without closing the window. Ctrl+S, Ctrl+O, Ctrl+P and F12 work even while you're typing in a cell, and keep what you typed.

### Privacy: your plan stays on your computer

ProjectFCG never sends anything over the network. It has no accounts, no telemetry, no update checks and no cloud. Files go only where you save them: your disk, a USB stick, a NAS or a shared drive.

- **Desktop app:** it contains no networking code and links no networking library. A test fails the build if either is ever added.
- **Web version:** the page carries a Content Security Policy that forbids it any network access. A script inside it can't send anything anywhere, by `fetch`, form, image or WebSocket, and can't load anything from elsewhere. The browser enforces this, and the tests try each route and check it's refused.
- **Where copies are kept:** AutoRecover keeps unsaved work in your own user folder on the desktop (on Linux, `~/.local/state/projectfcg`), or in the browser's own storage on this computer for the web version. Saving removes the copy.
- **CSV exports are safe to open in Excel.** A name that starts with `=`, `+`, `-` or `@` gets a leading apostrophe. Otherwise a spreadsheet would run it as a formula, and a formula can send the sheet to a website. ProjectFCG removes the apostrophe again when it reads its own Jira CSV back.
- **Imported files can't reach out either:** Project XML entities that point to other files aren't read, and an "entity bomb" is refused.

| | |
|---|---|
| ![The board: issue types, epics, releases, burndown and velocity](docs/board.png) | ![Tracking Gantt: baselines, slippage and a progress line](docs/tracking.png) |
| The Board: a sprint's tickets, the backlog, burndown and velocity | Tracking Gantt: baselines, slippage and a progress line |
| ![Resource Usage with an overallocation in red](docs/usage.png) | ![The Network Diagram, critical path in red](docs/network.png) |
| Resource Usage: hours per day, overallocations in red | Network Diagram |

## How to use it

The idea that makes everything else make sense: **you don't type dates, you type facts, and the engine works out the dates.**

The facts are:

- how long each task takes;
- what each task waits for;
- who does it;
- what calendar they work.

Change a fact and every date that depends on it moves. Typing a date into an auto-scheduled task doesn't move it the way you might expect: it adds a *constraint* (Start No Earlier Than), as in Project. Use a link instead whenever there's a reason behind the date.

Start with `--sample` to see a finished plan, or **File ▸ New** for a blank one. A typical plan goes like this:

1. **Set the frame.**
   - **Project ▸ Project Information:** the start date, or a finish date to schedule backward from.
   - **Project ▸ Change Working Time:** working days, hours and holidays.
2. **List the work.** Type tasks into the table with a duration each (`5d`, `2w`, `4h`, or `1 day?` for a guess).
   - Indent tasks (Alt+Shift+→) to group them under a **summary task**. A summary's dates come from its subtasks.
   - A task with a duration of `0d` is a **milestone**.
3. **Link the tasks.**
   - In the Predecessors column, type `3` (starts after task 3 finishes) or `3SS+2d` (starts 2 days after task 3 starts).
   - Or select tasks and press Ctrl+F2, or drag from one bar onto another.
4. **Read the schedule.**
   - **Format ▸ Critical Tasks** shows the tasks that set the finish date. Any delay to them delays the project.
   - **Slack** is how far a task can slip before it does.
   - **Task ▸ Inspect** explains any task's start date, and offers fixes.
5. **Add people.**
   - Add them in the **Resource Sheet**, then type their names in the Resource Names column.
   - Adding a second person to an effort-driven task shortens it. Someone booked on two things at once turns red.
   - **Resource ▸ Level All** delays work until nobody is overbooked.
6. **Save a baseline** (**Project ▸ Set Baseline**) once the plan is agreed. It's the yardstick that progress and slippage are measured against.
7. **Track progress.**
   - Set a status date, then enter % complete or actual dates (Task ▸ Update Tasks), or use **Project ▸ Update Project** for many tasks at once.
   - The **Tracking Gantt** shows actuals against the baseline.
   - The **Earned Value** view says whether you're ahead or behind on time and money, and by how much it will end over or under budget. Pick PMI or DoD terms there.
8. **Share it.**
   - Save as `.pfcg`, or **File ▸ Save as XML** for someone using Microsoft Project.
   - **File ▸ Print** gives a PDF.

**Teams working in sprints:**

- Mark a task as a sprint (**Board ▸ New Sprint**), then plan stories into it on the **Board**.
- The sprint stays one bar on the schedule. Its tickets don't each become a row, and its % complete follows the stories that are done.
- A schedule task can wait on a story: type the story's key, such as `APP-12`, in Predecessors. It then follows the end of whichever sprint that story is in.

**Risks:**

- In **View ▸ Risk Register**, choose a standard (or none) and add risks.
- To tie a risk to a task, right-click the task ▸ *Add Risk for Task*.
- The matrix shows where risks sit and where their handling should take them.

**Can't find something?** **Ctrl+E** searches the plan, and **Alt+Q** finds a command from your own words.

Undo (Ctrl+Z) covers every edit. **F1** lists all keyboard shortcuts, which are Project's: Insert adds a task, F2 edits a cell, Shift+F2 opens Task Information, and F9 recalculates.

## Development

**Technology**

- Rust, with the [egui](https://github.com/emilk/egui) toolkit over OpenGL. It's one native binary with no runtime to install.
- About 40,000 lines of application code and 11,500 lines of tests.
- Libraries include date handling, JSON, XML, MPP parsing, fonts, PNG, the window and file dialogs.
- **It makes no network connections.** The only other programs it ever starts are your desktop's theme setting reader (to follow light/dark mode) and your PDF viewer (to print).

**Structure.** The scheduling engine (`src/*.rs`) is a library with no user interface: calendars, the critical-path scheduler, resources and leveling, tracking, the board, risks, and file formats. The desktop app (`src/app/`) sits on top of it. That separation is what lets the tests drive the engine directly and the real interface without a window.

**How correctness is checked.** The release workflow runs the automated test suite.

- **Hand-derived expectations:** scheduling tests whose dates were worked out by hand from Project's rules.
- **Reference implementations:** the fast calendar arithmetic and the fast leveler are compared with slow, obviously-correct versions on thousands of random cases.
- **Randomized invariants:** links are honoured, slack matches the critical path, undo and redo are exact, and saving then loading changes nothing.
- **Interoperability:** Project XML is checked against the schema's element order and cross-checked by a second, independent XML reader (MPXJ).
- **Fuzzing:** thousands of damaged files, random edits and random clicks, in every view, must never crash or hang.
- **Headless UI tests:** the real interface is driven through keystrokes, clicks and drags.
- **Reviews:** since 0.6, every version has had a separate review pass over its new code, and every confirmed bug got its own regression test.

**Where it differs from Project.** Some choices were deliberate, such as JSON files instead of `.mpp` and the leveling heuristic. Each is recorded with its reasoning in [docs/DECISIONS.md](docs/DECISIONS.md).

Known gaps:

- MPP14 import is read-only. Baselines, custom fields, complex calendars, fixed costs and timephased edits may be missing. Export XML to exchange plans with Project.
- leveled dates can differ from Project's on the same plan;
- the Windows and macOS builds are unsigned.

**More detail:**

- [docs/CHANGELOG.md](docs/CHANGELOG.md): what each version added, and the bugs found along the way.
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md): building, the release workflow, the full test inventory and the source layout.
- [docs/DECISIONS.md](docs/DECISIONS.md): every design decision and why.

Issues and pull requests are welcome. A crash report (in the `crash-reports` folder next to the AutoRecover copies) is the most useful thing to attach to a bug; it never contains your plan.

## Built with AI

ProjectFCG's code, tests and documentation were written by an AI model (Anthropic's Claude, working in Claude Code). A human maintainer directs it: they decide what gets built, try each release on their own machine, and choose what is merged and released.

What that means for you:

- **Everything is open.** The application source is MIT licensed. See the [third-party notices and reader source](docs/licenses/README.md) for dependency terms. You can read it, build it yourself instead of trusting a download, and use or change it however you like.
- **The checks were automated, and largely AI-run too.** The test suite, the fuzzing and the code reviews described above catch a great deal, and every finding is pinned by a test you can run. But the reviews were also done by AI, so they are not a substitute for an independent human audit. If you rely on ProjectFCG for something that matters, verify its numbers against your own expectations, as you would with any new tool, and report anything that's off.
- **Your data stays yours.** Plans are plain JSON files on your disk, and the app makes no network connections. Both claims are easy to check in the source.

## License

MIT. See [LICENSE](LICENSE) and [third-party notices](docs/licenses/README.md).
