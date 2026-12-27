const state = {
  view: "fleet",
  runners: [],
  jobs: [],
  selectedJob: null,
  engagement: "default",
  artifact: null,
  taskerSession: null,
  eventSource: null,
  helpTab: "guide",
  lastFocus: null,
};

const HELP = {
  guide: `
    <h3>How the control plane fits together</h3>
    <p>Use this portal or the TUI against <code>foundry-cp serve</code>. Confirm the engagement, inventory, and role catalog first. Then start local runners if needed, set a runner mode, dispatch scoped work, collect L2 artifacts, and promote an approved L3 report.</p>
    <h3>Typical workflow</h3>
    <ul>
      <li><strong>Fleet</strong> — inspect runners, change human / assist / bot mode, start or stop local QEMU VMs.</li>
      <li><strong>Dispatch</strong> — send one scoped task to a reachable runner.</li>
      <li><strong>Live Runs</strong> — watch parsed events, stats, and the live report.</li>
      <li><strong>Reports</strong> — collect artifacts from a runner and inspect L2 files.</li>
      <li><strong>Roles</strong> — review built-in roles and add custom roles using configured prefixes.</li>
      <li><strong>Tasker</strong> — plan multi-runner work, approve tasks, then dispatch.</li>
      <li><strong>QA / Reports</strong> — review collected L2 evidence and promote to L3 after approval.</li>
    </ul>
    <h3>If data does not load</h3>
    <p>Start the daemon from the repository root, or set <code>FOUNDRY_ROOT</code>. Engagement defaults to <code>default</code> unless <code>FOUNDRY_ENGAGEMENT</code> is set. Inventory defaults to <code>orchestrator/runners.conf</code>, then the example inventory.</p>
  `,
  fleet: `
    <h3>Fleet</h3>
    <p>Each card is one inventory runner. Reachability comes from an SSH probe. Local QEMU controls appear when the SSH host, or the resolved SSH config <code>HostName</code>, is loopback.</p>
    <ul>
      <li><strong>HUMAN / ASSIST / BOT</strong> change the runner mode over SSH.</li>
      <li><strong>START VM / STOP VM</strong> control a local QEMU guest. Remote hypervisors stay marked remote.</li>
      <li>The activity stream shows parsed events from the newest job. Export Report downloads the current report text.</li>
    </ul>
  `,
  dispatch: `
    <h3>Dispatch</h3>
    <p>Send one scoped task to a runner that is reachable over SSH. Include the objective, in-scope targets, and constraints. The engagement id isolates collected artifacts.</p>
    <ul>
      <li>Choose the runner that owns the role for this work.</li>
      <li>Dispatch opens Live Runs and follows the job event stream.</li>
    </ul>
  `,
  runs: `
    <h3>Live Runs</h3>
    <p>Select a job to follow its parsed event timeline, token/tool stats, and live report. Events are structured summaries, not raw JSON dumps.</p>
  `,
  reports: `
    <h3>Reports</h3>
    <p>Collect pulls runner artifacts into the engagement L2 store. Pick a collected file to preview it, then download if needed.</p>
    <ul>
      <li>Enter the runner name and engagement id, then Collect.</li>
      <li>Markdown reports render in the viewer. Event logs render as a parsed timeline.</li>
    </ul>
  `,
  roles: `
    <h3>Roles</h3>
    <p>The catalog lists built-in and custom roles from the configured roles file. Prefixes come from the naming config so deployments can rebrand runner names without code changes.</p>
    <ul>
      <li>Built-in roles are edited in the roles YAML, not deleted here.</li>
      <li>Save Custom Role adds a custom entry with the selected prefix, scope, and network policy.</li>
    </ul>
  `,
  tasker: `
    <h3>Tasker</h3>
    <p>Describe the objective, in-scope targets, and constraints. Plan asks the Tasker model for role-scoped tasks. Review or edit the prompts, then dispatch approved tasks. Stop cancels the session.</p>
    <ul>
      <li>Leave autonomous unchecked to approve the plan yourself.</li>
      <li>Runners must be in bot mode before Tasker dispatch.</li>
    </ul>
  `,
  qa: `
    <h3>QA / Reports</h3>
    <p>Review L2 scores collected artifacts for the engagement. Promote to L3 writes the deliverable only after an approved verdict and confirmation.</p>
    <ul>
      <li><strong>REVIEW L2</strong> runs the QA model against collected evidence.</li>
      <li><strong>PROMOTE TO L3</strong> publishes the deliverable when the gate passes.</li>
      <li>Export Report downloads the L3 markdown when it exists.</li>
    </ul>
  `,
};

const $ = (id) => document.getElementById(id);

function tickClock() {
  const d = new Date();
  $("clock").textContent = d.toISOString().slice(11, 19) + " UTC";
}
setInterval(tickClock, 1000);
tickClock();

document.querySelectorAll(".nav-item").forEach((btn) => {
  btn.addEventListener("click", () => showView(btn.dataset.view));
});

function showView(name) {
  state.view = name;
  document.querySelectorAll(".nav-item").forEach((b) => b.classList.toggle("active", b.dataset.view === name));
  document.querySelectorAll(".view").forEach((v) => v.classList.toggle("active", v.id === "view-" + name));
  if (name === "reports") loadArtifacts();
  if (name === "roles") loadRoles();
  if (name === "runs") loadJobs();
  if (name === "qa") loadQa();
  if (!$("help-dialog").hidden && state.helpTab === "page") renderHelp();
}

function setBanner(id, message, isError) {
  const el = $(id);
  if (!el) return;
  if (!message) {
    el.textContent = "";
    el.classList.add("hidden");
    el.classList.remove("error");
    return;
  }
  el.textContent = message;
  el.classList.remove("hidden");
  el.classList.toggle("error", !!isError);
}

function emptyState(message) {
  return `<div class="pane-foot">${escapeHtml(message)}</div>`;
}

async function api(path, opts) {
  const res = await fetch(path, opts);
  const text = await res.text();
  let data = {};
  try { data = text ? JSON.parse(text) : {}; } catch { data = { text }; }
  if (!res.ok) throw new Error(data.error || res.statusText);
  return data;
}

function escapeHtml(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"
  }[c]));
}

function renderMarkdown(src) {
  const escaped = escapeHtml(src || "");
  return escaped
    .replace(/^### (.*)$/gm, "<h3>$1</h3>")
    .replace(/^## (.*)$/gm, "<h2>$1</h2>")
    .replace(/^# (.*)$/gm, "<h1>$1</h1>")
    .replace(/\*\*(.*?)\*\*/g, "<strong>$1</strong>")
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/^(CRITICAL|HIGH|MEDIUM|LOW)\b/gm, '<span class="sev $1">$1</span>')
    .replace(/\n/g, "<br>");
}

function badgeFor(runner) {
  const role = (runner.role || "").toLowerCase();
  if (role.includes("red") || role === "web-pro") return '<span class="badge red">ROLE: ' + escapeHtml(runner.role).toUpperCase() + "</span>";
  if (role.includes("web")) return '<span class="badge amber">ROLE: WEB</span>';
  return '<span class="badge">' + escapeHtml(runner.role || "role") + "</span>";
}

function statusBadge(runner) {
  if (runner.live && runner.live.reachable) {
    const mode = (runner.live.mode || "").toLowerCase();
    if (mode === "bot") return '<span class="badge green">RUNNING</span>';
    if (mode === "assist") return '<span class="badge amber">IDLE</span>';
    return '<span class="badge green">REACHABLE</span>';
  }
  return '<span class="badge">STOPPED</span>';
}

function renderFleet() {
  const root = $("fleet-cards");
  const select = $("dispatch-runner");
  select.innerHTML = "";
  $("collect-runner").placeholder = "runner name";
  if (!state.runners.length) {
    root.innerHTML = emptyState("No runners loaded. Check the inventory path and API error above.");
    return;
  }
  root.innerHTML = state.runners.map((r) => {
    const mode = ((r.live && r.live.mode) || "n/a").toLowerCase();
    const vm = (r.vm && r.vm.state) || "unavailable";
    const opt = document.createElement("option");
    opt.value = r.name; opt.textContent = r.name;
    select.appendChild(opt);
    return `<article class="card">
      <h3>${escapeHtml(r.name)} ${badgeFor(r)} ${statusBadge(r)}</h3>
      <div class="meta"><span>MODE: ${escapeHtml((r.live && r.live.mode) || "n/a")}</span><span>VM: ${escapeHtml(vm)}</span></div>
      <div class="meta"><span>SSH: ${escapeHtml(r.target)}:${r.port}</span><span>${escapeHtml((r.live && r.live.hostname) || "")}</span></div>
      <div class="modes">
        ${["human","assist","bot"].map((m) => `<button data-mode="${m}" data-runner="${escapeHtml(r.name)}" class="${mode===m?"active":""}">${m.toUpperCase()}</button>`).join("")}
      </div>
      <div class="vm-actions">
        <button class="primary" data-vm="start" data-runner="${escapeHtml(r.name)}">START VM</button>
        <button data-vm="stop" data-runner="${escapeHtml(r.name)}">STOP VM</button>
      </div>
    </article>`;
  }).join("");
  root.querySelectorAll("[data-mode]").forEach((btn) => {
    btn.onclick = async () => {
      try {
        await api(`/api/runners/${btn.dataset.runner}/mode`, {
          method: "POST", headers: {"Content-Type":"application/json"},
          body: JSON.stringify({ mode: btn.dataset.mode })
        });
        await refresh();
      } catch (e) { alert(e.message); }
    };
  });
  root.querySelectorAll("[data-vm]").forEach((btn) => {
    btn.onclick = async () => {
      try {
        await api(`/api/runners/${btn.dataset.runner}/vm/${btn.dataset.vm}`, { method: "POST" });
        await refresh();
      } catch (e) { alert(e.message); }
    };
  });
}

function renderEvents(target, events) {
  target.innerHTML = (events || []).map((e) =>
    `<div class="event"><span class="k">${escapeHtml(e.kind)}</span> ${escapeHtml(e.summary || "")}</div>`
  ).join("") || "<div class='pane-foot'>No events yet.</div>";
}

async function applyBranding() {
  try {
    const naming = await api("/api/naming");
    const theme = naming.theme || "droid";
    document.body.dataset.theme = theme;
    if (theme && theme !== "droid") {
      document.querySelector(".brand-name").textContent = theme;
      document.title = theme + " Fleet Control Plane";
    }
  } catch {
    /* keep the built-in labels if naming cannot be loaded */
  }
}

async function refresh() {
  try {
    const health = await api("/api/health");
    $("health-pill").textContent = health.status === "ok" ? "SYS-OK" : "SYS-ERR";
    const cfg = await api("/api/config");
    state.engagement = cfg.engagement || "default";
    $("dispatch-engagement").value = state.engagement;
    $("collect-engagement").value = state.engagement;
    $("tasker-engagement").value = state.engagement;
    $("qa-engagement").value = state.engagement;
    try {
      const runners = await api("/api/runners");
      if (!Array.isArray(runners)) throw new Error(runners.error || "runners response was not a list");
      state.runners = runners;
      setBanner("fleet-error", "", false);
    } catch (e) {
      state.runners = [];
      setBanner("fleet-error", "Could not load runners: " + e.message, true);
    }
    renderFleet();
    try {
      const jobs = await api("/api/runs");
      state.jobs = Array.isArray(jobs) ? jobs : [];
    } catch (e) {
      state.jobs = [];
      setBanner("fleet-error", "Could not load runs: " + e.message, true);
    }
    if (state.jobs[0]) {
      renderEvents($("activity"), state.jobs[0].events);
      $("fleet-report").innerHTML = renderMarkdown(state.jobs[0].report || "No report yet.");
    } else if (!$("fleet-report").innerHTML) {
      $("fleet-report").innerHTML = renderMarkdown("No report yet.");
    }
    if (state.view === "runs") renderJobs();
    if (state.view === "roles") loadRoles();
  } catch (e) {
    $("health-pill").textContent = "SYS-ERR";
    setBanner("fleet-error", "Control plane API error: " + e.message, true);
  }
}

$("clear-stream").onclick = () => { $("activity").innerHTML = ""; };
$("export-report").onclick = () => {
  const blob = new Blob([$("fleet-report").innerText], { type: "text/markdown" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = "report.md";
  a.click();
};

$("dispatch-form").onsubmit = async (ev) => {
  ev.preventDefault();
  try {
    const job = await api("/api/dispatch", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        runner: $("dispatch-runner").value,
        engagement: $("dispatch-engagement").value,
        task: $("dispatch-task").value,
      }),
    });
    state.selectedJob = job.id;
    showView("runs");
    watchJob(job.id);
  } catch (e) { alert(e.message); }
};

function renderJobs() {
  $("run-list").innerHTML = state.jobs.map((j) =>
    `<div class="role-row"><button class="ghost" data-job="${escapeHtml(j.id)}">${escapeHtml(j.runner)} · ${escapeHtml(j.status)}</button><span>${escapeHtml(j.id.slice(0,8))}</span></div>`
  ).join("") || emptyState("No live jobs.");
  $("run-list").querySelectorAll("[data-job]").forEach((btn) => {
    btn.onclick = () => watchJob(btn.dataset.job);
  });
}

async function loadJobs() {
  try {
    const jobs = await api("/api/runs");
    state.jobs = Array.isArray(jobs) ? jobs : [];
    renderJobs();
  } catch (e) {
    $("run-list").innerHTML = emptyState("Could not load jobs: " + e.message);
  }
}

function watchJob(id) {
  state.selectedJob = id;
  if (state.eventSource) state.eventSource.close();
  $("run-events").innerHTML = "";
  const es = new EventSource(`/api/runs/${id}/events`);
  state.eventSource = es;
  es.addEventListener("foundry", (msg) => {
    const ev = JSON.parse(msg.data);
    $("run-events").insertAdjacentHTML("beforeend",
      `<div class="event"><span class="k">${escapeHtml(ev.kind)}</span> ${escapeHtml(ev.summary || "")}</div>`);
    $("activity").insertAdjacentHTML("beforeend",
      `<div class="event"><span class="k">${escapeHtml(ev.kind)}</span> ${escapeHtml(ev.summary || "")}</div>`);
  });
  const poll = setInterval(async () => {
    try {
      const job = await api(`/api/runs/${id}`);
      $("run-report").innerHTML = renderMarkdown(job.report || "");
      $("fleet-report").innerHTML = renderMarkdown(job.report || "");
      $("run-stats").textContent = `tools ${job.stats.tool_calls} · tokens in ${job.stats.tokens_input} / out ${job.stats.tokens_output} · ${job.status}`;
      if (job.status !== "running" && job.status !== "queued") clearInterval(poll);
    } catch { clearInterval(poll); }
  }, 1000);
}

$("collect-btn").onclick = async () => {
  try {
    await api("/api/collect", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        runner: $("collect-runner").value,
        engagement: $("collect-engagement").value,
        run_id: "all",
      }),
    });
    await loadArtifacts();
  } catch (e) { alert(e.message); }
};

async function loadArtifacts() {
  try {
    const engagements = await api("/api/engagements");
    let html = "";
    for (const eng of engagements) {
      const runs = await api(`/api/engagements/${eng}/runs`);
      html += `<h3>${escapeHtml(eng)}</h3>`;
      html += runs.map((r) =>
        `<div class="role-row"><span>${escapeHtml(r.runner)} / ${escapeHtml(r.run_id)}</span>
         <span>${(r.artifacts||[]).map((a) => `<button class="ghost" data-art="${eng}|${r.runner}|${r.run_id}|${a}">${a}</button>`).join(" ")}</span></div>`
      ).join("");
    }
    $("artifact-tree").innerHTML = html || emptyState("No collected artifacts.");
    setBanner("reports-error", "", false);
  } catch (e) {
    $("artifact-tree").innerHTML = emptyState("Could not load artifacts.");
    setBanner("reports-error", "Could not load artifacts: " + e.message, true);
    return;
  }
  $("artifact-tree").querySelectorAll("[data-art]").forEach((btn) => {
    btn.onclick = async () => {
      const [eng, runner, run, name] = btn.dataset.art.split("|");
      const data = await api(`/api/engagements/${eng}/runs/${runner}/${run}/artifact/${name}`);
      state.artifact = { eng, runner, run, name };
      if (name.endsWith(".md")) $("artifact-view").innerHTML = renderMarkdown(data.text);
      else if (name === "events.jsonl") renderEvents($("artifact-view"), data.events);
      else $("artifact-view").innerHTML = `<pre class="mono">${escapeHtml(data.text)}</pre>`;
    };
  });
}

$("download-artifact").onclick = () => {
  if (!state.artifact) return;
  const { eng, runner, run, name } = state.artifact;
  window.location = `/api/engagements/${eng}/runs/${runner}/${run}/download/${name}`;
};

async function loadRoles() {
  try {
    const naming = await api("/api/naming");
    const select = $("role-prefix");
    select.innerHTML = (naming.prefixes || []).map((p) => `<option>${escapeHtml(p)}</option>`).join("");
  } catch { /* keep the current prefix list if naming cannot be loaded */ }
  try {
    const cat = await api("/api/roles");
    const rows = [...(cat.roles||[]), ...(cat.custom_roles||[])];
    $("roles-list").innerHTML = rows.map((r) =>
      `<div class="role-row"><span>${escapeHtml(r.id)} · ${escapeHtml(r.display_name)} · ${escapeHtml(r.droid_prefix)}</span>
       <span>${r.enabled ? "enabled" : "disabled"} ${r.source === "custom" ? `<button class="ghost" data-del="${escapeHtml(r.id)}">delete</button>` : ""}</span></div>`
    ).join("") || emptyState("Role catalog is empty.");
    setBanner("roles-error", "", false);
    $("roles-list").querySelectorAll("[data-del]").forEach((btn) => {
      btn.onclick = async () => {
        try {
          await api(`/api/roles/${btn.dataset.del}`, { method: "DELETE" });
          await loadRoles();
        } catch (e) {
          setBanner("roles-error", "Could not delete role: " + e.message, true);
        }
      };
    });
  } catch (e) {
    $("roles-list").innerHTML = emptyState("Could not load the role catalog.");
    setBanner("roles-error", "Could not load roles: " + e.message, true);
  }
}

$("role-form").onsubmit = async (ev) => {
  ev.preventDefault();
  const id = $("role-id").value;
  try {
  await api("/api/roles", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      id,
      display_name: $("role-name").value,
      source: "custom",
      athena_module: null,
      droid_prefix: $("role-prefix").value,
      droid_instances: [$("role-prefix").value],
      alternate_prefix: null,
      scope: $("role-scope").value,
      model_alias: "runner-" + id,
      everyday_local: null,
      dedicated_local: null,
      secondary_local: null,
      hosted_optional: [],
      context_window: 32768,
      reasoning_effort: "medium",
      network_policy: $("role-net").value,
      airgap: false,
      payloads: [],
      prompt_profile: id,
      allowed_tools: [],
      enabled: true,
    }),
  });
  await loadRoles();
  } catch (e) {
    setBanner("roles-error", "Could not save role: " + e.message, true);
  }
};

$("tasker-form").onsubmit = async (ev) => {
  ev.preventDefault();
  try {
    const session = await api("/api/tasker/sessions", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        objective: $("tasker-objective").value,
        targets: $("tasker-targets").value.split(",").map((s) => s.trim()).filter(Boolean),
        constraints: $("tasker-constraints").value,
        engagement: $("tasker-engagement").value,
        autonomous: $("tasker-auto").checked,
        max_iterations: Number($("tasker-max").value || 3),
      }),
    });
    state.taskerSession = session.id;
    watchTasker(session.id);
  } catch (e) { alert(e.message); }
};

function watchTasker(id) {
  const es = new EventSource(`/api/tasker/sessions/${id}/events`);
  $("tasker-events").innerHTML = "";
  es.addEventListener("tasker", async (msg) => {
    const ev = JSON.parse(msg.data);
    $("tasker-events").insertAdjacentHTML("beforeend",
      `<div class="event"><span class="k">${escapeHtml(ev.state)}</span> ${escapeHtml(ev.message)}</div>`);
    const session = await api(`/api/tasker/sessions/${id}`);
    if (session.plan) {
      $("tasker-plan").innerHTML = `<p>${escapeHtml(session.plan.summary || "")}</p>` +
        (session.plan.tasks || []).map((t, i) =>
          `<div class="card"><strong>${escapeHtml(t.runner)}</strong> · ${escapeHtml(t.role)}
           <textarea data-task="${i}" rows="3">${escapeHtml(t.prompt)}</textarea>
           <div class="meta">${escapeHtml(t.rationale)}</div></div>`
        ).join("");
    }
  });
}

$("tasker-dispatch").onclick = async () => {
  if (!state.taskerSession) return;
  const session = await api(`/api/tasker/sessions/${state.taskerSession}`);
  const tasks = (session.plan && session.plan.tasks) || [];
  document.querySelectorAll("#tasker-plan textarea").forEach((el) => {
    const i = Number(el.dataset.task);
    if (tasks[i]) tasks[i].prompt = el.value;
  });
  try {
    await api(`/api/tasker/sessions/${state.taskerSession}/dispatch`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ tasks }),
    });
  } catch (e) { alert(e.message); }
};

$("tasker-stop").onclick = async () => {
  if (!state.taskerSession) return;
  await api(`/api/tasker/sessions/${state.taskerSession}/stop`, { method: "POST" });
};

$("qa-review").onclick = async () => {
  try {
    const rec = await api("/api/qa/review", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ engagement: $("qa-engagement").value }),
    });
    $("qa-verdict").innerHTML = `<pre class="mono">${escapeHtml(JSON.stringify(rec.verdict, null, 2))}</pre>`;
  } catch (e) { alert(e.message); }
};

$("qa-promote").onclick = async () => {
  try {
    await api("/api/qa/promote", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ engagement: $("qa-engagement").value, confirm: true }),
    });
    await loadQa();
  } catch (e) { alert(e.message); }
};

async function loadQa() {
  const eng = $("qa-engagement").value || state.engagement;
  try {
    const rec = await api(`/api/qa/reviews/${eng}`);
    if (rec && rec.verdict) {
      $("qa-verdict").innerHTML = `<pre class="mono">${escapeHtml(JSON.stringify(rec.verdict, null, 2))}</pre>`;
    } else {
      $("qa-verdict").textContent = "No QA review yet.";
    }
  } catch { $("qa-verdict").textContent = "No QA review yet."; }
  try {
    const del = await api(`/api/qa/deliverable/${eng}`);
    if (del && del.report) $("qa-report").innerHTML = renderMarkdown(del.report);
    else $("qa-report").textContent = "No L3 deliverable yet.";
  } catch { $("qa-report").textContent = "No L3 deliverable yet."; }
}

$("qa-export").onclick = () => {
  window.location = `/api/qa/deliverable/${$("qa-engagement").value}/download`;
};

function typingInField(el) {
  if (!el) return false;
  const tag = (el.tagName || "").toLowerCase();
  return tag === "input" || tag === "textarea" || tag === "select" || el.isContentEditable;
}

function renderHelp() {
  const tab = state.helpTab === "page" ? state.view : "guide";
  $("help-body").innerHTML = HELP[tab] || HELP.guide;
  document.querySelectorAll(".help-tab").forEach((btn) => {
    const active = btn.dataset.helpTab === state.helpTab;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
}

function openHelp(tab) {
  state.helpTab = tab || "guide";
  state.lastFocus = document.activeElement;
  const dialog = $("help-dialog");
  dialog.hidden = false;
  dialog.classList.remove("hidden");
  renderHelp();
  $("help-close").focus();
}

function closeHelp() {
  const dialog = $("help-dialog");
  dialog.hidden = true;
  dialog.classList.add("hidden");
  if (state.lastFocus && typeof state.lastFocus.focus === "function") state.lastFocus.focus();
}

function helpFocusables() {
  return [...$("help-dialog").querySelectorAll("button, [href], input, select, textarea, [tabindex]:not([tabindex='-1'])")]
    .filter((el) => !el.disabled && el.offsetParent !== null);
}

$("help-btn").onclick = () => openHelp("guide");
$("help-close").onclick = () => closeHelp();
$("help-dialog").addEventListener("click", (ev) => {
  if (ev.target === $("help-dialog")) closeHelp();
});
document.querySelectorAll(".page-help").forEach((btn) => {
  btn.addEventListener("click", () => openHelp("page"));
});
document.querySelectorAll(".help-tab").forEach((btn) => {
  btn.addEventListener("click", () => {
    state.helpTab = btn.dataset.helpTab;
    renderHelp();
  });
});

document.addEventListener("keydown", (ev) => {
  const dialogOpen = !$("help-dialog").hidden;
  if (ev.key === "Escape" && dialogOpen) {
    ev.preventDefault();
    closeHelp();
    return;
  }
  if (ev.key === "?" && !typingInField(ev.target) && !ev.ctrlKey && !ev.metaKey && !ev.altKey) {
    ev.preventDefault();
    if (dialogOpen) closeHelp();
    else openHelp("guide");
    return;
  }
  if (dialogOpen && ev.key === "Tab") {
    const items = helpFocusables();
    if (!items.length) return;
    const first = items[0];
    const last = items[items.length - 1];
    if (ev.shiftKey && document.activeElement === first) {
      ev.preventDefault();
      last.focus();
    } else if (!ev.shiftKey && document.activeElement === last) {
      ev.preventDefault();
      first.focus();
    }
  }
});

applyBranding();
refresh();
setInterval(refresh, 4000);
