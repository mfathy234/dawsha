# Changelog

Changes to Dawsha from 2.0.0 on. Dawsha 1 has its own notes in the changelog at the root of the repository.

## [2.3.1] - 2027-01-01

### Fixed

- **Codex sessions show Working while they work**, also with the lines the newest Codex draws round its message box. With them the status was never seen.
- **Session tabs** after a chat that has another agent in the background show the right session again. The last tab was an empty outline, and the ones before it could show another session's state.
- **Links to files** that an agent prints open with Ctrl+click, also when the name is not a path or is broken over two rows. Codex puts the full path behind such a name, and it was not used.
- **A file link clicked while Files shows another project** opens that file. Nothing happened before.
- **The header of a table** can be read on glass themes such as Crystal. It was white on white.
- **A long value in the last column**, such as a Redis value, uses the free room beside it.
- **Discover local databases** finds a Redis server on its usual port.

## [2.3.0] - 2027-01-01

### Added

- **Dawsha for macOS**, 12 or later, with one download for Apple silicon and one for Intel. It is the same app: sessions, chat, Files, Databases, HTTP, the browser, the Workshop and the phone page. Shortcuts use Command, and Control stays for the terminal. Saved passwords and logins are encrypted with a key kept in your login keychain. Notifications, opening at login, the `dawsha-native` command and updating from inside the app work as on Windows.
- **Opening it the first time:** Dawsha is not notarised by Apple, so macOS blocks it once. The README and the website show how to allow it.
- **Not on a Mac yet:** the menu bar icon, starting hidden, and Snap.

### Fixed

- **Debugger downloads** from Settings work again. They stopped at the first redirect.
- **A statement that ran** no longer looks failed when only the query history could not be saved. The result says so instead.
- **Taking a project off a database** also ends what its running sessions were allowed. A session you had already let read the database could go on reading it.
- **Long Redis values** are refused before they are read, for every command that reads strings or hash fields by name. Only `GET` was checked, so `MGET`, `HGET` or `GETRANGE` could fill the memory.

## [2.2.1] - 2026-12-31

### Added

- **Redis** in Databases and beside the terminal. Browse the keys of each database, filter them with a pattern such as `session:*`, open a key as rows, and change, add or delete its values. A save keeps the key's expiry time, and writes nothing when the value changed on the server after you opened it. You can also run one Redis command at a time; commands that can stall or empty a server are refused.
- **Edit a row** with the pencil beside the bin, on the row under the pointer. A connection that is read only says so where Add row stands: press **Read only** to allow changes, after a question that names the connection.
- **Agents**, when you add or edit a database: **Off** hides it from every agent, **Ask first** asks you the first time a session reads it, and **Allowed** lets the agents of this project read it without asking. Sessions are told the names of your databases when they start. Agents still never see a password and never change data.
- **The Workshop** shows the model each agent and helper runs on.
- **Ask which account** a new Claude session uses, in Settings > Accounts > New sessions. Starting one from the New session menu, the sidebar or a project then shows your accounts first. It is off until you choose it, and it is there once you have more than one account.
- The **New session menu** says which account Claude Code starts on, once you have more than one.

### Changed

- **New logo:** a bar and a terminal prompt in green glass that together form a D, with a glowing cursor. It is on the app, the taskbar, the tray, the installer and the website.
- **The account in a session's header** is a button now: press it to choose another account for that session. The list says which account follows a switch, which ones are only for this session, how used each one is, and why a working session cannot move yet. It looks like a control, no longer like a status.
- **An account has one icon:** the round initial of the top bar also stands in a session's header, on its row in the sidebar and in the lists where you choose an account. Pointing at a session in the sidebar says which account it runs on.

### Fixed

- **Codex sessions show Working while they work.** The status was missed in a narrow pane, with a second column open beside the conversation, under a long list of queued messages, or when the timer was not shown.
- **Limits in the top bar** and the **accounts to switch to** under them light up under the pointer, and the account in use is marked. Neither showed that it could be pressed.
- **A session on its own account** no longer asks you to sign in to an account you already saved in Dawsha. It uses the saved login, and when Claude renews that login, every place that uses it gets the new one. An account whose saved login stopped working still asks.
- **Escape** in a list opened from its own button, such as the "+" beside a pane's tabs, closes the list. It opened the whole "…" menu.
- **A session's title** keeps its room beside a long account name. It was cut to "1 · …".
- **Saving a SQLite connection** without changing it no longer takes away the agents' permission to read it.
- **A database pointed at another place** goes back to asking before agents read it, unless you allow it again in the same edit.

## [2.2.0] - 2026-12-31

### Added

- **Planning room:** every open Orchestrator run gets a room in the Workshop, with a board of Waiting, Working, Checking and Done. A helper carries a card when its task really moves. Agree to the plan, answer a question or review the result from beside it.
- **The board in your Workshop office** shows real tasks in words: the open items of the project's Board, your own tasks from Notes, or your agents. Press E in front of it, or click it from above, for the next page.
- **White office:** agents with nothing to do chat at the coffee cart, look out of the window and stretch at the desk, and go back the moment they get a message. Less motion turns it off.
- **Spacing** in Settings, Terminal: Compact, Normal or Roomy rows, in every theme. Roomy gives lined paper the rows it had in 2.1.2.
- **The day in 30 seconds:** play back what your agents did today or on an earlier day, from Home or the command palette. Dawsha keeps names, projects, states, times and merged pull requests on this PC for 30 days, never messages or commands. Stop or delete the record in Settings, Sessions.
- **Flat Workshop:** the same rooms and agents on a plain page, with Allow, Deny, tasks and helpers. Choose it with View, 3D or Flat. It shows every open session, and a PC that cannot draw the 3D view gets it by itself.
- **Two agents, one file:** when two sessions change the same file in the same folder, both say so, in red only when they touch the same lines. Press the warning to see both changes or ask the other agent to wait. Turn it off in Settings, Sessions.

- **Ask on the side:** put a quick question next to a working session, from the session's menu. The answer comes from a copy that knows the same conversation, reads files only and changes nothing. The session never sees it, unless you press "Add to the session", which puts the answer in your message box and doesn't send it.
- **One task, several agents:** in New session, give the same task to two or three agents, each in its own copy of the project. Compare what they changed, how long it took and what it cost, then keep one. Nothing is merged for you. Removing the others asks first, names every folder and leaves out one with unsaved work or an open session.
- **Quote a reply:** select words in a chat answer and press Quote to answer exactly that part.
- **Snap a window:** press Ctrl+Alt+S in any program and a picture of that window goes into your message, not sent. Off until you turn it on in Settings, General. A window that forbids pictures is never pictured.
- **Review guide:** for a pull request with three or more files, an agent puts the changes in an order that is easy to follow and says what to look at. Tick the steps as you go. It can be wrong, and it says so.
- **Finished sessions** move into their own group in the sidebar once their pull request is merged or closed and they have been quiet for an hour. Turn it off in Settings, Sessions.
- **Park a message:** put a half-written message aside and take it back later, from the message box.

### Changed

- **White office:** every agent wears a larger badge with the logo of Claude, Codex or Antigravity, so you can tell them apart from across the room.
- **White office:** hands have separate fingers.
- **Workshop:** the toy hammer is a wooden bat now. Press R to change between it, the slipper and the pistol.
- **White office:** nobody wears a headscarf any more. A session whose person did gets another look.
- **Notebook:** rows of the lined terminal are closer together, so about 30% more fits on the screen. The text keeps its size.

## [2.1.2] - 2026-12-30

### Added

- **Front page,** a new theme in dark and light: a newspaper, with headlines, ruled columns and your numbers in solid ink.
- **Pixel,** a new theme: an old game console, violet by night and green by day, with stepped corners and energy bars.
- **White office,** a new look for the Workshop: white walls, green carpet and old terminals, and in it every agent is a person. They type, raise a hand when they need you, drink tea, talk round a table and walk over when you call everyone. The other looks keep their little figures.
- **Each project's icon in the Workshop,** hung in its rooms like a company's sign. A project without an icon shows its letters.
- **Keep all** in Notes, Knowledge: one button keeps every fact the agents suggested that you see in the list.
- **Lettering** in Settings, for the handwritten and the two new themes: the theme's own, or printed. Handwriting can also be neat or round.

### Changed

- Notebook, Chalkboard and Cork board: a calmer top bar, folded sidebar and session tabs.
- In the Workshop, an agent with nothing to do goes for tea after a few seconds instead of two minutes.

### Removed

- The themes GitHub Light, Paper, Nord and Mocha. If you used one of them, Dawsha opens in a similar theme.

### Fixed

- A project icon that is a link to a network share is no longer followed.

## [2.1.1] - 2026-12-30

### Added

- **Notebook,** a new theme in dark and light: lined paper, a blue pen, a handwritten interface and a spiral down the left edge. In Settings the spiral can be turned off, and the terminal can be plain, lined, or lined and handwritten.
- **Chalkboard,** a new theme: chalk lines on slate in a wooden frame, and a white board with markers on its light side.
- **Cork board,** a new theme: sessions pinned to cork, tasks on sticky notes, and a red string from the session you work in to its In this chat panel. In Settings the frame of both boards can be turned off.
- **Copy a picture** from Tried in the app: a button on each picture and in its large view, or Ctrl+C while it is open.
- **Full screen for pictures** in Tried in the app: press a picture or F and it fills the window. Zoom with the wheel or + and -, drag to move, and switch between before and after at the same place.
- **Your office in the Workshop:** press **Call everyone**, or E at the bell on your desk, and every agent walks in and lines up. They step up one at a time, those that need you first, with their real terminal beside them. It is only for show: nobody's work stops, and those at work bring their laptops.
- **Huddles in the Workshop:** an agent with helpers stands round a table with them while they work, and sits down at its desk again when they are done.
- **A toy pistol in the Workshop:** press R for it, beside the hammer and the slipper. Its foam darts hit an agent across the room, or stick to the wall. Only for show, and never at Mar3y.
- **Notes in the Workshop:** when an agent adds a note or a task, it writes a sticky note that flies up and hangs under its shelf.
- **A helper's card** in the Workshop reads like a terminal: what it says, each command or file, and the start of the result.
- **A Claude account for one session:** choose an **Account** in **New session** or **New chat**, and that session runs on it while your others stay on the main account. Two sessions can work on two accounts at the same time. You sign in once per account, in its first session; this sign-in is separate from the one used for switching.
- **Each Claude session shows its account** in its header, in the account's colour, with the email, plan and limits when you point at it. A session that needs a sign-in, or is signed in as someone else, says so.
- **Move one session** to another account from its **…** menu, under **Account…**. Dawsha asks first, because the other account gets the history. The conversation goes on in a copy and the original stays where it was.

### Changed

- **Much lighter with long sessions:** Dawsha no longer adds up everything hundreds of helpers did every few seconds, and no longer opens session files again that did not change.
- **Looking around** in the Workshop: once you are inside, just move the mouse, with no button held. Click hits, Esc leaves. From outside, drag with the left or the right button. It is smooth and no longer ends at the edge of the screen. Walking starts and stops softly, and you go in again where you last stood.
- An agent stays at its desk while you type to it or have its terminal open, and goes for tea only after two minutes without work. It is back at its desk within a second or two.
- Names in the Workshop no longer cover each other.
- Switching accounts leaves sessions on their own account alone, and a limit on such a session no longer counts for the main account.
- An account cannot be removed while a session runs on it. Removing it also removes its sign-in for sessions; your conversations stay.

### Fixed

- **The mouse** can no longer leave the window while you look around in the Workshop, however fast you move it.
- A long folder path no longer runs out of the **Start in a new worktree** window.
- **In this chat** keeps the tab you left it on for each session, also after a restart. Before, a tab picked in one session was open in all of them.
- **Settings** keeps its place: when a theme brings or takes away settings above the one you press, when you change the window's frame, and when a session starts to need you.
- **The tea cart** in the Workshop no longer blocks the corridor.
- The view inside the Workshop no longer keeps turning after you switch to another window with the mouse button down.
- A session shows **Needs you** when Claude asks what to do with a conversation that belongs to another account. It showed **Idle**.

## [2.1.0] - 2026-12-29

### Added

- **Workshop,** a new page: your projects as rooms in a small 3D building, with every open agent at a desk. What you see is real: who works, who needs you, who is done, and the helpers that share a lead's room.
- **Tasks over each agent:** in the Workshop, how many tasks of its list are done, with a bar.
- **Walk inside** the Workshop: look around, jump, pet Mar3y, or throw a slipper at an agent. A hit is only for show and never interrupts the work.
- **An agent's terminal in the Workshop:** press an agent's name, or walk up and press E, and its real terminal opens. Read along, type, or answer a question there.
- **Looks for the Workshop:** Night market, Space station, Beach hut, Tree house and Old library, beside the first one. Put it in a city, snowy hills, a desert, the sea or space, by day or by night. You see it through the windows too.
- **Two companions:** choose a second one in **Customize**. The two sit side by side and now and then play a little scene: they love, bicker or fight. Nobody gets hurt, and they stop at once when a session needs you.
- **Seven new themes,** each in dark and light: **Blossom**, **Eclipse**, **Reef**, **Dusk**, **Glacier**, **Fold** and **Crystal**. Reef, Dusk, Glacier and Fold bring their own colours for the terminal and for SQL. Crystal is clear glass over soft colour.

### Fixed

- **The companion's news after opening the app** no longer tells you about workers that finished long ago, counts workers of a closed session, or makes up how long something took.

## [2.0.10] - 2026-12-28

### Changed

- **Settings** is easier to find your way in. It has a menu of icons and groups that fold, larger titles, and an icon on most settings. What was one long list in **General** is now in **General**, **Sessions**, **Terminal** and **History and recordings**. Your settings are unchanged. You choose a theme on the page itself; the separate theme window is gone. The command palette's shortcut is in **Keyboard shortcuts**, and **Your layout** moved from **Agent status** to **Sessions**.
- Some settings have clearer names, such as **Launch at startup** and **Prevent sleep during agent activity**. The search still finds them by their old names, and Enter goes to the first setting found.

### Added

- **Reset defaults** in **General**, **Appearance**, **Notifications**, **Sessions** and **Terminal**. It names what will change and asks first. It never touches logins, permissions, saved prompts, highlight rules or recordings.
- **PlantUML path** has a **Browse** button, and typed paths have **Clear**.

### Fixed

- **Keyboard in Settings:** Tab and the arrows now always scroll to the setting they are on. A page you open starts at its top.
- A wrong path or number in Settings is now marked in red with the reason under it. A setting that could not be saved says so over the page, wherever you have scrolled.

## [2.0.9] - 2026-12-28

### Added

- **What it costs:** Usage shows what your sessions cost, by day, session and release, and what the money went on. Choose an amount and Dawsha warns you when a project passes it. A warning never stops a session.
- **Releases,** a new tab in **Work:** see whether a pull request is ready, choose the version, edit the notes, and press one button. Dawsha merges, tags and publishes, then checks the files. It always asks you first, and a stopped release waits for you.
- **Switch at a limit:** when an agent reaches its limit, another one can go on from its notes. Choose the order, or be asked each time. The new agent never gets more permissions than the one it replaces.
- **Clean up,** a new page in **Tools:** old worktrees, merged branches and build folders, with their sizes. Anything with unsaved work or an open session is locked, and the last question names every folder.
- **A mockup beside the real screen:** attach a mockup to a picture in **Checks** and Dawsha marks what differs. Send the differences back, or say it looks right.
- **Draw on a picture** in Checks, pin comments on it and send them to the agent. Browse the pictures with next and previous, and remove one or all of them. A chip says whether each one is a **Mockup** or **Real**. Press outside an open picture to close it.
- **While you were away:** Home shows what needs you, what went wrong and what is done since you left. Allow a command from there only when all of it is shown.
- **The companion tells you** when a worker, a job or a release finishes, when something fails and when an agent has a question. Choose what it tells you, or use the top bar, in **Settings**, **Appearance**.
- **Three new themes,** each in dark and light: **Harbor**, **Hearth** and **Aurora**.
- **Tools for your agents:** a new MCP server lets a session read costs, releases, limits, clean-up and what happened while you were away, for its own project. It can suggest, never release, delete or approve. Each tool has its own switch.

### Changed

- **Animations** across the app share one soft movement. Less motion turns them off.
- **Small screens:** on a laptop, pages that don't fit in the sidebar go into **More**, so your projects stay in view. Files leaves more room for the editor.
- **Clean up worktrees** also keeps a worktree when a file Git ignores, such as `.env`, exists nowhere else.

### Fixed

- **Notes in In this chat:** when a suggested fact is waiting, one press opens it. The button of the session stays lit while Notes is open.
- **The number beside Notes** counts suggested facts in all projects. Pressing it now opens the project that has them.
- **Allowing a command:** where only part of a command can be shown, Dawsha offers Deny and Open, not Allow.
- **Services:** the column titles stand over their values.
- **What is slow:** hooks whose name the agent does not log show their number, and the page says where hooks come from.

## [2.0.8] - 2026-12-28

### Added

- **The Orchestrator has its own page** in the top bar, with three parts: **Inbox**, **Running** and **Last night**. Running shows a run as a line, from the plan to the finished branch, and what each task is doing.
- **Inbox:** things to work on, gathered from failed checks and builds, pull request comments, stories assigned to you, and your notes and tasks. Turn off any you don't want. Choose one to write a goal from it. Nothing starts until you agree to the plan.
- **Try it:** once a task passes its checks, its agent opens your app, tries what it changed and leaves a picture.
- **Break it:** when everything is built, two other agents try to break it. Each problem they show gets its own fix, only in the files you already agreed to, with a test that guards it.
- **Weeding:** for work that runs at night, small clean-ups after the work is done. Each one waits for you to keep or drop it. It is off until you turn it on.
- **Orchestrator tools for your own sessions:** a new MCP server lets an agent read and add to the inbox, look at runs and draft one. It cannot start a run or agree to a plan.
- **Pictures of the work, in the Checks tab.** Turn on **Tried in the app** for a project, and after a change its new sessions open your app, try what they changed and leave a picture of each result. Open one to see it before and after with the steps the agent took, then press **Looks right** or send it back with a note. It is off until you turn it on, works with Claude and Codex, and is made for websites. The pictures stay in memory on this PC and go when Dawsha closes.

### Changed

- **Project icons in the folded sidebar** are smaller. Choose Small, Medium or Large in **Settings**, **Appearance**.

### Fixed

- **Session info:** with it on, Claude sessions show their context and cost. The script it installs was cut short since 2.0.0 and never ran. Dawsha repairs it when it starts.
- **Missions:** a draft can be aborted too. Before, only a mission that had started showed the button.
- **Waiting for helpers:** a Claude session that waits for its background agents shows Working. Before, it could show Idle or Done while they worked.
- **Start an Orchestrator:** the goal box has the cursor when the window opens.
- **An Orchestrator run after a restart** no longer leaves a second, idle Orchestrator session beside it.
- **Clean up worktrees** leaves the folders of a run alone until the run is over. A paused run's folders were offered for clean-up.
- **Agents of a run, and agents that try your app,** are told to stop only the programs they started themselves, never whatever uses a port.

## [2.0.7] - 2026-12-27

### Changed

- **One bar instead of two:** the Windows title bar is gone. Minimize, maximize and close stand at the end of Dawsha's own bar, in both frames, and you move the window by the bar's free places. Snapping, double-click and the right-click menu work as before. To have the Windows title bar back, turn off **Window buttons in Dawsha's bar** in **Settings**, **Appearance**.

### Fixed

- **"workspace could not be read and was kept"** no longer shows at each start once you have resized split terminals. Nothing was wrong with the settings.

## [2.0.6] - 2026-12-27

### Added

- **Lantern**, a new theme, dark and light: glass cards over a soft light that changes with your sessions. Choose its main and second colours, or turn the glass and light off, in **Settings**, **Appearance**. After the update Dawsha offers to try it, and you can go back with one click.

### Changed

- **Home** opens with one line saying what needs you, and with your companion beside it. The charts have softer bars with round tops, and limits turn to the warning colour only when they are nearly full.
- **Icons** across the app are redrawn as one set, in the style of the Settings icon.
- **Your companion's card** on Home shows only its picture and what it says. Its name, mood and coat are in its right-click menu.

### Fixed

- **Slow chats in projects with many new files:** Dawsha read every untracked file again every five seconds to count its lines. It now reads a file again only when it changes.

## [2.0.5] - 2026-12-27

### Added

- **Mar3y**, a new companion: a white cat with one green eye and one blue eye, who treats the window as his sofa. Right-click him to rub his belly or hand him the remote, a cup, a box or a ful sandwich.
- **Choose a server and database quickly:** in the database pane beside the terminals, click the name at the top. Every saved server is there with its databases, and typing finds one. Other servers connect only when you open them. PostgreSQL servers can switch database now too.
- **Choose how many facts a session may suggest** to Knowledge: 5, 15, 30 or no limit, on the MCP page.

### Changed

- **In this chat** has its icons back: a picture on each tab, the number tiles at the top, and a coloured card for each list, as before 2.0.4.

### Fixed

- **The pull request of a session**, with **Fix CI** and merge in its menu, shows as soon as the session opens one, also when it works on a branch in another folder or its terminal hides the link.

## [2.0.4] - 2026-12-26

### Added

- **Diagrams in notes:** add a sequence or flow diagram from simple rows, and the picture follows as you type. Or write it as Mermaid text, which also draws state, table and class diagrams. Copy the picture or save it as SVG or PNG.
- **Hand drawing in notes:** draw with a thin or thick pen in four colours, add boxes, lines, arrows and words, and erase, move or undo. Agents can read the drawing's name and the words in it, and cannot change or remove it.
- **Add to notes:** keep a diagram from a chat in one of your notes.
- **Hide the pages you do not use:** right-click a page, or open **Settings**, **Appearance**, **Pages**. Hidden pages wait under **More**, keep working and still open from search. A new install starts with Home, Sessions, Notes, Files and Work; you keep every page until you hide one.

### Changed

- **Faster:** Dawsha starts a little sooner, what you type shows sooner in a terminal, and a long chat opens sooner the first time.
- **Mini window:** a card for each session, with what it is doing, its progress, and the question with **Allow** and **Deny** inside the card. Sound is now in its options menu.
- **In this chat:** tabs in one row, one line of counts, plain sections, and one line for what is still empty.
- **Your companion** has its own seat at the foot of a pane and no longer covers links or the message box.
- **A database that cannot connect** takes one row with **Retry** and **Details**, not a whole column.
- **Names of sessions** have more room in narrow panes: the to-do and expand buttons are in the **⋯** menu there.
- **Sessions** comes before **Notes** in the top bar.
- **Diagrams** in chats and file previews use your theme's colours and font.

### Fixed

- **Add** on the Notes page works with an empty box, and opens a new note or task to fill in.
- **Every project** you added can be chosen on the Notes page, not only the eight most recent.
- **SQL Server** connects through `localhost`, and tables show every kind of value. When a server refuses the connection, the message says what to check.
- **PostgreSQL and MySQL** tables show more kinds of values.
- **A question from Claude Code** shows as **Needs you** again. Its newest version words the question screen differently, and the session looked finished.
- **Allow and Deny cards** show the command itself again, with every line of it, and not only the agent's description. When a command is too long to show whole, the card offers **Deny** and you open the session to allow it. The same goes for the notification on your phone.
- **Highlighted lines:** "no error" and "0 failed" are no longer marked in red.
- **Remote access** opens its tunnel again. It could not read the address that newer versions of Cloudflare's program print. With a PIN email set, the link now also stays the same instead of being replaced again and again. The link is ready in a few seconds, and your phone lists running sessions by their names.
- **The PC no longer goes to sleep** while an agent waits for a command it left running in the background, for up to two hours.
- **Diagrams** no longer have dark specks at the corners of their boxes, and their words are easier to read in dark themes.

## [2.0.3] - 2026-12-26

### Added

- **Orchestrator:** give a project a goal and Dawsha plans it, splits it into tasks and lets agents work on up to three at once. Nothing runs until you agree to the plan. Each task works in its own copy of the project and may only change the files in its plan. Your checks run after each task, and failed work goes back once, then to a stronger model. Finished tasks collect in one branch, and nothing is merged without you. Start it from the project's menu.
- **Questions between agents:** agents ask the Orchestrator, and it answers from your rules or asks you. Your answer can become a rule.
- **Tonight:** a run can work from 23:00 to 07:00, carry on after a usage limit, and leave a report for the morning. Follow it, answer or pause it from your phone.
- **Notes and tasks:** write your own, for one project or for everything, and link them to a session. They are on the **Notes** page and beside each chat. Agents can read and add to them, never delete them, and never see the ones you hide.
- **Knowledge for every session:** short facts about a project, given to each new Claude Code session and found by any session when it needs them. Add them on the **Notes** page or beside a chat, keep a sentence from a chat or a note, or ask a session what it learnt. Agents can suggest facts, and only you can keep, change or delete them. Turn it on or off for each project and agent on the **MCP** page, and choose which projects may read another's facts. Codex sessions get the same tools. Everything stays on this PC.
- **Database beside your terminals:** open a table or write a query next to your sessions, select rows and put them in a terminal. Open it from the arrow beside **New session**.
- **Databases for agents:** ask an agent to show you data or write a query, and it appears in the database pane beside your terminals. You are asked before a session first reads a connection. Agents run reads only: a query that could change data waits for you to press Run.
- **Search in every chat:** find what you or an agent said, in any session, and open it there. The index stays on this PC and leaves out passwords and keys it recognises. Turn it off in Settings, General.
- **What is slow:** a page that shows what your agents wait for and what uses the processor, with a fix beside it where there is one.
- **MCP servers:** Dawsha's own servers show their tools on the MCP page, with a switch for each.
- **Six themes that are easy on the eyes:** Fog, Stone, Rain and Linden for light, Slate Paper and Carbon for dark.
- **Plan:** a session with a plan shows a link that opens it.
- **Go to PR:** the pull request label has a button that opens it in your browser.

### Changed

- **Weekly limits** are back in the top bar, beside the five-hour ones, each with its name.
- **In this chat:** the **Session** tab is gone. **Compact** and **Clear the conversation** are in the session's **⋯** menu.
- **In this chat** can be made wider or narrower by dragging its edge.
- **Checks** says what it does and offers the commands it finds in the project.
- **A quiet session** is marked when a working agent has written nothing for 10 minutes.
- **Changing data by hand:** Dawsha checks each query by the rules of the database you are connected to, and asks before anything that could change data.

### Fixed

- Minimising the window no longer shrinks every terminal. Agents kept redrawing themselves each time, and the Mini window showed working sessions as Idle.
- **A new session** keeps the view you chose, for example In this chat, instead of switching to the grid.
- **File links** with spaces in the name can be clicked.
- **To-do lists** no longer show a step as running when the agent has stopped.
- **Going back to Sessions** from Files or a review keeps your layout, also with one pane enlarged.
- **The companion** shows the normal arrow when you point at it.

## [2.0.2] - 2026-12-25

### Fixed

- **To-do lists** show again in **In this chat**, with their progress on the session's tab and in the Mini window.
- **In this chat:** pull requests, artifacts and the other lists show only what the session really made or used. Long sessions fill in step by step instead of after a long wait.
- **Panes** come back in the same places, with the same sizes, tabs and names, after you close and open Dawsha.
- **A session you never wrote in** starts fresh after a restart instead of ending with an error.
- **Scrolling** no longer ends on an almost empty screen under an agent's text.
- **Resizing a pane** no longer loses lines or shows them twice, also while an agent is writing.
- **Arrow keys and Esc** go to the terminal again after you drag the line between two panes.
- **Mini window and companion:** both move smoothly, also while agents work.
- **Session state:** a session that is still working no longer jumps to Idle or Done, for example while hooks run or while you scroll back.
- **The companion's recap** names each session once, with its replies, and what was merged and finished. Press a session to open it.

### Added

- **Carry on after a limit:** a session stopped by its usage limit continues by itself when the limit resets. The session says when, with **Cancel** beside it. It is on; you can turn it off in Settings, General.
- **The PC stays awake** while agents work and it is plugged in, and may sleep when they are done. It is on; you can turn it off in Settings, General.
- **Project icons:** projects have clear, solid tiles, and more of them find their own icon. Choose letters, a symbol or a picture, and a colour, with **Icon** in the project's menu.
- **Resume in the project menu:** its last closed sessions are listed under their own label.
- **Livelier companions:** they dangle when you drag them, land with a bounce, celebrate when work is done, worry when something fails, and juggle their toy.

### Changed

- **One calm frame:** the open tab, its header and the terminal are one surface, and the top bar is quieter: small layout buttons on the right, one ring for each agent's limits, and green only for where you are.

## [2.0.1] - 2026-12-24

### Fixed

- **Slow with a long session:** typing, menus and the whole window stay quick when a session's log is very large. Big logs are not read again from the start, not even after a restart, and a long chat only draws what is on the screen.
- **Mouse in the terminal:** clicks, drags and the wheel reach a program that reads them, such as Claude Code in full screen. Hold Shift to select text as before.
- **File links:** Ctrl+click also opens files outside the project, such as `~\Pictures\shot.png`. A file that could run something is only shown in Explorer.
- **Symbols in the terminal** stay inside their cells, so the words beside an agent's moving star no longer jump.
- **Numpad:** digits are typed with Num Lock on, in the terminal too.
- **Board and Work:** they open at once with what they showed last, and each source fills in by itself, so a slow one no longer holds up the rest.
- **Codex in light themes:** its messages are no longer dark blocks.
- **Home** lists a session once.
- **Limits** opens beside the button you pressed, and a folded **Mini window** is only as high as its header.

### Added

- **Seven companions:** Nilo, Pim, Fen, Dot and pixel Claude, Codex and Antigravity join Pip and Mishmish, each with three colours, their own moods, toys and words. Choose one in the companion's **Customize** window.

### Changed

- **Dawsha 1 is replaced:** the installed app removes Dawsha 1 with its own uninstaller, and the shortcuts you had on the desktop and the taskbar open this app. If Dawsha 1 is open you are asked first. Its data folder is kept, and nothing of it still starts with Windows.
- **Notifications** have a finished design: what needs you is on top, the rest is grouped by day, and repeats are one line.
- **Resume:** the project list is a normal drop-down with **All projects** in it.

## [2.0.0] - 2026-12-24

### Added

- **One chat, any model:** pick the model in the message box, across Claude, Codex, Antigravity and models on this PC. Your next message goes to it with the chat so far, and the chat stays one entry. Type **@** and a model's name to ask it once. **New chat** (Ctrl+Shift+M) replaces Relay chat.
- **Rewritten in Rust:** the whole app is native now, and lighter. With nine agents printing at once it needs about a third of the memory Dawsha 1.16.6 needed, and far less processor time.
- **Bring everything over from Dawsha 1:** the start guide and Settings, Import list your projects, layouts, prompts, preferences, missions and history, and copy what you tick. Dawsha 1's files are only read, passwords are not copied, and you can undo.
- **A second companion:** Mishmish, an apricot cat with coats of its own. Pick Pip or Mishmish in Settings.
- **MCP page:** Dawsha's own servers and your agents' servers in one place. Two are new: **Plan** lets an agent read and update its session's to-dos, and **Checks** lets it run the checks you picked for the project.
- **Session names:** a session is named after your first request, in its tab, the sidebar, Home and the Board. A name you type yourself always wins.
- **Worktrees in Files:** the branch menu lists the project's worktrees first, with a dot on the ones that have changes. Pick one to browse, edit and run it.
- **Run configurations:** launch profiles, package scripts, Cargo programs and `launch.json` entries are found for you, also in large repositories. A `launch.json` entry runs only after you trust the project.
- **Abort mission** stops a mission for good, after asking. Its branches and finished work stay.
- **Update channels:** Settings, Updates picks **Stable** or **Preview**. Changing back to Stable never downgrades by itself; **Go back** does, after asking.
- **Portable zip:** unzip it anywhere you can write; its data stays in the `data` folder beside it. A new version is a new zip.

### Changed

- **Smoother:** typing, scrolling, moving the pointer and opening Settings or a large folder no longer wait for other work, and menus, messages and panels move gently. **Reduce motion** in Settings, Appearance turns that off.
- **Go to file** finds a file by part of its name, its capitals or with a typo, and puts the best match first.
- **Changes** in a session's side panel lists every changed file in the folder. Click one to see what changed.
- **Mini window:** drag it anywhere and resize it. It opens where you left it.
- **Terminals** tell agents they can show full colour, and a waiting session has an amber edge.
- **Beside Dawsha 1:** Dawsha 2 installs next to it, with its own data folder (`%LOCALAPPDATA%\DawshaNative`) and a Start menu entry named **Dawsha 2** while Dawsha 1 is there. After an update from Dawsha 1 the first window lists what can be brought over. Once you have brought it over, **Remove Dawsha 1** (also in Settings, Import) runs its uninstaller after asking, keeps its data folder, and this app is then called **Dawsha**.
- **Permissions:** full access is off for every agent until you turn it on, and turning it on asks first.
- **Command line:** the command is `dawsha-native`, off until you turn it on in Settings, General. The `dawsha` command of Dawsha 1 is not changed.
- **Agents** start by their own program, never by a file of the same name in a project, and a pane ends when its agent quits.
- **Git** is not run in a folder whose Git data points at another computer.
- **Installing an update** ends running sessions; you are asked first, with how many.
