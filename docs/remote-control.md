# Remote control

Dawsha Remote Control is a **BETA** feature. It connects a paired browser to the Dawsha app running on your computer; Dawsha does not host your projects or sessions. Remote Access is off until you turn it on in Settings.

## Start Remote Control

On the computer running Dawsha, open **Settings → Remote Access** and choose **Start Remote Access**. Dawsha starts a loopback listener and a temporary Cloudflare Quick Tunnel. If a compatible cloudflared is not already on PATH, Dawsha downloads the matching official Cloudflare release, verifies its SHA-256 digest, and installs it in the app-data folder. First setup needs internet access to Cloudflare's GitHub release service; it does not use a package manager, change PATH, or require administrator access.

Open the displayed HTTPS URL on the browser you want to pair, enter the one-use code from Dawsha, and approve pairing. The code expires after five minutes and can only be used once; paired browsers expire after 30 days. You can revoke a browser from the device list in Settings. Stop Remote Access to close the listener and stop Dawsha's tunnel process. The temporary URL changes each time it starts.

Remote access starts read-only. Terminal input and session start/resume each have a separate permission and remain off until enabled in Settings. Session access follows the agent's existing **Start with full access** preference, including any elevated permissions configured for local sessions.

## Phone approvals

Paired browsers with the approvals permission get an **Approvals** tab. It lists every session that is waiting on a permission prompt, with the agent, project, what it wants to run or edit and how long it has waited. Choose **Allow once**, or **Deny** with a reason; the reason is typed into the agent so it can change course. While the page is open in the background, a notification tells you when a session needs you.

Safety rules, applied by the Dawsha app on your computer and not by the phone:

- Only a plain "Yes" is ever sent from the phone. "Yes, and don't ask again" style choices are never chosen for you.
- Before answering, Dawsha checks that the prompt on screen is still the one you saw. If it changed or was already answered, the phone gets a clear message and nothing is sent.
- Edits to CI workflows, configuration files, `.git` and `.claude` can only be denied from the phone by default. Open Dawsha to allow them.
- Approvals follow the same pairing, 30 day expiry and revoke controls as the rest of Remote Control, and answers are listed in a short history with the device that gave them.

## Phone chat

Paired browsers get a **Chat** tab next to Sessions and Approvals. It shows any running Claude or Codex session the way the desktop chat does: your messages as bubbles, one line per tool call, the replies as text, and "Changed N files" with the lines added and removed. It is drawn from the same session log as the desktop chat and updates while the tab is open. Only short plain text is sent to the phone, never tool output or markup. The message box at the bottom sends the same way the desktop chat does, and needs the **Terminal input** permission for that browser; Dawsha checks it on every send, and sends are limited per device and in length. Without the permission the tab is read only and says how to turn it on. Images and attachments are not sent from the phone.

## Network and privacy limits

Quick Tunnels are intended for development and testing, and this feature remains beta. The URL is public-facing while active, so share it only with the browser you are pairing. Cloudflare terminates browser HTTPS and can process proxied traffic; this is neither end-to-end encrypted nor peer-to-peer. Pairing and the separate permissions still apply. The optional Cloudflare email PIN adds a gate, but there is an [open report of PIN sessions expiring before follow-up requests](https://github.com/cloudflare/cloudflared/issues/1752).

Tunnel hostnames can take time to appear in DNS or may be unavailable on a particular network. Dawsha waits briefly for DNS before showing the tunnel as ready. If setup reports that the DNS name is not reachable, Remote Access stays off; wait a little, try again, or use a network that can resolve Cloudflare Quick Tunnel hostnames. If the page shows a pairing error or a stale URL, stop and restart Remote Access, then pair again with the new URL and code.

### Troubleshooting Remote Control

- **Cloudflare Tunnel could not be installed:** check internet access to GitHub and try Start again. Dawsha verifies the release digest before running or replacing a managed executable.
- **A PATH copy is not compatible:** update Cloudflare Tunnel or remove the incompatible copy from PATH; Dawsha then installs its verified app-local copy.
- **The Quick Tunnel does not start or DNS is unavailable:** keep Dawsha open, wait briefly, and try again. If the hostname still does not resolve, use another network. A failed setup leaves Remote Access off.
- **The pairing code expired or was already used:** generate a fresh code in Settings.
- **The page cannot connect:** keep Dawsha running and open the current HTTPS address shown in Settings. A restart creates a new URL.
- **Controls are missing:** check the separate terminal-input and session-control permissions in Settings.
- **The Remote Access tab is missing:** update to a public build that includes Remote Control.

### Remote browser workspace

The paired browser opens a workspace with **Sessions** and **Projects** views. Sessions shows running terminals and recent resumable sessions across Claude and Codex, labeled by agent and project. Choose a recent session to resume it with the agent that created it. The Projects view shows configured projects and their default agents; **New session** lets you choose both a project and an installed agent before starting. Session creation and resume require the separate session-control permission. When that permission is off, the browser remains read-only and hides session controls. Terminal input has its own permission. The browser layout adapts to phone screens, while host-only tools remain in the desktop app.
