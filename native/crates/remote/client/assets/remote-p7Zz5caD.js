import { R as REMOTE_CHAT_READ_ONLY, a as REMOTE_CHAT_SEND_MAX, b as AGENT_MARKS, f as findTheme, c as REMOTE_AGENTS, A as AGENT_NAMES, D as Dl, T as TERMINAL_FONT, l as loadTerminalUnicode, d as DEFAULT_THEME_ID, o } from "./remoteChat-CABy6T2u.js";
import { p as pairingCodeFromHash, d as deviceNameFromAgent } from "./remotePairing-Or8lZu0T.js";
const claudeLogo = '<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><title>Claude</title><path d="m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z"/></svg>';
const openaiLogo = '<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><title>OpenAI</title><path d="M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z"/></svg>';
const BRAND_LOGOS = {
  claude: claudeLogo.replace(/<title>[^<]*<\/title>/, ""),
  codex: openaiLogo.replace(/<title>[^<]*<\/title>/, "")
};
const brandLogo = (agent) => BRAND_LOGOS[agent];
const POLL_MS = 2500;
const GLYPHS = { create: "+", edit: "✎", shell: "▸", read: "◎", search: "⌕", web: "↗", agent: "◇", todo: "☰", mcp: "◇", question: "?", other: "·" };
const SENT_NOTE = "Sent";
let host$1;
let root$1;
let visible$1 = false;
let selected = null;
let version;
let payload$1 = null;
let timer = 0;
let busy = false;
let sentNote = false;
let status = "";
let statusIsError = false;
let draft = "";
let polling = false;
let renderKey = "";
function make$1(tag, className = "", text = "") {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (text) element.textContent = text;
  return element;
}
const pad = (value) => String(value);
function paragraphs(text) {
  return text.split(/\n{2,}/).map((part) => make$1("p", "", part.trim())).filter((element) => element.textContent !== "");
}
function toolRow(item) {
  const row = make$1("div", "ch-tool");
  row.append(make$1("span", "ch-ic", GLYPHS[item.kind] ?? "·"), make$1("span", "ch-verb", item.verb));
  if (item.target) row.append(make$1("code", "ch-target", item.target));
  if (item.add) row.append(make$1("span", "ch-add", `+${pad(item.add)}`));
  if (item.del) row.append(make$1("span", "ch-del", `−${pad(item.del)}`));
  if (item.failed) row.append(make$1("span", "ch-quiet", "Failed"));
  else if (!item.done) row.append(make$1("span", "ch-quiet", "Running"));
  return row;
}
function summaryCard(item) {
  const card = make$1("div", "ch-sum");
  card.append(make$1("b", "", `Changed ${item.files} file${item.files === 1 ? "" : "s"}`), make$1("span", "ch-add", `+${pad(item.add)}`), make$1("span", "ch-del", `−${pad(item.del)}`));
  return card;
}
function lineFor(item) {
  if (item.k === "you") return make$1("div", "ch-you", item.text);
  if (item.k === "say") {
    const say = make$1("div", "ch-say");
    say.append(...paragraphs(item.text));
    return say;
  }
  if (item.k === "tool") return toolRow(item);
  if (item.k === "sum") return summaryCard(item);
  return make$1("div", "ch-quiet ch-note", item.text);
}
function threadBody() {
  const thread = make$1("div", "ch-thread");
  thread.tabIndex = 0;
  thread.setAttribute("role", "log");
  thread.setAttribute("aria-label", "Conversation");
  thread.setAttribute("aria-live", "polite");
  if (!payload$1 || payload$1.status === "none") {
    thread.append(make$1("p", "ch-quiet ch-empty", payload$1 ? "Nothing here yet. The chat appears after the first message." : "Loading the chat…"));
    return thread;
  }
  if (payload$1.status === "failed") {
    thread.append(make$1("p", "ch-quiet ch-empty", payload$1.reason));
    return thread;
  }
  if (payload$1.status !== "ok") return thread;
  if (payload$1.earlier > 0) thread.append(make$1("p", "ch-quiet ch-earlier", `${payload$1.earlier} earlier item${payload$1.earlier === 1 ? "" : "s"} on your PC`));
  for (const item of payload$1.items) thread.append(lineFor(item));
  if (sentNote) thread.append(make$1("div", "ch-quiet ch-sent", SENT_NOTE));
  return thread;
}
async function submit(input) {
  const text = input.value.trim();
  if (busy || !text || !selected) return;
  busy = true;
  status = "";
  render$2(true);
  try {
    await host$1.request("chat/send", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id: selected, text }) });
    draft = "";
    sentNote = true;
    version = void 0;
    void poll();
  } catch (error) {
    const unpaired = error instanceof Error && "status" in error && error.status === 401;
    if (unpaired) {
      host$1.onUnpaired();
      return;
    }
    status = error instanceof Error ? error.message : "Not sent. Try again.";
    statusIsError = true;
    host$1.refreshState();
  } finally {
    busy = false;
    render$2(true);
  }
}
function composer() {
  if (!host$1.canSend()) {
    const note = make$1("div", "ch-comp");
    note.append(make$1("p", "ch-perm", REMOTE_CHAT_READ_ONLY));
    return note;
  }
  const form = make$1("form", "ch-comp");
  const box = make$1("div", "ch-box");
  const input = make$1("textarea", "ch-input");
  input.rows = 1;
  input.maxLength = REMOTE_CHAT_SEND_MAX;
  input.placeholder = "Message…";
  input.setAttribute("aria-label", "Message");
  input.setAttribute("enterkeyhint", "send");
  input.value = draft;
  input.dir = "auto";
  const send = make$1("button", "ch-send", "↑");
  send.type = "submit";
  send.setAttribute("aria-label", "Send message");
  send.disabled = busy;
  const fit = () => {
    input.style.height = "auto";
    input.style.height = `${Math.min(input.scrollHeight, 140)}px`;
  };
  input.addEventListener("input", () => {
    draft = input.value;
    fit();
  });
  input.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
    event.preventDefault();
    void submit(input);
  });
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    void submit(input);
  });
  box.append(input, send);
  form.append(box);
  if (status) {
    const line = make$1("p", statusIsError ? "ch-status error" : "ch-status", status);
    line.setAttribute("role", "status");
    form.prepend(line);
  }
  queueMicrotask(fit);
  return form;
}
function header(sessions) {
  const bar = make$1("div", "ch-head");
  if (sessions.length === 1) {
    bar.append(make$1("span", "ch-title", sessions[0].label));
    return bar;
  }
  const select = make$1("select", "ch-select");
  select.setAttribute("aria-label", "Session");
  for (const session of sessions) {
    const option = make$1("option", "", session.label);
    option.value = session.id;
    option.selected = session.id === selected;
    select.append(option);
  }
  select.addEventListener("change", () => {
    choose(select.value);
  });
  bar.append(select);
  return bar;
}
function choose(id) {
  selected = id;
  version = void 0;
  payload$1 = null;
  sentNote = false;
  render$2(true);
  void poll();
}
function render$2(force = false) {
  if (!root$1) return;
  const sessions = host$1.sessions();
  if (!selected || !sessions.some((session) => session.id === selected)) {
    const next = sessions.find((session) => session.id === host$1.preferred())?.id ?? sessions[0]?.id ?? null;
    if (next !== selected) {
      selected = next;
      version = void 0;
      payload$1 = null;
      sentNote = false;
    }
  }
  const key = JSON.stringify([selected, sessions.map((session) => session.id + session.label), host$1.canSend(), payload$1?.status === "ok" ? payload$1.version : payload$1?.status, busy, status, sentNote]);
  if (!force && key === renderKey) return;
  renderKey = key;
  if (!selected) {
    root$1.replaceChildren(make$1("p", "ch-quiet ch-empty", "No Claude or Codex session is running. Start one from Sessions."));
    return;
  }
  const thread = threadBody();
  const typing = root$1.querySelector(".ch-input");
  const hadFocus = typing !== null && document.activeElement === typing;
  const previous = root$1.querySelector(".ch-thread");
  const atEnd = !previous || previous.scrollHeight - previous.scrollTop - previous.clientHeight < 80;
  root$1.replaceChildren(header(sessions), thread, composer());
  if (atEnd) thread.scrollTop = thread.scrollHeight;
  else if (previous) thread.scrollTop = previous.scrollTop;
  if (hadFocus) root$1.querySelector(".ch-input")?.focus();
}
async function poll() {
  if (polling || !visible$1 || !selected || document.hidden) return;
  polling = true;
  const id = selected;
  try {
    const query = `chat?id=${encodeURIComponent(id)}${version ? `&version=${encodeURIComponent(version)}` : ""}`;
    const next = await host$1.request(query);
    if (id !== selected) return;
    if (next.status === "unchanged") return;
    if (next.status === "ok") {
      version = next.version;
      sentNote = sentNote && !lastIsAgent(next);
    } else version = void 0;
    payload$1 = next;
    render$2();
  } catch (error) {
    if (error instanceof Error && "status" in error && error.status === 401) host$1.onUnpaired();
  } finally {
    polling = false;
  }
}
function lastIsAgent(next) {
  const last = next.items.filter((item) => item.k === "you" || item.k === "say").at(-1);
  return last?.k === "say";
}
function schedule() {
  window.clearInterval(timer);
  if (!visible$1) return;
  timer = window.setInterval(() => void poll(), POLL_MS);
}
function setChatVisible(value) {
  if (visible$1 === value) {
    if (value) render$2();
    return;
  }
  visible$1 = value;
  schedule();
  if (value) {
    render$2(true);
    void poll();
  }
}
function refreshChat() {
  if (visible$1) {
    render$2();
    void poll();
  }
}
function initChat(options) {
  root$1 = options.root;
  host$1 = options.host;
  render$2(true);
}
function waitingLabel(since, now) {
  const minutes = Math.floor(Math.max(0, now - since) / 6e4);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes}m`;
  return `${Math.floor(minutes / 60)}h ${minutes % 60}m`;
}
const QUICK_REASONS = ["Stop and wait for me", "Don’t run anything, just explain", "Use a different approach"];
const RECONNECT_MS = 3e3;
const MAX_RECONNECT_MS = 6e4;
const RELATIVE_REFRESH_MS = 3e4;
const REASON_FAILURES = {
  "new-prompt": "a new prompt appeared",
  exited: "the agent is no longer running",
  timeout: "the agent was still busy",
  unreadable: "the screen could not be read"
};
const KIND_LABEL = { command: "Command", edit: "File edit", other: "Question" };
let host;
let root;
let enabled = false;
let payload = { items: [], history: [], notify: false };
let loaded = false;
let socket = null;
let reconnectTimer = 0;
let reconnectDelay = RECONNECT_MS;
let visible = false;
let busyId = null;
let message = "";
let messageIsError = false;
let seen = /* @__PURE__ */ new Set();
let denyTarget = null;
let swRegistration = null;
const denyDialog = () => document.querySelector("#deny-dialog");
function make(tag, className = "", text = "") {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (text) element.textContent = text;
  return element;
}
function actionButton(label, className, onClick, disabled = false) {
  const element = make("button", className, label);
  element.type = "button";
  element.disabled = disabled;
  element.addEventListener("click", onClick);
  return element;
}
function clock(time) {
  return new Date(time).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}
function notificationsSupported() {
  return typeof Notification !== "undefined" && "serviceWorker" in navigator;
}
function registerWorker() {
  if (!("serviceWorker" in navigator)) return Promise.resolve(null);
  swRegistration ??= navigator.serviceWorker.register("./sw.js", { scope: "./" }).catch(() => null);
  return swRegistration;
}
async function enableNotifications() {
  if (!notificationsSupported()) return;
  const result = await Notification.requestPermission();
  if (result === "granted") await registerWorker();
  setMessage(result === "granted" ? "Notifications are on while this page is open in the background." : "Notifications are blocked for this page. Allow them in your browser settings.", result !== "granted");
  render$1();
}
async function notifyNew(items) {
  if (!payload.notify || document.visibilityState !== "hidden" || !notificationsSupported() || Notification.permission !== "granted") return;
  const registration = await registerWorker();
  if (!registration) return;
  for (const item of items) {
    const body = item.canAllow ? `${item.kind === "command" ? "Wants to run" : item.kind === "edit" ? "Wants to edit" : "Asks"}: ${item.summary}` : `${item.summary}
Open Dawsha to allow`;
    const options = {
      body,
      tag: `approval:${item.id}:${item.fingerprint}`,
      data: { id: item.id, fingerprint: item.fingerprint, canAllow: item.canAllow },
      requireInteraction: true,
      ...item.canAllow ? { actions: [{ action: "allow", title: "Allow" }, { action: "open", title: "Open" }] } : {}
    };
    try {
      await registration.showNotification(`${item.title} · ${item.projectName}`, options);
    } catch {
    }
  }
}
function setMessage(text, isError = false) {
  message = text;
  messageIsError = isError;
}
function apply(next) {
  const fresh = next.items.filter((item) => !seen.has(`${item.id}:${item.fingerprint}`));
  const gone = [...seen].filter((key) => !next.items.some((item) => `${item.id}:${item.fingerprint}` === key));
  seen = new Set(next.items.map((item) => `${item.id}:${item.fingerprint}`));
  payload = next;
  if (gone.length > 0) void closeNotifications(gone);
  const firstLoad = !loaded;
  loaded = true;
  host.onBadge(payload.items.length);
  if (!firstLoad && fresh.length > 0) void notifyNew(fresh);
  render$1();
}
async function closeNotifications(keys) {
  if (!notificationsSupported()) return;
  const registration = await registerWorker();
  if (!registration) return;
  for (const key of keys) {
    try {
      for (const shown of await registration.getNotifications({ tag: `approval:${key}` })) shown.close();
    } catch {
    }
  }
}
function closeSocket() {
  window.clearTimeout(reconnectTimer);
  const current = socket;
  socket = null;
  current?.close();
}
function connect() {
  if (!enabled || socket) return;
  const target = new URL(host.endpoint("approvals/stream"));
  target.protocol = target.protocol === "https:" ? "wss:" : "ws:";
  const source = new WebSocket(target);
  socket = source;
  source.addEventListener("message", (event) => {
    if (socket !== source) return;
    reconnectDelay = RECONNECT_MS;
    try {
      const frame = JSON.parse(String(event.data));
      if (frame.event === "approvals" && frame.data && typeof frame.data === "object") apply(frame.data);
      else if (frame.event === "revoked") {
        closeSocket();
        host.onUnpaired();
      } else if (frame.event === "denied") {
        closeSocket();
        void refresh();
      }
    } catch {
      setMessage("Received an invalid update from Dawsha.", true);
      render$1();
    }
  });
  const lost = () => {
    if (socket !== source) return;
    socket = null;
    if (enabled) {
      reconnectTimer = window.setTimeout(connect, reconnectDelay);
      reconnectDelay = Math.min(MAX_RECONNECT_MS, reconnectDelay * 2);
    }
  };
  source.addEventListener("close", lost);
  source.addEventListener("error", lost);
}
async function refresh() {
  if (!enabled) return;
  try {
    apply(await host.request("approvals"));
  } catch (error) {
    setMessage(error instanceof Error ? error.message : "Could not load approvals.", true);
    render$1();
  }
}
async function answer(item, allow, reason) {
  busyId = item.id;
  setMessage("");
  render$1();
  try {
    const result = await host.request("approvals/answer", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: item.id, fingerprint: item.fingerprint, allow, ...reason ? { reason } : {} })
    });
    const failed = Boolean(reason) && result.reasonSent === false;
    setMessage(allow ? "Allowed." : failed ? `Denied. The reason was not sent because ${REASON_FAILURES[result.reasonFailure ?? ""] ?? "the agent was not ready"}.` : "Denied.", failed);
  } catch (error) {
    setMessage(error instanceof Error ? error.message : "Could not answer the prompt.", true);
  } finally {
    busyId = null;
    await refresh();
  }
}
function openDeny(item) {
  denyTarget = item;
  const dialog = denyDialog();
  dialog.querySelector("#deny-title").textContent = `Deny ${item.summary}?`;
  dialog.querySelector("#deny-subtitle").textContent = `${item.title.replace(" needs you", "")} · ${item.projectName}`;
  const text = dialog.querySelector("#deny-message");
  text.value = "";
  const chips = dialog.querySelector("#deny-quick");
  chips.replaceChildren(...QUICK_REASONS.map((reason) => {
    const chip = actionButton(reason, "quick-reason", () => {
      text.value = reason;
      for (const other of chips.children) other.classList.toggle("on", other === chip);
    });
    return chip;
  }));
  text.oninput = () => {
    for (const chip of chips.children) chip.classList.toggle("on", chip.textContent === text.value);
  };
  dialog.showModal();
}
function submitDeny() {
  const item = denyTarget;
  if (!item) return;
  const reason = denyDialog().querySelector("#deny-message").value.trim();
  denyDialog().close();
  denyTarget = null;
  void answer(item, false, reason || void 0);
}
const cards = /* @__PURE__ */ new Map();
let shell = null;
let signatures = { notify: "", status: "", list: "", history: "" };
const cardKey = (item) => `${item.id}:${item.fingerprint}`;
function blockNote(item) {
  if (item.allowBlock === "truncated") return "Too long to show here. Open Dawsha to allow.";
  if (item.allowBlock === "kind" || item.allowBlock === "selection") return "Answer this one on the computer.";
  if (item.allowBlock) return "Open in Dawsha to allow. Edits outside the project and CI or config files can only be denied from the phone.";
  return item.kind === "command" ? "Commands run with your user’s rights on the computer." : "";
}
function buildCard(item) {
  const element = make("article", "approval-card");
  const head = make("div", "approval-head");
  const logo = brandLogo(item.agent);
  const mark = make("span", `agent-badge agent-${item.agent}`, logo ? "" : AGENT_MARKS[item.agent] ?? "?");
  if (logo) mark.innerHTML = logo;
  mark.setAttribute("aria-hidden", "true");
  const who = make("div", "approval-who");
  const wait2 = make("span", "approval-wait");
  who.append(make("strong", "", `${item.title.replace(" needs you", "")} · ${item.projectName}`), wait2);
  head.append(mark, who, make("span", "approval-kind", KIND_LABEL[item.kind]));
  const body = make("pre", "approval-text");
  body.textContent = item.text;
  body.tabIndex = 0;
  body.setAttribute("aria-label", `Prompt from ${item.title.replace(" needs you", "")}`);
  const note = make("p", "approval-note");
  const actions = make("div", "approval-actions");
  const deny = actionButton("Deny…", "approval-btn", () => openDeny(item));
  const allow = actionButton("Allow once", "approval-btn primary", () => void answer(item, true));
  actions.append(deny, allow);
  element.append(head, body, note, actions);
  return { element, wait: wait2, note, actions, deny, allow, signature: "" };
}
function updateCard(view, item) {
  const busy2 = busyId === item.id;
  const age = waitingLabel(item.since, Date.now());
  const wait2 = age === "just now" ? "Just now" : `Waiting ${age}`;
  if (view.wait.textContent !== wait2) view.wait.textContent = wait2;
  const note = blockNote(item);
  if (view.note.textContent !== note) view.note.textContent = note;
  view.note.hidden = !note;
  view.deny.disabled = busy2;
  view.allow.hidden = !item.canAllow;
  view.actions.classList.toggle("single", !item.canAllow);
  view.allow.disabled = busy2;
  const label = busy2 ? "Working…" : "Allow once";
  if (view.allow.textContent !== label) view.allow.textContent = label;
}
function historyRow(entry) {
  const row = make("li", "history-row");
  const line = make("span", "history-main");
  line.append(make("strong", entry.allowed ? "history-allowed" : "history-denied", entry.allowed ? "Allowed" : "Denied"), document.createTextNode(` ${entry.summary}`));
  row.append(line, make("span", "history-meta", `${entry.source === "phone" ? entry.device : "desktop"} · ${clock(entry.time)}`));
  return row;
}
function notificationRow() {
  if (!notificationsSupported()) return make("p", "approval-hint", "This browser cannot show notifications. Keep this page open to see new prompts.");
  if (Notification.permission === "granted") return payload.notify ? null : make("p", "approval-hint", "Notifications are off in Dawsha, or paused while you are at the computer.");
  if (Notification.permission === "denied") return make("p", "approval-hint", "Notifications are blocked for this page. Allow them in your browser settings.");
  const row = make("div", "approval-notify");
  row.append(make("span", "", "Get a notification when a session needs you."), actionButton("Turn on", "quiet-button", () => void enableNotifications()));
  return row;
}
function ensureShell() {
  if (shell) return shell;
  const status2 = make("div", "remote-notice");
  status2.setAttribute("role", "status");
  shell = { notify: make("div"), status: status2, list: make("div", "approval-list"), history: make("div") };
  root.append(shell.notify, shell.status, shell.list, shell.history);
  return shell;
}
function renderOff() {
  const off = make("div", "empty-state");
  off.append(make("h2", "", "Approvals are off"), make("p", "", "Turn on “Allow or deny commands” or “Answer questions and plan approvals” in Dawsha’s Remote Access settings, then come back here."));
  root.replaceChildren(off);
  shell = null;
  cards.clear();
  signatures = { notify: "", status: "", list: "", history: "" };
}
function render$1() {
  if (!root) return;
  if (!enabled) {
    if (shell || root.childElementCount === 0) renderOff();
    return;
  }
  if (root.querySelector(".empty-state")) root.replaceChildren();
  const parts = ensureShell();
  const notify = notificationRow();
  const notifySignature = notify ? `${notify.className}|${notify.textContent}` : "";
  if (notifySignature !== signatures.notify) {
    signatures = { ...signatures, notify: notifySignature };
    parts.notify.replaceChildren(...notify ? [notify] : []);
  }
  const statusSignature = `${message}|${messageIsError}`;
  if (statusSignature !== signatures.status) {
    signatures = { ...signatures, status: statusSignature };
    parts.status.textContent = message;
    parts.status.classList.toggle("error", messageIsError);
    parts.status.hidden = !message;
  }
  const wanted = new Set(payload.items.map(cardKey));
  for (const [key, view] of cards) if (!wanted.has(key)) {
    view.element.remove();
    cards.delete(key);
  }
  for (const item of payload.items) {
    const key = cardKey(item);
    let view = cards.get(key);
    if (!view) {
      view = buildCard(item);
      cards.set(key, view);
    }
    updateCard(view, item);
  }
  const listSignature = `${loaded}|${payload.items.map(cardKey).join(",")}`;
  if (listSignature !== signatures.list) {
    signatures = { ...signatures, list: listSignature };
    const children = payload.items.map((item) => cards.get(cardKey(item)).element);
    if (!loaded) children.push(make("p", "quiet-empty", "Loading…"));
    else if (children.length === 0) children.push(make("p", "quiet-empty", "Nothing is waiting for you."));
    parts.list.replaceChildren(...children);
  }
  const historySignature = payload.history.map((entry) => entry.id).join(",");
  if (historySignature !== signatures.history) {
    signatures = { ...signatures, history: historySignature };
    if (payload.history.length === 0) parts.history.replaceChildren();
    else {
      const section = make("section", "approval-history");
      section.append(make("h2", "", "Earlier today"));
      const entries = make("ul", "history-list");
      entries.append(...payload.history.map(historyRow));
      section.append(entries);
      parts.history.replaceChildren(section);
    }
  }
}
function setApprovalsEnabled(next) {
  if (next === enabled) return;
  enabled = next;
  if (!enabled) {
    closeSocket();
    payload = { items: [], history: [], notify: false };
    loaded = false;
    host.onBadge(0);
  } else {
    void refresh().then(() => {
      connect();
      if (notificationsSupported() && Notification.permission === "granted") void registerWorker();
    });
  }
  render$1();
}
function setApprovalsVisible(next) {
  if (next === visible) return;
  visible = next;
  if (visible && enabled) {
    void refresh();
    connect();
  }
  render$1();
}
function reconnectApprovals() {
  if (enabled && !socket) connect();
}
function initApprovals(options) {
  host = options.host;
  root = options.root;
  const dialog = denyDialog();
  dialog.querySelector("#deny-back").addEventListener("click", () => {
    dialog.close();
    denyTarget = null;
  });
  dialog.querySelector("form").addEventListener("submit", (event) => {
    event.preventDefault();
    submitDeny();
  });
  navigator.serviceWorker?.addEventListener("message", (event) => {
    if (event.data?.type === "open-approvals") window.dispatchEvent(new Event("dawsha-open-approvals"));
  });
  window.setInterval(() => {
    if (visible && enabled) render$1();
  }, RELATIVE_REFRESH_MS);
}
const TABS = [
  { id: "approvals", label: "Needs you", badge: true },
  { id: "sessions", label: "Sessions" },
  { id: "chat", label: "Chat" },
  { id: "projects", label: "Projects" }
];
const CONNECTION_ICONS = {
  online: '<svg viewBox="0 0 16 16" width="14" height="14"><path d="M3.5 8.5 6.5 11.5 12.5 5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>',
  offline: '<svg viewBox="0 0 16 16" width="14" height="14"><path d="M8 2.5 14 13H2z M8 7v3 M8 11.6v.2" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>',
  idle: '<svg viewBox="0 0 16 16" width="14" height="14"><path d="M4 8h8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" fill="none"/></svg>'
};
class RemoteRequestError extends Error {
  constructor(message2, status2) {
    super(message2);
    this.status = status2;
  }
  status;
}
let scannedCode = pairingCodeFromHash(location.hash);
if (scannedCode) history.replaceState(null, "", location.pathname + location.search);
const pairView = document.querySelector("#pair-view");
const disconnectedView = document.querySelector("#disconnected-view");
const workspaceView = document.querySelector("#workspace-view");
const sessionsView = document.querySelector("#sessions-view");
const projectsView = document.querySelector("#projects-view");
const terminalView = document.querySelector("#terminal-view");
const approvalsView = document.querySelector("#approvals-view");
const chatView = document.querySelector("#chat-view");
const connection = document.querySelector("#connection");
const connectionIcon = document.querySelector("#connection-icon");
const connectionLabel = document.querySelector("#connection-label");
const remoteNav = document.querySelector("#remote-nav");
const remoteHeader = document.querySelector("#remote-header");
const pairForm = document.querySelector("#pair-form");
const pairError = document.querySelector("#pair-error");
const activeSessions = document.querySelector("#active-sessions");
const recentSessions = document.querySelector("#recent-sessions");
const projectGrid = document.querySelector("#project-grid");
const sessionProjectFilter = document.querySelector("#session-project-filter");
const terminalElement = document.querySelector("#terminal");
const terminalEmpty = document.querySelector("#terminal-empty");
const terminalSessions = document.querySelector("#terminal-session-list");
const terminalSessionCount = document.querySelector("#terminal-session-count");
const terminalReadonly = document.querySelector("#terminal-readonly");
const terminalDimensions = document.querySelector("#terminal-dimensions");
const streamStatus = document.querySelector("#terminal-stream-status");
const streamStatusLabel = document.querySelector("#terminal-stream-label");
const composeHost = document.querySelector("#terminal-compose-host");
const notice = document.querySelector("#remote-notice");
const terminalNotice = document.querySelector("#terminal-notice");
const projectNotice = document.querySelector("#project-notice");
const logoutButton = document.querySelector("#remote-logout");
const newSessionDialog = document.querySelector("#new-session-dialog");
const newSessionForm = document.querySelector("#new-session-form");
const newSessionProject = document.querySelector("#new-session-project");
const newSessionAgent = document.querySelector("#new-session-agent");
const newSessionSubmit = document.querySelector("#new-session-submit");
const newSessionError = document.querySelector("#new-session-error");
let state = null;
let activeProjectId = null;
let activeTerminalId = null;
let activeTerminalRequestedAt = 0;
let activeTerminalSeen = false;
let selectedProjectFilter = null;
let currentView = "sessions";
let viewChosen = false;
let reachable = true;
let stream = null;
let streamTerminalId = null;
let terminal = null;
let fitAddon = null;
let terminalResizeObserver = null;
let controlBusy = false;
let terminalResizeTimer = 0;
let ptySize = null;
const SUBMIT_ENTER_DELAY_MS = 200;
const TERMINAL_THEME = findTheme(DEFAULT_THEME_ID).term;
const compactLayout = window.matchMedia("(max-width: 760px)");
const terminalFontSize = () => compactLayout.matches ? 13 : 15;
const MIN_TERMINAL_FONT_SIZE = 9;
const TERMINAL_LINE_HEIGHT = 1.2;
const wait = (ms) => new Promise((resolveWait) => window.setTimeout(resolveWait, ms));
function cellRatios() {
  const screen = terminalElement.querySelector(".xterm-screen");
  const size = terminal?.options.fontSize ?? terminalFontSize();
  if (!terminal || !screen || !screen.clientWidth || !screen.clientHeight) return { width: 0.6, height: 1.6 };
  return { width: screen.clientWidth / terminal.cols / size, height: screen.clientHeight / terminal.rows / size };
}
function terminalArea() {
  const style = getComputedStyle(terminalElement);
  return {
    width: terminalElement.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight),
    height: terminalElement.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom)
  };
}
function fitTerminal() {
  if (!fitAddon || !terminal || currentView !== "terminal" || !activeTerminalId || !state) return;
  const area = terminalArea();
  if (area.width <= 0 || area.height <= 0) return;
  const preferred = terminalFontSize();
  const ratio = cellRatios();
  terminalElement.classList.toggle("pty-sized", Boolean(ptySize));
  if (!ptySize) {
    if (terminal.options.fontSize !== preferred) terminal.options.fontSize = preferred;
    try {
      fitAddon.fit();
    } catch {
      return;
    }
  } else {
    if (terminal.cols !== ptySize.cols || terminal.rows !== ptySize.rows) terminal.resize(ptySize.cols, ptySize.rows);
    const fitting = Math.min(preferred, area.width / (ptySize.cols * ratio.width), area.height / (ptySize.rows * ratio.height));
    const fontSize = Math.max(MIN_TERMINAL_FONT_SIZE, Math.floor(fitting * 2) / 2);
    if (terminal.options.fontSize !== fontSize) {
      terminal.options.fontSize = fontSize;
      requestAnimationFrame(fitTerminal);
    }
  }
  terminalDimensions.textContent = `${terminal.cols} × ${terminal.rows}`;
}
function endpoint(path) {
  return new URL(`./api/${path}`, window.location.href).toString();
}
async function apiRequest(path, init) {
  const response = await fetch(endpoint(path), { credentials: "same-origin", cache: "no-store", ...init });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) throw new RemoteRequestError(typeof data.error === "string" ? data.error : "The request could not be completed.", response.status);
  return data;
}
function showPair(message2) {
  state = null;
  stream?.close();
  stream = null;
  streamTerminalId = null;
  pairView.hidden = false;
  disconnectedView.hidden = true;
  workspaceView.hidden = true;
  document.querySelector("#remote-nav").hidden = true;
  document.querySelector("#remote-new-session").hidden = true;
  logoutButton.hidden = true;
  setConnection("idle", "Not paired");
  if (message2) {
    pairError.textContent = message2;
    pairError.hidden = false;
  } else {
    pairError.textContent = "";
    pairError.hidden = true;
  }
  const deviceInput = document.querySelector("#device-name");
  if (deviceInput.value === "My browser") deviceInput.value = deviceNameFromAgent(navigator.userAgent);
  document.querySelector("#pairing-code").value = scannedCode ?? "";
  if (scannedCode) {
    scannedCode = null;
    pairForm.requestSubmit();
  }
}
function showDisconnected(message2) {
  stream?.close();
  stream = null;
  streamTerminalId = null;
  pairView.hidden = true;
  disconnectedView.hidden = false;
  workspaceView.hidden = true;
  document.querySelector("#remote-nav").hidden = true;
  document.querySelector("#remote-new-session").hidden = true;
  logoutButton.hidden = false;
  setConnection("offline", "Cannot reach your PC");
  document.querySelector("#disconnect-message").textContent = message2;
}
function setConnection(kind, label) {
  connection.dataset.state = kind;
  connectionIcon.innerHTML = CONNECTION_ICONS[kind];
  connectionLabel.textContent = label;
}
function setNotice(message2, error = false, target = notice) {
  target.textContent = message2;
  target.classList.toggle("error", error);
  target.hidden = !message2;
}
function setStreamStatus(label, status2) {
  streamStatusLabel.textContent = label;
  streamStatus.classList.remove("connecting", "connected", "offline");
  streamStatus.classList.add(status2);
}
function button(label, className, onClick, ariaLabel) {
  const element = document.createElement("button");
  element.type = "button";
  element.className = className;
  element.textContent = label;
  if (ariaLabel) element.setAttribute("aria-label", ariaLabel);
  element.addEventListener("click", onClick);
  return element;
}
function makeAgentMark(agent) {
  const mark = document.createElement("span");
  mark.className = `agent-badge agent-${agent}`;
  mark.setAttribute("aria-hidden", "true");
  const logo = brandLogo(agent);
  if (logo) mark.innerHTML = logo;
  else mark.textContent = AGENT_MARKS[agent];
  return mark;
}
function appendLabel(parent, className, text) {
  const element = document.createElement("span");
  element.className = className;
  element.textContent = text;
  parent.append(element);
  return element;
}
function projectTerminals(projectId) {
  return (state?.terminals ?? []).filter((item) => item.projectId === projectId);
}
function setView(view) {
  currentView = view;
  viewChosen = true;
  render();
}
function buildTabs() {
  remoteNav.replaceChildren(...TABS.map((tab) => {
    const element = button(tab.label, "nav-button", () => setView(tab.id));
    element.id = `remote-nav-${tab.id}`;
    element.setAttribute("role", "tab");
    if (tab.badge) {
      const count = document.createElement("span");
      count.id = `${tab.id}-badge`;
      count.className = "nav-count";
      count.hidden = true;
      count.setAttribute("aria-live", "polite");
      element.append(count);
    }
    return element;
  }));
}
function showTabs() {
  const selected2 = currentView === "terminal" ? "sessions" : currentView;
  for (const tab of TABS) {
    const element = document.querySelector(`#remote-nav-${tab.id}`);
    element.classList.toggle("selected", tab.id === selected2);
    element.setAttribute("aria-selected", String(tab.id === selected2));
  }
}
function openTerminal(id) {
  activeTerminalId = id;
  activeTerminalRequestedAt = Date.now();
  activeTerminalSeen = false;
  viewChosen = true;
  const selected2 = state?.terminals.find((item) => item.id === id);
  if (selected2?.projectId) activeProjectId = selected2.projectId;
  currentView = "terminal";
  render();
}
function showSessionDialog(projectId) {
  if (!state?.permissions.sessionControl || state.projects.length === 0) return;
  newSessionProject.replaceChildren(...state.projects.map((project) => {
    const option = document.createElement("option");
    option.value = project.id;
    option.textContent = project.name;
    return option;
  }));
  newSessionAgent.replaceChildren(...REMOTE_AGENTS.map((agent) => {
    const option = document.createElement("option");
    option.value = agent;
    option.textContent = AGENT_NAMES[agent];
    return option;
  }));
  const initialProject = state.projects.find((project) => project.id === projectId) ?? state.projects[0];
  newSessionProject.value = initialProject.id;
  newSessionAgent.value = initialProject.defaultAgent;
  newSessionError.textContent = "";
  newSessionError.hidden = true;
  newSessionSubmit.disabled = false;
  newSessionDialog.showModal();
}
async function createSession(projectId, agent, sessionId) {
  if (!state?.permissions.sessionControl || controlBusy) return;
  controlBusy = true;
  newSessionSubmit.disabled = true;
  newSessionError.hidden = true;
  setNotice(sessionId ? `Resuming ${AGENT_NAMES[agent]} session…` : `Starting ${AGENT_NAMES[agent]}…`);
  try {
    const result = await apiRequest("session", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ projectId, agent, ...sessionId ? { sessionId } : {}, cols: terminal?.cols ?? 100, rows: terminal?.rows ?? 30 })
    });
    if (!result.id) throw new Error("Dawsha did not return the new session ID.");
    activeProjectId = projectId;
    activeTerminalId = result.id;
    activeTerminalRequestedAt = Date.now();
    activeTerminalSeen = false;
    currentView = "terminal";
    newSessionDialog.close();
    setNotice("Session started. Connecting to its terminal…");
    await loadState(false);
  } catch (error) {
    if (error instanceof RemoteRequestError && error.status === 401) showPair("This browser pairing has expired or was revoked.");
    else {
      const message2 = error instanceof Error ? error.message : "Could not start that session.";
      newSessionError.textContent = message2;
      newSessionError.hidden = false;
      setNotice(message2, true, sessionId ? notice : projectNotice);
    }
  } finally {
    controlBusy = false;
    newSessionSubmit.disabled = false;
  }
}
async function stopRemoteSession(id) {
  if (!state?.permissions.sessionControl || controlBusy) return;
  controlBusy = true;
  setNotice("Stopping session…");
  try {
    await apiRequest("session/stop", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id }) });
    if (activeTerminalId === id) {
      stream?.close();
      stream = null;
      streamTerminalId = null;
      activeTerminalId = null;
    }
    setNotice("Session stopped.");
    await loadState(false);
  } catch (error) {
    const message2 = error instanceof Error ? error.message : "Could not stop that session.";
    setNotice(message2, true, terminalNotice);
  } finally {
    controlBusy = false;
  }
}
function ensureTerminal() {
  if (terminal) return terminal;
  terminal = new Dl({
    cursorBlink: false,
    disableStdin: true,
    fontFamily: TERMINAL_FONT,
    fontSize: terminalFontSize(),
    lineHeight: TERMINAL_LINE_HEIGHT,
    letterSpacing: 0,
    theme: TERMINAL_THEME,
    allowProposedApi: true,
    scrollback: 5e3
  });
  loadTerminalUnicode(terminal);
  fitAddon = new o();
  terminal.loadAddon(fitAddon);
  terminalElement.style.background = TERMINAL_THEME.background;
  terminal.open(terminalElement);
  terminalResizeObserver = new ResizeObserver(() => requestAnimationFrame(fitTerminal));
  terminalResizeObserver.observe(terminalElement);
  terminal.onData((data) => {
    void sendInput(data);
  });
  return terminal;
}
async function sendInput(data) {
  if (!state?.permissions.terminalInput || !activeTerminalId || controlBusy) return;
  try {
    await postTerminalInput(activeTerminalId, data);
  } catch (error) {
    if (error instanceof RemoteRequestError && error.status === 401) showPair("This browser pairing has expired or was revoked.");
    else setNotice(error instanceof Error ? error.message : "Terminal input was not sent.", true, terminalNotice);
  }
}
async function postTerminalInput(id, data) {
  if (!state?.permissions.terminalInput) throw new Error("Terminal input is disabled in Dawsha settings.");
  if (controlBusy) throw new Error("Wait for the current session action to finish, then retry.");
  await apiRequest("terminal/input", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ id, data })
  });
}
function validSize(cols, rows) {
  return Number.isInteger(cols) && Number.isInteger(rows) && cols >= 2 && rows >= 1 && cols <= 1e3 && rows <= 1e3 ? { cols, rows } : null;
}
function attachOutput(id) {
  if (streamTerminalId === id) return;
  ptySize = null;
  stream?.close();
  streamTerminalId = id;
  setStreamStatus("Connecting", "connecting");
  const target = new URL(endpoint(`terminal/output?id=${encodeURIComponent(id)}`));
  target.protocol = target.protocol === "https:" ? "wss:" : "ws:";
  const source = new WebSocket(target);
  stream = source;
  source.addEventListener("open", () => {
    if (stream === source) setStreamStatus("Connected", "connected");
  });
  source.addEventListener("message", (event) => {
    if (stream !== source || !terminal) return;
    try {
      const frame = JSON.parse(String(event.data));
      if (frame.event === "snapshot" && frame.data && typeof frame.data === "object") {
        const snapshot = frame.data;
        terminal.reset();
        ptySize = validSize(snapshot.cols, snapshot.rows);
        if (ptySize) terminal.resize(ptySize.cols, ptySize.rows);
        terminal.write(snapshot.output ?? "");
        requestAnimationFrame(fitTerminal);
        setStreamStatus("Connected", "connected");
      } else if (frame.event === "resize" && frame.data && typeof frame.data === "object") {
        const size = validSize(frame.data.cols, frame.data.rows);
        if (size) {
          ptySize = size;
          terminal.resize(size.cols, size.rows);
          requestAnimationFrame(fitTerminal);
        }
      } else if (frame.event === "output" && typeof frame.data === "string") {
        terminal.write(frame.data);
        setStreamStatus("Live", "connected");
      } else if (frame.event === "closed") {
        source.close();
        stream = null;
        streamTerminalId = null;
        setStreamStatus("Session ended", "offline");
        setNotice("This terminal has ended.", false, terminalNotice);
      } else if (frame.event === "revoked") {
        source.close();
        showPair("This browser was revoked from Dawsha. Pair again to reconnect.");
      } else if (frame.event === "denied") {
        source.close();
        stream = null;
        streamTerminalId = null;
        void loadState(false);
      }
    } catch {
      setNotice("Received invalid terminal output.", true, terminalNotice);
    }
  });
  source.addEventListener("close", () => {
    if (stream !== source) return;
    stream = null;
    streamTerminalId = null;
    setConnection("offline", "Cannot reach your PC · retrying");
    setStreamStatus("Reconnecting", "connecting");
  });
  source.onerror = () => {
    if (stream === source) {
      stream = null;
      streamTerminalId = null;
      source.close();
      setConnection("offline", "Cannot reach your PC · retrying");
      setStreamStatus("Reconnecting", "connecting");
    }
  };
}
function relativeTime(timestamp) {
  const minutes = Math.max(0, Math.round((Date.now() - timestamp) / 6e4));
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.round(hours / 24);
  if (days < 7) return `${days}d ago`;
  return new Intl.DateTimeFormat(void 0, { month: "short", day: "numeric" }).format(timestamp);
}
function cardMeta(agent, title, subtitle) {
  const meta = document.createElement("span");
  meta.className = "session-card-meta";
  meta.append(makeAgentMark(agent));
  const text = document.createElement("span");
  text.className = "session-card-copy";
  appendLabel(text, "session-card-title", title);
  appendLabel(text, "session-card-project", subtitle);
  meta.append(text);
  return meta;
}
function chevron() {
  const mark = document.createElement("span");
  mark.className = "row-chevron";
  mark.setAttribute("aria-hidden", "true");
  mark.textContent = "›";
  return mark;
}
function renderSessionOverview() {
  if (!state) return;
  const projects = state.projects;
  sessionProjectFilter.replaceChildren();
  const allProjects = document.createElement("option");
  allProjects.value = "";
  allProjects.textContent = "All projects";
  sessionProjectFilter.append(allProjects);
  for (const project of projects) {
    const option = document.createElement("option");
    option.value = project.id;
    option.textContent = project.name;
    sessionProjectFilter.append(option);
  }
  sessionProjectFilter.value = selectedProjectFilter ?? "";
  const matchesProject = (projectId) => !selectedProjectFilter || projectId === selectedProjectFilter;
  const running = state.terminals.filter((item) => matchesProject(item.projectId));
  const resumable = projects.flatMap((project) => project.sessions.filter((session) => matchesProject(project.id)).map((session) => ({ project, session }))).sort((a, b) => b.session.modifiedAt - a.session.modifiedAt).slice(0, 30);
  document.querySelector("#session-count").textContent = `${running.length} running`;
  document.querySelector("#active-session-count").textContent = String(running.length);
  document.querySelector("#recent-session-count").textContent = String(resumable.length);
  document.querySelector("#sessions-empty").hidden = running.length > 0 || resumable.length > 0;
  document.querySelector("#active-sessions-section").hidden = running.length === 0;
  document.querySelector("#recent-sessions-section").hidden = resumable.length === 0;
  document.querySelector("#recent-sessions-empty").hidden = resumable.length !== 0 || running.length === 0;
  document.querySelector("#empty-new-session").hidden = !state.permissions.sessionControl || projects.length === 0;
  activeSessions.replaceChildren(...running.map((item) => {
    const project = projects.find((candidate) => candidate.id === item.projectId);
    const agentName = item.agent ? AGENT_NAMES[item.agent] : "Agent";
    const row = button("", `session-card running-card${item.id === activeTerminalId ? " active" : ""}`, () => openTerminal(item.id));
    row.setAttribute("aria-label", `Open ${agentName} session in ${project?.name ?? "workspace"}`);
    const live = document.createElement("span");
    live.className = "live-pill";
    live.textContent = "Live";
    row.append(cardMeta(item.agent ?? "codex", project?.name ?? "Workspace", `${agentName} · started ${relativeTime(item.startedAt)}`), live, chevron());
    return row;
  }));
  recentSessions.replaceChildren(...resumable.map(({ project, session }) => {
    const row = document.createElement("article");
    row.className = "session-card recent-card";
    row.append(cardMeta(session.agent, session.title || "Untitled session", `${project.name} · ${AGENT_NAMES[session.agent]} · ${relativeTime(session.modifiedAt)}`));
    if (state?.permissions.sessionControl) {
      const resume = button("Resume", "quiet-button resume-button", () => void createSession(project.id, session.agent, session.id));
      resume.dataset.resumeSession = session.id;
      resume.setAttribute("aria-label", `Resume ${session.title || "session"} in ${project.name} with ${AGENT_NAMES[session.agent]}`);
      row.append(resume);
    } else appendLabel(row, "read-only-label", "Read only");
    return row;
  }));
}
function renderProjects() {
  if (!state) return;
  const projects = state.projects;
  const canStartSessions = state.permissions.sessionControl;
  document.querySelector("#project-count").textContent = `${projects.length} ${projects.length === 1 ? "project" : "projects"}`;
  document.querySelector("#projects-empty").hidden = projects.length > 0;
  projectGrid.replaceChildren(...projects.map((project) => {
    const terminals = projectTerminals(project.id);
    const card = document.createElement("article");
    card.className = "project-card";
    card.id = `project-card-${project.id}`;
    const heading = document.createElement("div");
    heading.className = "project-card-heading";
    const icon = document.createElement("span");
    icon.className = "project-glyph";
    icon.setAttribute("aria-hidden", "true");
    icon.textContent = project.name.trim().slice(0, 1).toUpperCase() || "D";
    const title = document.createElement("div");
    appendLabel(title, "project-name", project.name);
    appendLabel(title, "project-agent", `${AGENT_NAMES[project.defaultAgent]} default`);
    heading.append(icon, title);
    card.append(heading);
    const stats = document.createElement("div");
    stats.className = "project-stats";
    appendLabel(stats, "", `${terminals.length} running`);
    appendLabel(stats, "", `${project.sessions.length} recent`);
    card.append(stats);
    const recent = project.sessions.slice(0, 2);
    if (recent.length) {
      const preview = document.createElement("div");
      preview.className = "project-recent";
      for (const session of recent) {
        const line = document.createElement("div");
        line.className = "project-recent-row";
        line.append(makeAgentMark(session.agent));
        appendLabel(line, "", session.title || "Untitled session");
        preview.append(line);
      }
      card.append(preview);
    } else {
      const preview = document.createElement("p");
      preview.className = "project-recent project-recent-empty";
      preview.textContent = "No recent sessions yet.";
      card.append(preview);
    }
    const actions = document.createElement("div");
    actions.className = "project-card-actions";
    const viewSessions = button("View sessions", "secondary-button", () => {
      selectedProjectFilter = project.id;
      setView("sessions");
    });
    actions.append(viewSessions);
    if (canStartSessions) {
      const start = button("New session", "quiet-button", () => showSessionDialog(project.id));
      start.id = `project-start-${project.id}`;
      actions.append(start);
    }
    card.append(actions);
    return card;
  }));
}
function renderTerminalSessions() {
  if (!state) return;
  const focusedSessionId = document.activeElement instanceof HTMLElement && terminalSessions.contains(document.activeElement) ? document.activeElement.id : null;
  const running = state.terminals.filter((item) => item.agent !== null);
  terminalSessionCount.textContent = String(running.length);
  terminalSessions.replaceChildren(...running.map((item) => {
    const project = state?.projects.find((entry) => entry.id === item.projectId);
    const option = button("", "terminal-session-option", () => openTerminal(item.id));
    option.id = `terminal-session-${item.id}`;
    option.setAttribute("aria-pressed", String(item.id === activeTerminalId));
    const meta = document.createElement("span");
    meta.className = "terminal-session-option-meta";
    meta.append(makeAgentMark(item.agent));
    const copy = document.createElement("span");
    copy.className = "terminal-session-option-copy";
    appendLabel(copy, "terminal-session-agent", AGENT_NAMES[item.agent]);
    appendLabel(copy, "terminal-session-project", project?.name ?? "Unknown project");
    meta.append(copy);
    option.append(meta);
    return option;
  }));
  if (focusedSessionId) {
    document.getElementById(focusedSessionId)?.focus({ preventScroll: true });
  }
}
function renderTerminal() {
  if (!state) return;
  renderTerminalSessions();
  const project = state.projects.find((item) => item.id === activeProjectId) ?? state.projects[0] ?? null;
  if (project && activeProjectId !== project.id) activeProjectId = project.id;
  const current = state.terminals.find((item) => item.id === activeTerminalId);
  const stopButton = document.querySelector("#terminal-stop-session");
  stopButton.hidden = !(current?.remoteManaged && state.permissions.sessionControl);
  stopButton.disabled = controlBusy;
  document.querySelector("#active-project-name").textContent = project?.name ?? "No configured projects";
  const title = document.querySelector("#terminal-title");
  const connection2 = document.querySelector("#terminal-connection");
  terminalNotice.hidden = true;
  if (!current) {
    terminalElement.hidden = true;
    terminalEmpty.hidden = false;
    composeHost.replaceChildren();
    terminalReadonly.hidden = true;
    setStreamStatus(activeTerminalId ? "Waiting" : "No session", "offline");
    const starting = Boolean(activeTerminalId && !activeTerminalSeen && Date.now() - activeTerminalRequestedAt < 3e4);
    if (activeTerminalId && !starting && streamTerminalId === activeTerminalId) {
      stream?.close();
      stream = null;
      streamTerminalId = null;
    }
    terminalEmpty.replaceChildren(
      Object.assign(document.createElement("p"), { className: "eyebrow", textContent: activeTerminalId ? starting ? "Starting session" : "Session ended" : "No active terminal" }),
      Object.assign(document.createElement("h2"), { textContent: activeTerminalId ? starting ? "Connecting to your session" : "This session is no longer active" : "Choose a session" }),
      Object.assign(document.createElement("p"), { textContent: activeTerminalId ? starting ? "Dawsha is opening the terminal. This view will connect as soon as it is ready." : "Return to Sessions to resume it or choose another terminal." : "Choose a running session or resume one from the Sessions view." })
    );
    if (activeTerminalId && !starting) terminalEmpty.append(button("Back to sessions", "primary-button", () => setView("sessions")));
    if (!activeTerminalId && state.permissions.sessionControl && project) {
      terminalEmpty.append(button("New session", "primary-button", () => showSessionDialog(project.id)));
    }
    title.textContent = activeTerminalId ? starting ? "Starting…" : "Session ended" : "No active terminal";
    connection2.textContent = state.permissions.terminalInput ? "Input enabled" : "Read only";
    connection2.classList.toggle("live", state.permissions.terminalInput);
    return;
  }
  activeTerminalSeen = true;
  terminalEmpty.hidden = true;
  terminalElement.hidden = false;
  title.textContent = `${current.agent ? AGENT_NAMES[current.agent] : "Agent"} · started ${relativeTime(current.startedAt)}`;
  document.querySelector("#terminal-session-id").textContent = `${current.agent ? AGENT_NAMES[current.agent] : "Agent"} session`;
  connection2.textContent = state.permissions.terminalInput ? "Input enabled" : "Read only";
  connection2.classList.toggle("live", state.permissions.terminalInput);
  terminalReadonly.hidden = state.permissions.terminalInput;
  if (state.permissions.fullOutput === false) {
    stream?.close();
    stream = null;
    streamTerminalId = null;
    terminalElement.hidden = true;
    terminalEmpty.hidden = false;
    terminalEmpty.replaceChildren(
      Object.assign(document.createElement("h2"), { textContent: "Full terminal output is off" }),
      Object.assign(document.createElement("p"), { textContent: `${current.agent ? AGENT_NAMES[current.agent] : "The agent"} is running. Your phone shows questions and status lines only. To read the terminal here, turn on “Read full terminal output” in Remote Access on your PC.` })
    );
    setStreamStatus("Status only", "offline");
    terminalDimensions.textContent = "";
  } else {
    const view = ensureTerminal();
    const touchInput = window.matchMedia("(pointer: coarse)").matches;
    view.options.disableStdin = !state.permissions.terminalInput || touchInput;
    if (streamTerminalId !== current.id) view.reset();
    attachOutput(current.id);
    requestAnimationFrame(fitTerminal);
  }
  const existingComposer = composeHost.querySelector("#terminal-compose");
  if (state.permissions.terminalInput && existingComposer && composeHost.dataset.terminalId === current.id) return;
  composeHost.replaceChildren();
  if (state.permissions.terminalInput) {
    composeHost.dataset.terminalId = current.id;
    const form = document.createElement("form");
    form.id = "terminal-compose";
    form.className = "terminal-compose";
    const input = document.createElement("textarea");
    input.id = "terminal-input";
    input.className = "terminal-input";
    input.rows = 1;
    input.maxLength = 4096;
    input.placeholder = `Message ${current.agent ? AGENT_NAMES[current.agent] : "the agent"}…`;
    input.setAttribute("aria-label", "Terminal input");
    input.setAttribute("enterkeyhint", "send");
    const send = document.createElement("button");
    send.id = "terminal-send";
    send.className = "terminal-send";
    send.type = "submit";
    send.innerHTML = '<svg aria-hidden="true" viewBox="0 0 16 16" width="18" height="18"><path d="M8 13V3.5M3.5 8 8 3.5 12.5 8" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>';
    send.setAttribute("aria-label", "Send input to the active session");
    const status2 = document.createElement("p");
    status2.id = "terminal-compose-status";
    status2.className = "terminal-compose-status";
    status2.setAttribute("role", "status");
    status2.setAttribute("aria-live", "polite");
    status2.hidden = true;
    input.setAttribute("aria-describedby", status2.id);
    const box = document.createElement("div");
    box.className = "terminal-compose-box";
    const footer = document.createElement("div");
    footer.className = "terminal-compose-footer";
    const keys = document.createElement("div");
    keys.className = "terminal-key-row";
    keys.setAttribute("aria-label", "Terminal keys");
    const terminalKeys = [
      { label: "Esc", key: "escape", data: "\x1B", name: "Escape" },
      { label: "↑", key: "up", data: "\x1B[A", name: "Up arrow" },
      { label: "↓", key: "down", data: "\x1B[B", name: "Down arrow" },
      { label: "Tab", key: "tab", data: "	", name: "Tab" },
      { label: "⏎", key: "enter", data: "\r", name: "Enter" },
      { label: "^C", key: "interrupt", data: "", name: "Ctrl+C" }
    ];
    for (const item of terminalKeys) {
      const keyButton = button(item.label, "terminal-key", () => {
        void sendInput(item.data);
      }, `Send ${item.name} to the terminal`);
      keyButton.dataset.terminalKey = item.key;
      keys.append(keyButton);
    }
    for (const control of [send, ...keys.querySelectorAll("button")]) {
      control.addEventListener("mousedown", (event) => {
        if (document.activeElement === input) event.preventDefault();
      });
    }
    const autosize = () => {
      input.style.height = "auto";
      input.style.height = `${Math.min(input.scrollHeight, compactLayout.matches ? 132 : 168)}px`;
      send.classList.toggle("ready", input.value.trim().length > 0);
    };
    let sending = false;
    const submit2 = async () => {
      if (sending || !input.value.trim() || !activeTerminalId) return;
      sending = true;
      send.disabled = true;
      status2.hidden = false;
      status2.classList.remove("error");
      status2.textContent = "Sending…";
      const draft2 = input.value;
      const sessionId = activeTerminalId;
      let typed = false;
      try {
        await postTerminalInput(sessionId, draft2);
        typed = true;
        await wait(SUBMIT_ENTER_DELAY_MS);
        await postTerminalInput(sessionId, "\r");
        if (input.value === draft2) {
          input.value = "";
          status2.hidden = true;
          status2.textContent = "";
        } else {
          status2.textContent = "Sent. Your newer text is still here.";
        }
      } catch (error) {
        if (error instanceof RemoteRequestError && error.status === 401) {
          showPair("This browser pairing has expired or was revoked.");
          status2.textContent = "Pair this browser again before sending.";
        } else if (typed) {
          if (input.value === draft2) input.value = "";
          status2.classList.add("error");
          status2.textContent = `Your text reached the session but Enter was not sent. Tap ⏎ to submit it. ${error instanceof Error ? error.message : ""}`.trim();
        } else {
          status2.classList.add("error");
          status2.textContent = `Not sent. Your text is still here. ${error instanceof Error ? error.message : "Retry when the connection is ready."}`;
        }
      } finally {
        sending = false;
        send.disabled = false;
        autosize();
      }
    };
    input.addEventListener("input", () => {
      autosize();
      if (!sending) status2.hidden = true;
    });
    input.addEventListener("keydown", (event) => {
      if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
      event.preventDefault();
      void submit2();
    });
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      void submit2();
    });
    footer.append(keys, send);
    box.append(input, footer);
    form.append(status2, box);
    composeHost.append(form);
    autosize();
  } else {
    delete composeHost.dataset.terminalId;
  }
}
function render() {
  if (!state) return;
  pairView.hidden = true;
  disconnectedView.hidden = true;
  workspaceView.hidden = false;
  remoteNav.hidden = false;
  logoutButton.hidden = false;
  if (reachable) setConnection("online", "Connected to your PC");
  const canStart = state.permissions.sessionControl && state.projects.length > 0;
  document.querySelector("#remote-new-session").hidden = !canStart;
  document.querySelector("#empty-new-session").hidden = !canStart;
  showTabs();
  approvalsView.hidden = currentView !== "approvals";
  setApprovalsEnabled(state.permissions.approvals === true);
  setApprovalsVisible(currentView === "approvals");
  chatView.hidden = currentView !== "chat";
  setChatVisible(currentView === "chat");
  sessionsView.hidden = currentView !== "sessions";
  projectsView.hidden = currentView !== "projects";
  terminalView.hidden = currentView !== "terminal";
  if (currentView === "sessions") renderSessionOverview();
  else if (currentView === "projects") renderProjects();
  else if (currentView === "terminal") renderTerminal();
}
async function loadState(initial) {
  try {
    const next = await apiRequest("state");
    if (!next || !Array.isArray(next.projects) || !Array.isArray(next.terminals)) throw new Error("Dawsha returned an invalid state.");
    state = next;
    reachable = true;
    if (initial && !viewChosen && next.permissions.approvals === true) currentView = "approvals";
    if (!activeProjectId || !state.projects.some((item) => item.id === activeProjectId)) {
      activeProjectId = state.terminals.find((item) => item.projectId && state?.projects.some((project) => project.id === item.projectId))?.projectId ?? state.projects[0]?.id ?? null;
    }
    if (activeTerminalId && !state.terminals.some((item) => item.id === activeTerminalId) && currentView !== "terminal") activeTerminalId = null;
    if (!activeTerminalId && activeProjectId) activeTerminalId = projectTerminals(activeProjectId)[0]?.id ?? null;
    setNotice("");
    render();
  } catch (error) {
    if (error instanceof RemoteRequestError && error.status === 401) {
      if (state) showPair("This browser is not paired or its access was revoked.");
      else showPair();
      return;
    }
    const message2 = error instanceof Error ? error.message : "Dawsha could not be reached.";
    reachable = false;
    if (initial) showDisconnected(message2);
    else {
      setConnection("offline", "Cannot reach your PC · retrying");
      setNotice(message2, true);
    }
  }
}
pairForm.addEventListener("submit", (event) => {
  event.preventDefault();
  const code = document.querySelector("#pairing-code").value.trim();
  const deviceName = document.querySelector("#device-name").value.trim();
  const submit2 = document.querySelector("#pair-submit");
  submit2.disabled = true;
  pairError.hidden = true;
  void apiRequest("pair", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code, deviceName }) }).then(() => loadState(true)).catch((error) => {
    pairError.textContent = error instanceof Error ? error.message : "Pairing failed.";
    pairError.hidden = false;
  }).finally(() => {
    submit2.disabled = false;
  });
});
document.querySelector("#remote-retry").addEventListener("click", () => void loadState(true));
buildTabs();
window.addEventListener("dawsha-open-approvals", () => setView("approvals"));
initApprovals({
  root: document.querySelector("#approvals-root"),
  host: {
    request: apiRequest,
    endpoint,
    onBadge: (count) => {
      const badge = document.querySelector("#approvals-badge");
      badge.textContent = String(count);
      badge.hidden = count === 0;
    },
    onUnpaired: () => showPair("This browser was revoked from Dawsha. Pair again to reconnect.")
  }
});
initChat({
  root: document.querySelector("#chat-root"),
  host: {
    request: apiRequest,
    sessions: () => (state?.terminals ?? []).filter((item) => item.agent === "claude" || item.agent === "codex").map((item) => {
      const project = state?.projects.find((candidate) => candidate.id === item.projectId);
      return { id: item.id, agent: item.agent, label: [AGENT_NAMES[item.agent], project?.name].filter(Boolean).join(" · ") };
    }),
    preferred: () => activeTerminalId,
    canSend: () => state?.permissions.terminalInput === true,
    refreshState: () => {
      void loadState(false);
    },
    onUnpaired: () => showPair("This browser pairing has expired or was revoked.")
  }
});
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) {
    reconnectApprovals();
    void refresh();
    refreshChat();
  }
});
document.querySelector("#remote-new-session").addEventListener("click", () => showSessionDialog(activeProjectId ?? void 0));
document.querySelector("#empty-new-session").addEventListener("click", () => showSessionDialog(activeProjectId ?? void 0));
document.querySelector("#terminal-back").addEventListener("click", () => setView("sessions"));
sessionProjectFilter.addEventListener("change", () => {
  selectedProjectFilter = sessionProjectFilter.value || null;
  renderSessionOverview();
});
newSessionProject.addEventListener("change", () => {
  const project = state?.projects.find((item) => item.id === newSessionProject.value);
  if (project) newSessionAgent.value = project.defaultAgent;
});
newSessionForm.addEventListener("submit", (event) => {
  event.preventDefault();
  if (!REMOTE_AGENTS.includes(newSessionAgent.value)) return;
  void createSession(newSessionProject.value, newSessionAgent.value);
});
document.querySelector("#new-session-close").addEventListener("click", () => newSessionDialog.close());
document.querySelector("#new-session-cancel").addEventListener("click", () => newSessionDialog.close());
logoutButton.addEventListener("click", () => {
  void apiRequest("logout", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" }).catch(() => void 0).finally(() => showPair());
});
document.querySelector("#terminal-stop-session").addEventListener("click", () => {
  if (activeTerminalId) void stopRemoteSession(activeTerminalId);
});
window.addEventListener("resize", () => {
  window.clearTimeout(terminalResizeTimer);
  terminalResizeTimer = window.setTimeout(() => requestAnimationFrame(fitTerminal), 120);
});
const syncViewportHeight = () => {
  const height = window.visualViewport?.height ?? window.innerHeight;
  document.documentElement.style.setProperty("--app-height", `${Math.round(height)}px`);
};
window.visualViewport?.addEventListener("resize", syncViewportHeight);
new ResizeObserver(() => document.documentElement.style.setProperty("--header-height", `${remoteHeader.offsetHeight}px`)).observe(remoteHeader);
syncViewportHeight();
window.addEventListener("focus", () => void loadState(false));
window.setInterval(() => {
  if (!document.hidden && state) void loadState(false);
}, 5e3);
if (location.hash === "#approvals") {
  currentView = "approvals";
  viewChosen = true;
  history.replaceState(null, "", location.pathname + location.search);
}
void loadState(true);
