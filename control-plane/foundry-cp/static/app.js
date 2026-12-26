const state = {
  view: "fleet",
  runners: [],
  jobs: [],
  selectedJob: null,
  engagement: "default",
  artifact: null,
  taskerSession: null,
  eventSource: null,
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
    state.runners = await api("/api/runners");
    renderFleet();
    state.jobs = await api("/api/runs");
    if (state.jobs[0]) {
      renderEvents($("activity"), state.jobs[0].events);
      $("fleet-report").innerHTML = renderMarkdown(state.jobs[0].report || "No report yet.");
    }
    if (state.view === "runs") renderJobs();
  } catch (e) {
    $("health-pill").textContent = "SYS-ERR";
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
  ).join("") || "No live jobs.";
  $("run-list").querySelectorAll("[data-job]").forEach((btn) => {
    btn.onclick = () => watchJob(btn.dataset.job);
  });
}

async function loadJobs() {
  state.jobs = await api("/api/runs");
  renderJobs();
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
  $("artifact-tree").innerHTML = html || "No collected artifacts.";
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
  const cat = await api("/api/roles");
  const rows = [...(cat.roles||[]), ...(cat.custom_roles||[])];
  $("roles-list").innerHTML = rows.map((r) =>
    `<div class="role-row"><span>${escapeHtml(r.id)} · ${escapeHtml(r.display_name)} · ${escapeHtml(r.droid_prefix)}</span>
     <span>${r.enabled ? "enabled" : "disabled"} ${r.source === "custom" ? `<button class="ghost" data-del="${escapeHtml(r.id)}">delete</button>` : ""}</span></div>`
  ).join("");
  $("roles-list").querySelectorAll("[data-del]").forEach((btn) => {
    btn.onclick = async () => {
      await api(`/api/roles/${btn.dataset.del}`, { method: "DELETE" });
      await loadRoles();
    };
  });
}

$("role-form").onsubmit = async (ev) => {
  ev.preventDefault();
  const id = $("role-id").value;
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

refresh();
setInterval(refresh, 4000);
