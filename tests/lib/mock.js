// Fake Tauri backend for the browser tests: an in-memory store behind
// window.__TAURI_INTERNALS__.invoke. Options come from window.__MOCK_OPTS
// (set by an earlier init script): { welcome: true } starts at onboarding,
// { faults } breaks commands from the start.
//
// Faults: window.__FAULTS[command] = { fail: true, times?, delay?, code?, message? }
// makes a command fail (every time, or the first `times` times) and/or answer
// after `delay` ms. window.__CALLS logs every call and whether it worked.
(() => {
  const opts = window.__MOCK_OPTS || {};
  const now = Date.now(), DAY = 864e5;
  const iso = (d) => new Date(now + d * DAY).toISOString().slice(0, 10);
  let seq = 100; const uid = (p) => p + (++seq);
  const settings = { display_name: "Sam", onboarded: true, theme: "light", wip_limit: 3, active_project_cap: 3,
    daily_capacity_minutes: 300, today_focus_max: 3, minimize_to_tray: true, quick_capture_shortcut: "Ctrl+Alt+Space",
    note_shortcut: "Ctrl+Alt+N", shortcuts: {}, quick_capture_project_id: null, agents_can_change: true, backup_dir: null,
    backup_interval_hours: 24, backup_retention: 10, backup_include_attachments: true, keep_original_images: false };
  if (opts.welcome) settings.onboarded = false;
  const projects = [
    { id: "p1", key: "WEB", name: "Website", color: "#4B4FD8", description: "Marketing site", status: "active", next_number: 1, created_at: now, updated_at: now },
    { id: "p2", key: "API", name: "Backend API", color: "#0E9F6E", description: "", status: "active", next_number: 1, created_at: now, updated_at: now },
  ];
  const tickets = []; const comments = {}; const events = {}; const plan = []; const labels = []; const epics = []; const releases = []; const notes = [];
  const P = (id) => projects.find((p) => p.id === id);
  function mk(pid, title, o = {}) {
    const p = P(pid); const n = p.next_number++;
    const t = { id: uid("t"), key: `${p.key}-${n}`, number: n, project_id: pid, project_key: p.key, project_name: p.name,
      project_color: p.color, project_status: p.status, title, status: "todo", priority: "medium", type: "task",
      estimate_minutes: 60, due_date: null, epic_id: null, release_id: null, parked: false, blocked: false,
      position: n * 1024, labels: [], created_at: now, updated_at: now, done_at: null, cancel_reason: null,
      archived_at: null, board_column_id: null, board_column: null, ...o };
    tickets.push(t); return t;
  }
  mk("p1", "Redesign pricing page", { status: "in_progress", priority: "high", due_date: iso(1), estimate_minutes: 120, type: "feature" });
  mk("p1", "Fix broken footer links", { status: "todo", priority: "medium", due_date: iso(-2), type: "bug" });
  mk("p1", "Write launch blog post", { status: "review", priority: "low" });
  mk("p1", "Set up analytics", { status: "done", done_at: now - 3600e3 });
  mk("p1", "Add dark mode toggle", { status: "backlog", priority: "low" });
  mk("p2", "Add rate limiting", { status: "in_progress", priority: "urgent", due_date: iso(0), estimate_minutes: 90 });
  mk("p2", "Migrate to Postgres 17", { status: "todo", priority: "high", estimate_minutes: 240, blocked: true });
  mk("p2", "Document webhook payloads", { status: "todo" });
  mk("p2", "Idea: GraphQL gateway", { status: "backlog", parked: true });
  mk("p2", "Call with Dana about SSO", { status: "inbox", estimate_minutes: null });
  plan.push(tickets[0].id);
  notes.push({ id: "n1", title: "Errands", kind: "text", body: "Milk, stamps", items: [], color: "#FBF0B8", pinned: false, visible: true, archived_at: null, created_at: now, updated_at: now });

  const stats = (pr) => {
    const ts = tickets.filter((t) => t.project_id === pr.id && !t.archived_at);
    const open = ts.filter((t) => !["done", "cancelled"].includes(t.status));
    const overdue = open.filter((t) => t.due_date && t.due_date < iso(0)).length;
    return { project: pr, open_count: open.length, overdue_count: overdue, blocked_count: open.filter((t) => t.blocked).length,
      inbox_count: ts.filter((t) => t.status === "inbox").length, parked_count: ts.filter((t) => t.parked).length,
      days_since_activity: 0, health: overdue ? "watch" : "good", health_reason: overdue ? `${overdue} overdue` : "On track" };
  };
  const live = () => tickets.filter((t) => !t.archived_at);
  const act = (t) => ({ id: uid("a"), ts: now, actor: "agent:claude", action: "update", entity: "ticket", entity_id: t.id,
    summary: `Moved ${t.key} to In progress`, ticket_key: t.key, can_undo: true, undone_at: null });
  const log = (t, field, o, n) => { (events[t.id] ||= []).unshift({ id: uid("e"), ticket_id: t.id, at: Date.now(), actor: "user", field,
    field_label: field[0].toUpperCase() + field.slice(1), batch_id: uid("b"), old_text: o ?? null, new_text: n ?? null, old_revision: null,
    new_revision: null, old_body: null, new_body: null, undone_of: null, undone: false, can_undo: false, lost: false }); };
  const ranked = () => live().filter((t) => !["done", "cancelled", "inbox"].includes(t.status) && !t.parked && P(t.project_id).status === "active");
  const todayView = () => {
    const ids = plan.filter((id) => tickets.find((t) => t.id === id && !["done", "cancelled"].includes(t.status)));
    const focus = ids.map((id) => tickets.find((t) => t.id === id));
    const open = ranked();
    return { date: iso(0), focus, focus_max: 3, planned_minutes: focus.reduce((a, t) => a + (t.estimate_minutes || 0), 0),
      capacity_minutes: 300, done_today: live().filter((t) => t.status === "done").length, in_progress: live().filter((t) => t.status === "in_progress").length,
      wip_limit: 3, active_projects: projects.filter((p) => p.status === "active").length, active_project_cap: 3,
      due: open.filter((t) => t.due_date && t.due_date <= iso(3)), overdue_count: open.filter((t) => t.due_date && t.due_date < iso(0)).length,
      due_week_count: open.filter((t) => t.due_date && t.due_date <= iso(6)).length,
      suggestions: open.filter((t) => !ids.includes(t.id)), next_actions: projects.map((p) => ({ project: stats(p), ticket: open.find((t) => t.project_id === p.id) || null })),
      inbox: live().filter((t) => t.status === "inbox"), inbox_count: live().filter((t) => t.status === "inbox").length,
      agent_activity: [act(tickets[5])] };
  };
  const doc = (text) => JSON.stringify({ type: "doc", content: [{ type: "paragraph", content: text ? [{ type: "text", text }] : [] }] });
  const filt = (f = {}) => live().filter((t) => {
    if (f.project_ids?.length && !f.project_ids.includes(t.project_id)) return false;
    if (f.statuses?.length && !f.statuses.includes(t.status)) return false;
    if (f.priorities?.length && !f.priorities.includes(t.priority)) return false;
    if (f.types?.length && !f.types.includes(t.type)) return false;
    if (f.archived) return false;
    if (!!f.parked !== t.parked) return false;
    if (f.active_projects_only && P(t.project_id).status !== "active") return false;
    if (f.text && !(t.key + " " + t.title).toLowerCase().includes(f.text.toLowerCase())) return false;
    return true;
  });
  const detail = (id) => { const t = tickets.find((x) => x.id === id); return { ticket: t, description_json: t.desc ?? null,
    epic: null, comments: comments[id] || [], attachments: [] }; };
  const H = {
    app_info: () => ({ name: "NexTaskSpace", version: "1.0.0", schema_version: 1, device_id: "dev", data_dir: "C:\\demo", log_dir: "C:\\demo\\logs", sync_backend: "none", global_shortcuts: true }),
    get_settings: () => settings,
    update_settings: ({ patch }) => Object.assign(settings, patch),
    list_projects: () => projects.map(stats),
    create_project: ({ input }) => { const p = { id: uid("p"), key: input.key, name: input.name, color: input.color, description: input.description || "", status: "active", next_number: 1, created_at: now, updated_at: now }; projects.push(p); return { project: p, paused_by_cap: false }; },
    update_project: ({ id, patch }) => Object.assign(P(id), patch),
    set_project_status: ({ id, status }) => Object.assign(P(id), { status }),
    delete_project: ({ id }) => { projects.splice(projects.findIndex((p) => p.id === id), 1); },
    list_tickets: ({ filter }) => filt(filter),
    search_tickets: ({ text }) => filt({ text }),
    get_ticket: ({ id }) => detail(id),
    create_ticket: ({ input }) => { const t = mk(input.project_id, input.title, Object.fromEntries(Object.entries({ status: input.status, priority: input.priority, type: input.type, estimate_minutes: input.estimate_minutes, due_date: input.due_date }).filter(([, v]) => v !== undefined))); if (input.description_json) t.desc = input.description_json; log(t, "created", null, t.title); return t; },
    update_ticket: ({ id, patch }) => { const t = tickets.find((x) => x.id === id); for (const [k, v] of Object.entries(patch)) { if (k === "description_json") t.desc = v; else { log(t, k, String(t[k]), String(v)); t[k] = v; } } t.updated_at = Date.now(); return t; },
    move_ticket: ({ input }) => { const t = tickets.find((x) => x.id === input.id); log(t, "status", t.status, input.status); t.status = input.status; t.done_at = input.status === "done" ? Date.now() : null; return t; },
    delete_ticket: ({ id }) => { tickets.splice(tickets.findIndex((t) => t.id === id), 1); },
    add_comment: ({ ticketId, bodyJson }) => { const c = { id: uid("c"), ticket_id: ticketId, body_json: bodyJson, author: "me", is_agent: false, created_at: Date.now(), edited_at: null }; (comments[ticketId] ||= []).push(c); return c; },
    capture_ticket: ({ text, projectId }) => { let pid = projectId || "p1", title = text; const m = text.match(/^(\w+):\s*(.*)$/); if (m) { const p = projects.find((x) => x.key === m[1].toUpperCase()); if (p) { pid = p.id; title = m[2]; } } return mk(pid, title, { status: "inbox", estimate_minutes: null }); },
    counts: () => ({ inbox: live().filter((t) => t.status === "inbox").length, parked: live().filter((t) => t.parked).length, in_progress: live().filter((t) => t.status === "in_progress").length, active_projects: projects.length }),
    list_labels: () => labels, project_labels: () => [], list_epics: () => epics, list_epics_with_stats: () => [], list_releases: () => releases,
    project_overview: ({ projectId }) => { const ts = live().filter((t) => t.project_id === projectId); const open = ts.filter((t) => !["done", "cancelled", "inbox"].includes(t.status));
      return { in_progress: ts.filter((t) => t.status === "in_progress").length, global_in_progress: live().filter((t) => t.status === "in_progress").length, wip_limit: 3,
        ready: ts.filter((t) => t.status === "todo").length, ready_minutes: 180, blocked: ts.filter((t) => t.blocked).length, blocked_example: ts.find((t) => t.blocked)?.key ?? null,
        done_this_week: ts.filter((t) => t.status === "done").length, overdue: open.filter((t) => t.due_date && t.due_date < iso(0)).length, due_this_week: open.filter((t) => t.due_date && t.due_date <= iso(6)).length,
        next_action: open[0] || null, epics: [], next_release: null, activity: [] }; },
    list_history: () => live().filter((t) => t.status === "done"),
    list_notes: () => notes, create_note: ({ input }) => { const n = { id: uid("n"), title: input.title || "", kind: input.kind || "text", body: "", items: [], color: input.color || "#FDE68A", pinned: false, visible: true, archived_at: null, created_at: now, updated_at: now }; notes.push(n); return n; },
    get_note: ({ id }) => notes.find((n) => n.id === id), update_note: ({ id, patch }) => Object.assign(notes.find((n) => n.id === id), patch),
    list_board_columns: () => ({ stage_names: {}, columns: [] }),
    get_profile_picture: () => null,
    get_today: () => todayView(),
    calendar: ({ from, to, projectId }) => {
      const inScope = (t) => (projectId ? t.project_id === projectId : P(t.project_id).status === "active");
      const open = live().filter((t) => inScope(t) && !["done", "cancelled"].includes(t.status) && !t.parked);
      const day = (ms) => new Date(ms).toISOString().slice(0, 10);
      const plans = [];
      for (let d = -12; d <= 0; d++) { const date = iso(d); if (date >= from && date <= to && new Date(date).getUTCDay() % 6 !== 0) plans.push({ date, planned: 3 + (d & 1), done: 2 + (-d % 3 === 0 ? 1 : 0) }); }
      return { from, to, today: iso(0),
        due: open.filter((t) => t.due_date && t.due_date >= from && t.due_date <= to),
        done: live().filter((t) => inScope(t) && t.status === "done" && t.done_at && day(t.done_at) >= from && day(t.done_at) <= to),
        overdue: open.filter((t) => t.due_date && t.due_date < iso(0)),
        no_date: open.filter((t) => !t.due_date && t.status !== "inbox"), no_date_count: open.filter((t) => !t.due_date && t.status !== "inbox").length,
        releases: [{ id: "r1", project_id: "p1", project_key: "WEB", project_color: "#4B4FD8", name: "2.4", status: "planned", date: iso(3), shipped: false },
          { id: "r2", project_id: "p2", project_key: "API", project_color: "#0E9F6E", name: "1.1", status: "shipped", date: iso(-6), shipped: true }]
          .filter((r) => r.date >= from && r.date <= to && (!projectId || r.project_id === projectId)),
        plan_days: plans, capacity_minutes: settings.daily_capacity_minutes };
    },
    report: ({ weeks }) => {
      const monday = (d) => { const x = new Date(now + d * DAY); const back = (x.getUTCDay() + 6) % 7; return new Date(x.getTime() - back * DAY).toISOString().slice(0, 10); };
      const ws = Array.from({ length: weeks }, (_, i) => { const k = weeks - 1 - i; const done = 8 + ((k * 7) % 8); const created = 9 + ((k * 5) % 6);
        return { start: monday(-7 * k), created, done, done_with_due: 5, done_on_time: 3 + (k % 3), planned: 12, planned_done: 8 + (k % 4), open_at_end: 60 + k }; });
      const plan_days = []; for (let d = -27; d <= 0; d++) { const date = iso(d); if (new Date(date).getUTCDay() % 6 !== 0) plan_days.push({ date, planned: 3 + (Math.abs(d) % 3 === 0 ? 1 : 0), done: 1 + (Math.abs(d) % 4 === 0 ? 0 : Math.abs(d) % 3) }); }
      const open = live().filter((t) => !["done", "cancelled", "inbox"].includes(t.status));
      return { today: iso(0), weeks: ws, plan_days,
        by_project: [{ id: "p1", name: "Website", color: "#4B4FD8", tasks: 61, minutes: 3480 }, { id: "p2", name: "Backend API", color: "#0E9F6E", tasks: 44, minutes: 2460 }],
        by_type: [{ id: "feature", name: "feature", color: null, tasks: 40, minutes: 2900 }, { id: "task", name: "task", color: null, tasks: 38, minutes: 1800 }, { id: "bug", name: "bug", color: null, tasks: 21, minutes: 1000 }, { id: "chore", name: "chore", color: null, tasks: 6, minutes: 240 }],
        by_epic: [{ id: "", name: "No epic", color: null, tasks: 105, minutes: 5940 }],
        open_count: open.length, parked_count: open.filter((t) => t.parked).length, inbox_count: live().filter((t) => t.status === "inbox").length,
        old_count: 2, old_parked: 1, oldest: open.slice(0, 5).map((t, i) => ({ ...t, created_at: now - (214 - i * 30) * DAY })) };
    },
    plan_add: ({ ticketId }) => { if (!plan.includes(ticketId)) plan.push(ticketId); },
    plan_remove: ({ ticketId }) => { const i = plan.indexOf(ticketId); if (i >= 0) plan.splice(i, 1); },
    plan_reorder: ({ ticketIds }) => { plan.splice(0, plan.length, ...ticketIds); },
    ticket_history: ({ ticketId }) => events[ticketId] || [],
    recent_activity: () => [act(tickets[5])], agent_setups: () => [], list_backups: () => [], backup_key: () => "demo-key",
    storage_info: () => ({ db_bytes: 204800, attachments_bytes: 0, attachments_count: 0, backups_bytes: 0, backups_count: 0, backup_dir: "C:\\demo\\backups", last_backup_at: null }),
    sync_status: () => ({ enabled: false, device_name: "THIS-PC", devices: [], nearby: [], pairing: null, paired_with: null, last: null, error: null }),
    set_unsaved: () => null,
  };
  // Text that comes from the data, not the interface: the button tests
  // replace it with placeholders so a name like "Open Fix broken footer links"
  // counts as one button however many tasks there are.
  window.__MOCK_DATA = () => [...tickets.map((t) => t.title), ...projects.map((p) => p.name), ...notes.map((n) => n.title), ...labels.map((l) => l.name)].filter(Boolean);
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
  let cb = 0;
  window.__INVOKE_LOG = [];
  window.__CALLS = [];
  window.__FAULTS = opts.faults || {};
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    transformCallback: (f) => { const id = ++cb; window["_" + id] = f; return id; },
    unregisterCallback: () => {},
    convertFileSrc: (p) => p,
    invoke: async (cmd, args) => {
      window.__INVOKE_LOG.push(cmd);
      const fault = window.__FAULTS[cmd];
      if (fault?.delay) await new Promise((r) => setTimeout(r, fault.delay));
      if (fault?.fail && (fault.times ?? Infinity) > 0) {
        fault.times = (fault.times ?? Infinity) - 1;
        window.__CALLS.push({ cmd, ok: false });
        throw { code: fault.code ?? "internal", message: fault.message ?? `Simulated failure in ${cmd}` };
      }
      window.__CALLS.push({ cmd, ok: true });
      if (cmd.startsWith("plugin:")) { if (cmd.includes("listen")) return ++cb; if (cmd.includes("is_")) return false; return null; }
      const h = H[cmd];
      if (!h) { console.warn("mock: unhandled", cmd); return null; }
      try { return JSON.parse(JSON.stringify(h(args || {}) ?? null)); } catch (e) { throw { code: "internal", message: String(e) }; }
    },
  };
})();
