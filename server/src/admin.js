"use strict";
const $ = (id) => document.getElementById(id),
  modal = document.querySelector("dialog");
let session = "",
  expiry,
  timer,
  active,
  submitAction;
const el = (tag, text) => {
  const e = document.createElement(tag);
  e.textContent = text;
  return e;
};
function button(text, fn, kind = "") {
  const b = el("button", text);
  b.type = "button";
  b.className = kind;
  b.onclick = fn;
  return b;
}
function lock() {
  clearTimeout(expiry);
  session = "";
  location.replace("/");
}
async function api(op, data = {}) {
  const r = await fetch("/admin", {
    method: "POST",
    credentials: "omit",
    headers: { "Content-Type": "application/json", "X-Upass-Admin": session },
    body: JSON.stringify({ op, ...data }),
  });
  if (r.status === 401 && session) {
    lock();
    throw Error("登录已过期");
  }
  if (!r.ok)
    throw Error(
      r.status === 401
        ? "登录码无效或已过期，请重新运行命令。"
        : r.status === 409
          ? "状态已变化或确认码不正确，请核对后重试。"
          : "操作未完成，请检查输入和服务器配置。",
    );
  return r.json();
}
const date = (t) => (t ? new Date(t * 1000).toLocaleString() : "无记录");
function row(parent, title, info, id, ...actions) {
  const card = el("article", ""),
    text = el("div", ""),
    controls = el("div", "");
  controls.className = "actions";
  text.append(el("strong", title), el("p", info), el("code", id));
  controls.append(...actions);
  card.append(text, controls);
  $(parent).append(card);
}
async function refresh() {
  const d = await api("overview");
  $("notice").textContent = "";
  $("login").hidden = true;
  $("home").hidden = $("tools").hidden = false;
  $("health").textContent =
    `● 运行中 · v${d.version} · 已运行 ${Math.floor(d.uptime / 60)} 分钟`;
  $("origin").textContent = d.base || "未配置 HTTPS 地址，无法创建配对邀请。";
  const valid = (g) => !g.revoked && g.expires > d.now;
  $("stats").replaceChildren(
    ...[
      ["保管库", d.slots.length],
      ["独立设备", d.devices.length],
      ["有效授权", d.grants.filter(valid).length],
      ["数据库大小", (d.bytes / 1024 / 1024).toFixed(2) + " MB"],
    ].map(([k, v]) => {
      const item = el("div", k);
      item.append(el("strong", v));
      return item;
    }),
  );
  for (const id of ["slots", "members", "inventory"]) $(id).replaceChildren();
  const name = (s) => s.name || "未关联名称";
  for (const s of d.slots) {
    const buttons = [
      button("修改别名", () => rename(s)),
      button(
        "删除",
        () => deleteVault(s, d.devices.filter((m) => m.slot === s.id).length),
        "danger",
      ),
    ];
    if (s.rev && d.base)
      buttons.push(button("扫码配对", () => pair(s, d.base), "primary"));
    row(
      "slots",
      name(s),
      `${s.rev ? "v" + s.rev : "等待首次上传"} · ${s.items ?? (s.rev ? "—" : 0)} 条记录 · 最后修改 ${date(s.modified)} · ${d.devices.filter((m) => m.slot === s.id).length} 台独立设备`,
      s.id,
      ...buttons,
    );
  }
  for (const m of d.devices) {
    const s = d.slots.find((s) => s.id === m.slot);
    row(
      "members",
      m.name || "旧版设备",
      `${s ? name(s) : m.slot} · ${m.role === "editor" ? "读写" : "只读"} · 最近同步 ${date(m.last)}`,
      m.id,
      button("撤销", () => revoke(m, "revoke"), "danger"),
    );
  }
  renderAccounts(d);
  renderGrants(d.grants);
  for (const [id, text] of [
    ["slots", "尚无保管库"],
    ["members", "暂无独立授权设备"],

  ])
    if (!$(id).children.length) $(id).append(el("p", text));
}
function renderGrants(grants) {
  const filter = $("grantFilter");
  const active = new Map(grants.filter(g => g.state === "active").map(g => [g.id, g]));
  const overlap = new Set();
  for (const g of active.values()) {
    if (active.has(g.replaces)) {
      overlap.add(g.id);
      overlap.add(g.replaces);
    }
  }
  const match = (g, key) => key === "all" || key === g.state ||
    (key === "expiring" && g.expiring) || (key === "idle" && g.idle_review) ||
    (key === "rotation" && overlap.has(g.id));
  const count = key => grants.filter(g => match(g, key)).length;
  $("grantSummary").textContent = `服务授权 · ${count("expiring")} 份将在 72 小时内到期 · ${count("expired")} 份已过期 · ${count("idle")} 份需复核活动 · ${overlap.size} 份轮换交接中`;
  filter.onchange = () => {
    $("inventory").replaceChildren();
    for (const g of grants.filter(g => match(g, filter.value))) {
      const status = g.revoked ? "已撤销 " + date(g.revoked) : g.state === "expired" ? "已过期" : g.expiring ? "72 小时内到期" : "有效";
      const flags = [status];
      if (g.github_workflow_ref) flags.push(`GitHub OIDC · ${g.github_repository_id} · ${g.github_workflow_ref}`);
      if (g.idle_review) flags.push("7 天无下载记录");
      if (overlap.has(g.id)) flags.push("轮换交接中");
      row("inventory", `${g.task || "未命名任务"} · ${g.account || "未关联账户"}`,
        `${flags.join(" · ")} · 创建 ${date(g.created)} · 到期 ${date(g.expires)} · 最近批准下载 ${date(g.last_access)}`,
        g.replaces ? `${g.id} · 替换目标 ${g.replaces}` : g.id,
        ...(g.state === "active" ? [button("撤销", () => revoke(g, "withdraw"), "danger")] : []));
    }
    if (!$("inventory").children.length) $("inventory").append(el("p", "暂无符合条件的授权"));
  };
  filter.onchange();
}
function accountDialog(account) {
  const label = el("label", account ? `输入完整账户名 ${account.name} 确认` : "账户名");
  const input = el("input", "");
  input.required = true;
  input.maxLength = 64;
  input.autocomplete = "off";
  input.pattern = "[a-z0-9][a-z0-9._\\-]{0,63}";
  label.append(input);
  const hint = account
    ? `永久停用后名称不可复用。将撤销全部关联授权（当前有效 ${account.active_grants} 份），已下载的副本无法收回。`
    : "使用 1–64 个小写字母、数字、点、下划线或连字符，以字母或数字开头。名称以明文保存。";
  show(account ? "永久停用服务账户" : "新建服务账户", account ? "永久停用" : "创建", async () => {
    if (!account) {
      await api("account-create", { name: input.value });
      return `已创建 ${input.value}`;
    }
    if (input.value !== account.name) throw Error("账户名不匹配");
    const result = await api("account-disable", { name: account.name, confirm: input.value });
    return `已停用 ${account.name}，撤销 ${result.revoked} 份授权`;
  }, el("p", hint), label);
}
$("createAccount").onclick = () => accountDialog();
function renderAccounts(d) {
  const filter = $("auditFilter"), previous = filter.value;
  filter.replaceChildren(new Option("全部账户", ""));
  $("accountList").replaceChildren();
  for (const a of d.accounts) {
    filter.add(new Option(a.name, a.name));
    const status = a.disabled_at ? `已停用 ${date(a.disabled_at)}` : `${a.active_grants} 份有效授权`;
    row("accountList", a.name, `${status} · 最近访问 ${date(a.last_access)}`,
      `创建 ${date(a.created_at)} · 下次到期 ${date(a.next_expiry)}`,
      button("查看日志", () => {
        filter.value = a.name;
        filter.onchange();
        $("audit").scrollIntoView();
      }),
      ...(a.disabled_at ? [] : [button("停用", () => accountDialog(a), "danger")]));
  }
  if (!d.accounts.length) $("accountList").append(el("p", "尚未创建服务账户"));
  filter.value = previous;
  const actions = {created:"创建账户", disabled:"停用账户", registered:"登记授权", revoked:"撤销授权", download_authorized:"批准下载"};
  filter.onchange = () => {
    $("events").replaceChildren();
    for (const e of d.events) {
      if (filter.value && filter.value !== e.account) continue;
      row("events", `${actions[e.action] || e.action} · ${e.account || "未关联账户"}`, date(e.at), e.grant_id || "");
    }
    if (!$("events").children.length) $("events").append(el("p", "最近 100 条事件中暂无匹配记录"));
  };
  filter.onchange();
}
function show(title, action, fn, ...nodes) {
  $("title").textContent = title;
  $("content").replaceChildren(...nodes);
  $("error").textContent = "";
  $("submit").textContent = action;
  $("submit").hidden = false;
  submitAction = fn;
  if (!modal.open) modal.showModal();
}
function deleteVault(s, count) {
  const label = el("label", "输入上方完整库 ID 确认删除");
  const input = el("input", "");
  input.required = true;
  input.autocomplete = "off";
  input.spellcheck = false;
  input.pattern = "[a-f0-9]{32}";
  label.append(input);
  show(
    "删除服务器保管库？",
    "备份并删除",
    async () => {
      if (input.value !== s.id) throw Error("库 ID 不一致，请重新核对。");
      const result = await api("delete-vault", {
        slot: s.id,
        confirm: input.value,
        rev: s.rev,
      });
      return `已删除服务器保管库。加密快照备份：${result.backup}`;
    },
    el("strong", `${s.name || "未关联名称"} · v${s.rev}`),
    el("code", s.id),
    el(
      "p",
      `服务器将先备份，再移除此库及其历史版本、${count} 个设备授权和未完成的邀请。所有设备将停止同步，已下载的本地数据不受影响。`,
    ),
    label,
  );
  $("submit").className = "delete-confirm";
}
function rename(s) {
  const input = el("input", "");
  input.value = s.name || "";
  input.required = true;
  input.maxLength = 64;
  input.setAttribute("aria-label", "本机别名");
  show(
    "修改本机别名",
    "保存",
    () => api("rename", { slot: s.id, name: input.value.trim() }),
    el("p", "仅保存在本机，不修改保管库内容。"),
    el("code", s.id),
    input,
  );
  input.select();
}
function revoke(item, op) {
  show(
    "确认撤销授权？",
    "确认撤销",
    () => api(op, { id: item.id, slot: item.slot }),
    el("strong", item.name || item.task || item.id),
    el("code", item.id),
    el("p", "撤销后将停止后续访问，无法收回已下载的数据。"),
  );
}
function pair(s, base) {
  const select = el("select", "");
  select.setAttribute("aria-label", "设备权限");
  select.add(new Option("只读", "reader"));
  select.add(new Option("读写", "editor"));
  show(
    "连接新设备",
    "生成二维码",
    async () => {
      const role = select.value,
        slot = s.id,
        data = await api("create", { slot, role });
      const current = { slot, invite: data.invite };
      if (!modal.open) {
        await api("cancel", current);
        return false;
      }
      active = current;
      const qr = el("img", "");
      qr.alt = "一次性配对二维码";
      qr.src = "data:image/svg+xml;base64," + data.svg;
      const status = el("p", "等待扫码…");
      status.role = "status";
      const pin = el("input", "");
      pin.placeholder = "新设备显示的六位码";
      pin.setAttribute("aria-label", pin.placeholder);
      pin.inputMode = "numeric";
      pin.pattern = "[0-9]{6}";
      pin.maxLength = 6;
      pin.required = true;
      pin.hidden = true;
      pin.autocomplete = "off";
      const copy = button("复制一次性链接", async () => {
        try {
          await navigator.clipboard.writeText(data.link);
          copy.textContent = "已复制";
        } catch {
          $("error").textContent = "无法复制，请直接扫码。";
        }
      });
      show(
        "等待设备连接",
        "批准连接",
        async () => {
          await api("approve", { ...current, code: pin.value });
          active = null;
        },
        el("strong", `${s.name || s.id} · ${select.selectedOptions[0].text}`),
        qr,
        status,
        copy,
        pin,
      );
      $("submit").hidden = true;
      async function poll() {
        if (active !== current) return;
        try {
          const state = await api("poll", current);
          if (active !== current) return;
          const left = data.expires - state.now;
          status.textContent = `${state.device ? "申请设备：" + state.device : "用 Android 版 Upass 扫码"} · ${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
          if (state.device && pin.hidden) {
            qr.hidden = true;
            copy.hidden = true;
            pin.hidden = false;
            $("submit").hidden = false;
            pin.focus();
          }
          timer = setTimeout(poll, 1500);
        } catch {
          if (active === current) {
            status.textContent = "邀请不可用，请关闭后重新生成。";
            qr.hidden = copy.hidden = pin.hidden = $("submit").hidden = true;
          }
        }
      }
      poll();
      return false;
    },
    el("strong", s.name || s.id),
    el("code", s.id),
    el("p", base),
    select,
    el("p", "邀请有效期 5 分钟，将替换该库之前的邀请。仅向可信设备展示。"),
  );
}
modal.onclose = () => {
  clearTimeout(timer);
  if (active) api("cancel", active).catch(() => {});
  active = null;
  submitAction = null;
  $("submit").className = "primary";
  $("content").replaceChildren();
};
$("cancel").onclick = () => modal.close();
$("editor").onsubmit = async (e) => {
  e.preventDefault();
  if ($("submit").hidden || $("submit").disabled) return;
  const approved = !!active;
  $("submit").disabled = true;
  try {
    const result = await submitAction();
    if (result !== false) {
      modal.close();
      await refresh();
      $("notice").textContent =
        typeof result === "string"
          ? result
          : approved
            ? "已批准连接，请在新设备下载加密快照。"
            : "操作已完成。";
    }
  } catch (err) {
    $(modal.open ? "error" : "notice").textContent = err.message;
  } finally {
    $("submit").disabled = false;
  }
};
$("login").onsubmit = async (e) => {
  e.preventDefault();
  const code = $("code").value.trim();
  $("code").value = "";
  try {
    session = (await api("login", { code })).session;
    expiry = setTimeout(lock, 900000);
    await refresh();
  } catch (err) {
    $("notice").textContent = err.message;
  }
};
$("exit").onclick = () => api("logout").finally(lock);
$("refresh").onclick = () =>
  refresh().catch((err) => ($("notice").textContent = err.message));
window.addEventListener("pageshow", (e) => {
  if (e.persisted) lock();
});
