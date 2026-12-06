/* EveryFinder P1 — 浏览内核
 * 分栏视图 / 列表视图 / 侧边栏 / 面包屑 / 文件操作
 * 搜索索引引擎（USN Journal）在 P2 接入
 */
const { invoke } = window.__TAURI__.core;

/* ---------- 图标 ---------- */

const ICON = {
  folder: `<svg viewBox="0 0 20 20"><path d="M2 5a2 2 0 0 1 2-2h3.6l2 2H16a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="#c98d54"/><path d="M2 8h16v7a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="#b0713f"/></svg>`,
  file: `<svg viewBox="0 0 20 20"><path d="M5 2.5h6.5L16 7v10.5H5z" fill="#a9a29a"/><path d="M11.5 2.5V7H16z" fill="#d8d3cc"/><path d="M5 2.5h6.5L16 7v10.5H5z" fill="none" stroke="#8d867d" stroke-width=".8"/></svg>`,
  image: `<svg viewBox="0 0 20 20"><rect x="2.5" y="4" width="15" height="12" rx="1.6" fill="#7fa3a0"/><circle cx="7" cy="8" r="1.6" fill="#e8e4dc"/><path d="m4 15 4.2-4.5 3 3 2.3-2.4L17 15z" fill="#e8e4dc"/></svg>`,
  drive: `<svg viewBox="0 0 20 20"><rect x="2.5" y="6" width="15" height="8" rx="1.8" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="14.4" cy="10" r="1.1" fill="currentColor"/></svg>`,
  chev: `<svg viewBox="0 0 12 12"><path d="M4.5 2.5 8 6l-3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
};

const IMAGE_EXT = new Set(["png", "jpg", "jpeg", "gif", "bmp", "webp", "svg", "ico", "tiff"]);

/* 快速访问的语义图标（按文件夹名匹配） */
const QUICK_ICONS = {
  "桌面": `<svg viewBox="0 0 20 20"><rect x="2.5" y="3.5" width="15" height="10" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M7 16.5h6M10 13.5v3" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none"/></svg>`,
  "下载": `<svg viewBox="0 0 20 20"><path d="M10 3v8.5m0 0 3.2-3.2M10 11.5 6.8 8.3" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M3.5 14v1.5A1.5 1.5 0 0 0 5 17h10a1.5 1.5 0 0 0 1.5-1.5V14" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/></svg>`,
  "文档": `<svg viewBox="0 0 20 20"><path d="M5 2.5h6.5L16 7v10.5H5z" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M11.5 2.5V7H16" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>`,
  "图片": `<svg viewBox="0 0 20 20"><rect x="2.5" y="4" width="15" height="12" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="7" cy="8" r="1.4" fill="currentColor"/><path d="m4 14.5 4-4.5 3 3 2.5-2.5 3 4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/></svg>`,
  "音乐": `<svg viewBox="0 0 20 20"><path d="M7 14.5V5l8-1.5V13" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><circle cx="5.3" cy="14.5" r="1.7" fill="currentColor"/><circle cx="13.3" cy="13" r="1.7" fill="currentColor"/></svg>`,
  "视频": `<svg viewBox="0 0 20 20"><rect x="2.5" y="4.5" width="15" height="11" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="m8.5 7.5 4.5 2.5-4.5 2.5z" fill="currentColor"/></svg>`,
};

/* 空文件夹的指引图标 */
const ICON_EMPTY = `<svg viewBox="0 0 20 20"><path d="M2 5a2 2 0 0 1 2-2h3.6l2 2H16a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="none" stroke="currentColor" stroke-width="1.2"/></svg>`;

function entryIcon(e) {
  if (e.isDir) return ICON.folder;
  const ext = e.name.includes(".") ? e.name.split(".").pop().toLowerCase() : "";
  return IMAGE_EXT.has(ext) ? ICON.image : ICON.file;
}

/* ---------- 格式化 ---------- */

function fmtSize(bytes) {
  if (bytes === 0) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0, n = bytes;
  while (n >= 1024 && i < units.length - 1) { n /= 1024; i++; }
  return (n >= 100 || i === 0 ? Math.round(n) : n.toFixed(1)) + " " + units[i];
}

function fmtDate(ms) {
  if (!ms) return "";
  const d = new Date(ms);
  const now = new Date();
  const pad = (x) => String(x).padStart(2, "0");
  if (d.toDateString() === now.toDateString()) return `今天 ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  return `${d.getFullYear()}/${pad(d.getMonth() + 1)}/${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function toast(msg, ms = 2600) {
  const el = document.getElementById("toast");
  el.textContent = msg;
  el.classList.remove("hidden");
  clearTimeout(toast._t);
  toast._t = setTimeout(() => el.classList.add("hidden"), ms);
}

/* ---------- 全局状态 ---------- */

const state = {
  view: "columns",          // columns | list
  columns: [],              // [{path, entries, truncated, error, selected}]
  history: [],              // 路径栈
  histIndex: -1,
  clipboard: null,          // {paths:[], mode:"copy"|"cut"}
  quick: [],
  drives: [],
};

/* 拖拽状态（P0.4）：按住拖动超过阈值才算拖，避免和点击冲突 */
const dragState = { active: false, suppressClick: false, paths: [], ghost: null, target: null };

const $ = (id) => document.getElementById(id);
const content = $("content");

/* 每列自己的选择集：selected 是焦点项（预览 / F2 / Enter 用），sel 是高亮集合，anchor 供 Shift 连选 */
function newColumn(path) {
  return { path, entries: null, truncated: false, error: null, selected: -1, anchor: -1, sel: new Set() };
}
function setOnly(col, idx) { col.sel = new Set([idx]); col.selected = idx; col.anchor = idx; }
function toggleSel(col, idx) {
  if (col.sel.has(idx)) col.sel.delete(idx); else col.sel.add(idx);
  col.selected = idx; col.anchor = idx;
}
function rangeSel(col, idx) {
  const from = col.anchor >= 0 ? col.anchor : idx;
  col.sel = new Set();
  for (let i = Math.min(from, idx); i <= Math.max(from, idx); i++) col.sel.add(i);
  col.selected = idx;
}
function selectAll(col) {
  if (!col || !col.entries) return;
  col.sel = new Set(col.entries.map((_, i) => i));
  col.selected = col.selected >= 0 ? col.selected : 0;
}
function clearSel(col) { col.sel.clear(); col.selected = -1; col.anchor = -1; }
function selectedEntries(col) {
  if (!col || !col.entries) return [];
  return [...col.sel].sort((a, b) => a - b).map((i) => col.entries[i]).filter(Boolean);
}
function lastColumn() { return state.columns[state.columns.length - 1] || null; }
function columnOf(entry) { return state.columns.find((c) => c.entries && c.entries.includes(entry)) || lastColumn(); }
function setClipboard(paths, mode) {
  if (!paths.length) return;
  state.clipboard = { paths: [...paths], mode };
  toast(`已${mode === "copy" ? "复制" : "剪切"} ${paths.length} 项，到目标文件夹粘贴`);
}

/* ---------- 数据 ---------- */

async function fetchEntries(path) {
  try {
    return await invoke("list_dir", { path });
  } catch (err) {
    return { entries: [], truncated: false, error: String(err) };
  }
}

async function loadColumn(col) {
  const res = await fetchEntries(col.path);
  col.entries = res.entries;
  col.truncated = res.truncated;
  col.error = res.error || null;
  render();
}

/* ---------- 导航 ---------- */

async function navigateTo(path, { pushHistory = true } = {}) {
  state.columns = [newColumn(path)];
  onSelectionChanged(null);
  if (pushHistory) {
    state.history = state.history.slice(0, state.histIndex + 1);
    state.history.push(path);
    state.histIndex = state.history.length - 1;
  }
  render();
  await loadColumn(state.columns[0]);
  syncSidebarActive();
}

function goUp() {
  const cur = state.columns[state.columns.length - 1];
  if (!cur) return;
  const parent = parentOf(cur.path);
  if (parent && parent !== cur.path) navigateTo(parent);
}

function parentOf(path) {
  const m = path.match(/^(.*[\\/])[^\\/]*\\?$/);
  return m ? m[1].replace(/[\\/]+$/, "") || m[1] : null;
}

function goBack() {
  if (state.histIndex <= 0) return;
  state.histIndex--;
  navigateTo(state.history[state.histIndex], { pushHistory: false });
}

function goForward() {
  if (state.histIndex >= state.history.length - 1) return;
  state.histIndex++;
  navigateTo(state.history[state.histIndex], { pushHistory: false });
}

/* 分栏视图：点选目录 → 截断并推入新列；Ctrl/Shift 只改选择，不导航 */
async function selectInColumn(ci, idx, ev = null) {
  const col = state.columns[ci];
  const entry = col.entries[idx];
  if (ev && ev.ctrlKey) toggleSel(col, idx);
  else if (ev && ev.shiftKey) rangeSel(col, idx);
  else setOnly(col, idx);
  previewSelection(col);
  if (entry.isDir && !(ev && (ev.ctrlKey || ev.shiftKey))) {
    state.columns = state.columns.slice(0, ci + 1);
    state.columns.push(newColumn(entry.path));
    render();
    // 历史栈跟随分栏浏览
    state.history = state.history.slice(0, state.histIndex + 1);
    state.history.push(entry.path);
    state.histIndex = state.history.length - 1;
    syncCrumbs();
    await loadColumn(state.columns[state.columns.length - 1]);
  } else {
    render();
  }
}

/* ---------- 渲染 ---------- */

function render() {
  content.className = state.view;
  if (state.view === "columns") renderColumns();
  else renderList();
  syncCrumbs();
  syncNavButtons();
  syncStatusBar();
  syncSidebarActive();
}

/** 虚拟滚动：容器里只保留可见行 + 上下各 6 行缓冲，滚不定长列表也不重建 5000 个节点 */
function virtualize(container, entries, rowH, makeRow, owner) {
  const pad = parseFloat(getComputedStyle(container).paddingTop) || 0;
  const spacer = document.createElement("div");
  spacer.className = "v-spacer";
  spacer.style.height = pad * 2 + entries.length * rowH + "px";
  const layer = document.createElement("div");
  layer.className = "v-rows";
  layer.style.top = pad + "px";
  container.replaceChildren(spacer, layer);

  const update = () => {
    const top = Math.max(0, container.scrollTop - pad);
    const start = Math.max(0, Math.floor(top / rowH) - 6);
    const count = Math.ceil(container.clientHeight / rowH) + 12;
    const end = Math.min(entries.length, start + count);
    const frag = document.createDocumentFragment();
    for (let i = start; i < end; i++) frag.appendChild(makeRow(entries[i], i));
    layer.replaceChildren(frag);
    layer.style.transform = `translateY(${start * rowH}px)`;
  };
  container.onscroll = () => { owner.scrollTop = container.scrollTop; update(); };
  container.scrollTop = owner.scrollTop || 0;
  update();
}

function makeItem(entry, ci, idx) {
  const el = document.createElement("div");
  el.className = "item" + (entry.isDir ? " is-dir" : "");
  el.dataset.isDir = entry.isDir ? "1" : "";
  el.dataset.path = entry.path;
  el.dataset.idx = String(idx);
  el.innerHTML =
    `<span class="ico">${entryIcon(entry)}</span>` +
    `<span class="nm" title="${escapeHtml(entry.path)}">${escapeHtml(entry.name)}</span>` +
    `<span class="meta">${entry.isDir ? "" : fmtSize(entry.size)}</span>` +
    `<span class="chev">${ICON.chev}</span>`;
  el.addEventListener("mousedown", (ev) => beginDragTracking(ev, entry, state.columns[ci]));
  el.addEventListener("click", (ev) => { if (!dragState.suppressClick) selectInColumn(ci, idx, ev); });
  el.addEventListener("dblclick", () => (entry.isDir ? selectInColumn(ci, idx) : openEntry(entry)));
  el.addEventListener("contextmenu", (ev) => {
    ev.preventDefault();
    ev.stopPropagation();
    const col = state.columns[ci];
    if (!col.sel.has(idx)) setOnly(col, idx);
    previewSelection(col);
    render();
    showContextMenu(ev.clientX, ev.clientY, { col, entries: selectedEntries(col), dirPath: null });
  });
  return el;
}

function renderColumns() {
  content.innerHTML = "";
  state.columns.forEach((col, ci) => {
    const el = document.createElement("div");
    el.className = "col";
    el.dataset.col = String(ci);
    el.addEventListener("contextmenu", (ev) => {
      if (ev.target === el) {
        ev.preventDefault();
        showContextMenu(ev.clientX, ev.clientY, { col, entries: [], dirPath: col.path });
      }
    });
    if (col.entries === null) {
      el.innerHTML = `<div class="col-empty">读取中…</div>`;
    } else if (col.error) {
      el.innerHTML = `<div class="col-error">${escapeHtml(col.error)}</div>`;
    } else if (col.entries.length === 0) {
      el.innerHTML = `<div class="col-empty">${ICON_EMPTY}<span>此文件夹为空<br>右键可新建文件夹</span></div>`;
    } else {
      content.appendChild(el); // 虚拟滚动需要先挂到 DOM 才能量出可视高度
      virtualize(el, col.entries, 32, (entry, idx) => {
        const item = makeItem(entry, ci, idx);
        if (col.sel.has(idx)) item.classList.add("selected");
        return item;
      }, col);
      if (col.truncated) {
        const tip = document.createElement("div");
        tip.className = "col-empty";
        tip.textContent = "条目过多，仅显示前 5000 项";
        el.appendChild(tip);
      }
    }
    if (el.parentNode !== content) content.appendChild(el);
  });
  // 滚动到最新一列（列数多时 #content 内部横向滚动，而不是把整个窗口撑宽）
  requestAnimationFrame(() => {
    content.scrollLeft = content.scrollWidth - content.clientWidth;
  });
}

function renderList() {
  const col = state.columns[state.columns.length - 1];
  content.innerHTML = "";
  if (!col) return;

  const head = document.createElement("div");
  head.className = "list-head";
  head.innerHTML = `<span>名称</span><span>大小</span><span>修改时间</span>`;
  content.appendChild(head);

  const body = document.createElement("div");
  body.className = "list-body";
  body.addEventListener("contextmenu", (ev) => {
    if (ev.target === body) {
      ev.preventDefault();
      showContextMenu(ev.clientX, ev.clientY, { col, entries: [], dirPath: col.path });
    }
  });

  if (col.entries === null) {
    body.innerHTML = `<div class="col-empty">读取中…</div>`;
  } else if (col.error) {
    body.innerHTML = `<div class="col-error">${escapeHtml(col.error)}</div>`;
  } else if (col.entries.length === 0) {
    body.innerHTML = `<div class="col-empty">${ICON_EMPTY}<span>此文件夹为空<br>右键可新建文件夹</span></div>`;
  } else {
    content.appendChild(body);
    virtualize(body, col.entries, 32, (entry, idx) => {
      const row = document.createElement("div");
      row.className = "lrow" + (col.sel.has(idx) ? " selected" : "");
      row.dataset.isDir = entry.isDir ? "1" : "";
      row.dataset.path = entry.path;
      row.dataset.idx = String(idx);
      row.innerHTML =
        `<span class="nm-cell"><span class="ico">${entryIcon(entry)}</span><span class="nm" title="${escapeHtml(entry.path)}">${escapeHtml(entry.name)}</span></span>` +
        `<span class="sz">${entry.isDir ? "" : fmtSize(entry.size)}</span>` +
        `<span class="dt">${fmtDate(entry.modified)}</span>`;
      row.addEventListener("mousedown", (ev) => beginDragTracking(ev, entry, col));
      row.addEventListener("click", (ev) => {
        if (dragState.suppressClick) return;
        if (ev.ctrlKey) toggleSel(col, idx);
        else if (ev.shiftKey) rangeSel(col, idx);
        else setOnly(col, idx);
        previewSelection(col);
        render();
      });
      row.addEventListener("dblclick", () => (entry.isDir ? enterDir(entry) : openEntry(entry)));
      row.addEventListener("contextmenu", (ev) => {
        ev.preventDefault(); ev.stopPropagation();
        if (!col.sel.has(idx)) setOnly(col, idx);
        previewSelection(col);
        render();
        showContextMenu(ev.clientX, ev.clientY, { col, entries: selectedEntries(col), dirPath: null });
      });
      return row;
    }, col);
  }
  if (body.parentNode !== content) content.appendChild(body);
}

function enterDir(entry, col = columnOf(entry)) {
  if (state.view === "list") navigateTo(entry.path);
  else if (col) selectInColumn(state.columns.indexOf(col), col.entries.indexOf(entry));
}

function escapeHtml(s) {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

/* ---------- 面包屑 / 按钮 / 状态栏 ---------- */

function currentPath() {
  const col = state.columns[state.columns.length - 1];
  return col ? col.path : "";
}

function syncCrumbs() {
  const nav = $("crumbs");
  nav.innerHTML = "";
  const path = currentPath();
  if (!path) return;
  const parts = path.split(/[\\/]+/).filter(Boolean);
  let acc = "";
  parts.forEach((p, i) => {
    acc = i === 0 && /^[A-Za-z]:$/.test(p) ? p + "\\" : (acc ? acc.replace(/[\\]+$/, "") + "\\" + p : p);
    const target = acc;
    const btn = document.createElement("button");
    btn.className = "crumb";
    btn.textContent = p;
    btn.title = target;
    btn.addEventListener("click", () => navigateTo(target));
    nav.appendChild(btn);
    if (i < parts.length - 1) {
      const sep = document.createElement("span");
      sep.className = "crumb-sep";
      sep.textContent = "›";
      nav.appendChild(sep);
    }
  });
}

function syncNavButtons() {
  $("btn-back").disabled = state.histIndex <= 0;
  $("btn-forward").disabled = state.histIndex >= state.history.length - 1;
  $("btn-up").disabled = !parentOf(currentPath());
}

function syncStatusBar() {
  const col = state.columns[state.columns.length - 1];
  const countEl = $("status-count");
  if (col && col.entries) {
    const n = col.sel.size;
    countEl.textContent = n > 0
      ? `已选 ${n} 项`
      : col.entries.length + " 个项目" + (col.truncated ? "（已截断）" : "");
  } else {
    countEl.textContent = "";
  }
  $("status-path").textContent = currentPath();
}

/* ---------- 预览面板 ---------- */

const previewState = { token: 0, timer: null };

function onSelectionChanged(path) {
  clearTimeout(previewState.timer);
  previewState.timer = setTimeout(() => showPreview(path), 90);
}

/** 把某列的选择同步给预览面板：单选看详情，多选看汇总 */
function previewSelection(col) {
  const entries = selectedEntries(col);
  const focus = col && col.selected >= 0 && col.entries ? col.entries[col.selected] : null;
  if (entries.length > 1) {
    clearTimeout(previewState.timer);
    previewState.timer = setTimeout(
      () => showMultiPreview(entries.length, entries.reduce((n, e) => n + (e.size || 0), 0)), 90);
    return;
  }
  onSelectionChanged(focus ? focus.path : null);
}

function showMultiPreview(count, bytes) {
  const token = ++previewState.token;
  const inner = $("preview-inner");
  const empty = $("preview-empty");
  $("preview-extra").classList.add("hidden");
  $("preview-extra").innerHTML = "";
  empty.classList.add("hidden");
  inner.classList.remove("hidden");
  $("preview-icon").innerHTML = ICON.folder;
  $("preview-name").textContent = `已选 ${count} 项`;
  $("preview-kind").textContent = "按住 Ctrl 点击可增删选择";
  $("preview-meta").innerHTML =
    `<dt>总大小</dt><dd>${fmtSize(bytes) || "0 B"}</dd>` +
    `<dt>操作</dt><dd>可批量复制、剪切、删除</dd>`;
  $("preview-path").textContent = "";
  void token;
}

function kindOf(name) {
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(i + 1).toUpperCase() + " 文件" : "文件";
}

async function showPreview(path) {
  const token = ++previewState.token;
  const inner = $("preview-inner");
  const empty = $("preview-empty");
  if (!path) {
    inner.classList.add("hidden");
    empty.classList.remove("hidden");
    $("preview-extra").classList.add("hidden");
    $("preview-extra").innerHTML = "";
    return;
  }
  $("preview-extra").classList.add("hidden");
  $("preview-extra").innerHTML = "";
  let p;
  try {
    p = await invoke("get_properties", { path });
  } catch {
    return;
  }
  if (token !== previewState.token) return; // 选择已变化，丢弃过期结果

  empty.classList.add("hidden");
  inner.classList.remove("hidden");
  $("preview-icon").innerHTML = entryIcon({ isDir: p.isDir, name: p.name });
  $("preview-name").textContent = p.name;
  $("preview-kind").textContent = p.isDir
    ? p.children != null ? `文件夹 · ${p.children.toLocaleString("zh-CN")} 个项目` : "文件夹"
    : kindOf(p.name);
  const rows = [
    ["大小", p.isDir ? "—" : fmtSize(p.size) || "0 B"],
    ["修改时间", fmtDate(p.modified)],
    ["创建时间", fmtDate(p.created)],
    ["属性", p.readOnly ? "只读" : "常规"],
  ];
  $("preview-meta").innerHTML = rows
    .map(([k, v]) => `<dt>${k}</dt><dd>${escapeHtml(String(v))}</dd>`)
    .join("");
  $("preview-path").textContent = p.path;
  showPreviewExtra(path, p);
}

/** 选中即预览：图片出缩略图，文本/HTML 出前 1.2KB 片段；读不出来就只留元数据 */
async function showPreviewExtra(path, p) {
  if (p.isDir) return;
  const ext = p.name.includes(".") ? p.name.split(".").pop().toLowerCase() : "";
  const token = previewState.token;
  const extra = $("preview-extra");
  try {
    if (IMAGE_EXT.has(ext) && ext !== "svg") {
      const r = await invoke("read_image_preview", { path });
      if (token !== previewState.token) return;
      const img = document.createElement("img");
      img.className = "preview-thumb";
      img.src = r.dataUrl;
      extra.innerHTML = "";
      extra.appendChild(img);
      extra.classList.remove("hidden");
      return;
    }
    if (TEXT_EXT.has(ext) || TEXT_NAMES.has(p.name.toLowerCase())) {
      const r = await invoke("read_text_preview", { path, maxBytes: 8192 });
      if (token !== previewState.token) return;
      const pre = document.createElement("pre");
      pre.className = "preview-snippet";
      pre.textContent = (r.text || "（空文件）").slice(0, 1200) + (r.truncated ? "\n…" : "");
      extra.innerHTML = "";
      extra.appendChild(pre);
      extra.classList.remove("hidden");
    }
  } catch {
    // 读不出来没关系，元数据还在
  }
}

/* ---------- 状态栏索引指示 ---------- */

async function refreshStatusChip() {
  let s;
  try {
    s = await invoke("index_status");
  } catch {
    return;
  }
  const dot = $("index-dot");
  const text = $("index-text");
  if (s.phase === "scanning") {
    dot.className = "dot-scanning";
    text.textContent = `索引中 · ${s.indexed.toLocaleString("zh-CN")} 项`;
  } else if (s.mode === "live") {
    dot.className = "dot-live";
    text.textContent = `实时监听 · ${s.journalVolumes} 卷`;
  } else {
    dot.className = "";
    text.textContent = "快照模式 · 每 5 分钟自动刷新";
  }
}

/* ---------- 侧边栏 ---------- */

async function loadSidebar() {
  state.quick = await invoke("user_folders");
  state.drives = await invoke("list_drives");
  renderSidebar();
}

function renderSidebar() {
  const quick = $("side-quick");
  quick.innerHTML = "";
  state.quick.forEach((f) => {
    const el = document.createElement("div");
    el.className = "side-item";
    el.dataset.path = f.path;
    el.innerHTML = `${QUICK_ICONS[f.name] || ICON.folder}<span class="nm">${escapeHtml(f.name)}</span>`;
    el.addEventListener("click", () => navigateTo(f.path));
    quick.appendChild(el);
  });

  const drives = $("side-drives");
  drives.innerHTML = "";
  state.drives.forEach((d) => {
    const el = document.createElement("div");
    el.className = "side-item drive" + (d.ready ? "" : " dim");
    el.dataset.path = d.letter + "\\";
    el.title = d.ready ? `${d.kind} · ${d.letter}` : "未就绪";
    let body = `<span class="nm">${escapeHtml(d.label)} (${d.letter})</span>`;
    if (d.ready && d.totalBytes > 0) {
      const usedPct = Math.min(100, Math.max(0, ((d.totalBytes - d.freeBytes) / d.totalBytes) * 100));
      body +=
        `<div class="drive-bar"><i style="width:${usedPct.toFixed(1)}%"></i></div>` +
        `<span class="drive-cap">${fmtSize(d.freeBytes)} 可用 / 共 ${fmtSize(d.totalBytes)}</span>`;
    }
    el.innerHTML = `${ICON.drive}<div class="drive-body">${body}</div>`;
    if (d.ready) el.addEventListener("click", () => navigateTo(d.letter + "\\"));
    drives.appendChild(el);
  });
  syncSidebarActive();
}

function syncSidebarActive() {
  const cur = currentPath().replace(/[\\/]+$/, "").toLowerCase();
  document.querySelectorAll(".side-item").forEach((el) => {
    el.classList.toggle("active", el.dataset.path && el.dataset.path.replace(/[\\/]+$/, "").toLowerCase() === cur);
  });
}

/* ---------- 文件操作 ---------- */

async function openEntry(entry) {
  try { await invoke("open_path", { path: entry.path }); }
  catch (e) { toast(e); }
}

async function doTrash(paths) {
  for (const p of paths) {
    try { await invoke("trash_path", { path: p }); }
    catch (e) { toast(e); return; }
  }
  toast(paths.length > 1 ? `已将 ${paths.length} 项移入回收站` : "已移入回收站");
  refreshAllColumns();
}

async function doRename(entry) {
  const col = columnOf(entry);
  const idx = col && col.entries ? col.entries.indexOf(entry) : -1;
  if (idx < 0) return;
  inlineRename(col, idx);
}

function inlineRename(col, idx) {
  render();
  const container = state.view === "columns"
    ? content.querySelector(`.col[data-col="${state.columns.indexOf(col)}"]`)
    : content.querySelector(".list-body");
  const itemEl = container.querySelector(`[data-idx="${idx}"]`);
  if (!itemEl) return;
  const nameEl = itemEl.querySelector(".nm");
  const entry = col.entries[idx];
  const input = document.createElement("input");
  input.className = "rename-input";
  input.value = entry.name;
  nameEl.replaceWith(input);
  input.focus();
  const dot = entry.name.lastIndexOf(".");
  input.setSelectionRange(0, entry.isDir || dot < 1 ? entry.name.length : dot);

  let done = false;
  const commit = async () => {
    if (done) return; done = true;
    const next = input.value.trim();
    if (next && next !== entry.name) {
      try {
        await invoke("rename_path", { from: entry.path, to: next });
        toast("已重命名 · Ctrl+Z 可撤销");
        refreshCurrent();
      } catch (e) { toast(e); render(); }
    } else render();
  };
  input.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") commit();
    if (ev.key === "Escape") { done = true; render(); }
    ev.stopPropagation();
  });
  input.addEventListener("blur", commit);
}

async function doCreateFolder() {
  const dir = currentPath();
  if (!dir) return;
  try {
    await invoke("create_folder", { parent: dir, name: "新建文件夹" });
    refreshCurrent();
  } catch (e) { toast(e); }
}

async function doPaste() {
  const clip = state.clipboard;
  if (!clip) return;
  await smartTransfer(clip.paths, currentPath(), clip.mode);
}

function refreshCurrent() {
  const col = lastColumn();
  if (col) { clearSel(col); loadColumn(col); onSelectionChanged(null); }
}

/* ---------- 拖拽（应用内 + 资源管理器拖入） ---------- */

const DRAG_THRESHOLD = 6;
let dragOrigin = null;

function beginDragTracking(ev, entry, col) {
  if (ev.button !== 0 || quickLook.open || overlayState.open) return;
  dragOrigin = { x: ev.clientX, y: ev.clientY, entry, col };
}

function startInternalDrag() {
  const { entry, col } = dragOrigin;
  const sel = selectedEntries(col);
  const paths = sel.length > 1 && sel.includes(entry) ? sel.map((e) => e.path) : [entry.path];
  dragState.paths = paths;
  dragState.active = true;
  const ghost = document.createElement("div");
  ghost.className = "drag-ghost";
  ghost.innerHTML = `${entryIcon(entry)}<span>${escapeHtml(paths.length > 1 ? `${paths.length} 项` : entry.name)}</span>`;
  document.body.appendChild(ghost);
  dragState.ghost = ghost;
  document.body.classList.add("dragging");
}

function moveInternalDrag(ev) {
  if (!dragState.ghost) return;
  dragState.ghost.style.left = ev.clientX + 13 + "px";
  dragState.ghost.style.top = ev.clientY + 11 + "px";
  const under = document.elementFromPoint(ev.clientX, ev.clientY);
  const item = under && under.closest(".item[data-is-dir='1'], .lrow[data-is-dir='1']");
  const colEl = under && under.closest(".col");
  const bodyEl = under && under.closest(".list-body");
  const host = item || colEl || bodyEl;
  document.querySelectorAll(".drop-target").forEach((el) => el.classList.remove("drop-target"));
  if (!host) { dragState.target = null; return; }
  host.classList.add("drop-target");
  let dir;
  if (item) dir = item.dataset.path;
  else if (colEl) dir = state.columns[Number(colEl.dataset.col)]?.path;
  else dir = currentPath();
  dragState.target = dir || null;
}

function finishInternalDrag(ev) {
  const target = dragState.target;
  const paths = dragState.paths;
  dragState.ghost?.remove();
  dragState.ghost = null;
  dragState.active = false;
  dragState.target = null;
  dragOrigin = null;
  document.body.classList.remove("dragging");
  document.querySelectorAll(".drop-target").forEach((el) => el.classList.remove("drop-target"));
  dragState.suppressClick = true;
  setTimeout(() => { dragState.suppressClick = false; }, 0);
  if (!target || !paths.length) return;
  if (paths.some((p) => target === p || target.startsWith(p.replace(/[\\/]+$/, "") + "\\"))) {
    toast("不能把文件夹放进它自己里面");
    return;
  }
  smartTransfer(paths, target, ev.ctrlKey ? "copy" : "move");
}

document.addEventListener("mousemove", (ev) => {
  if (!dragOrigin) return;
  if (!dragState.active) {
    if (Math.hypot(ev.clientX - dragOrigin.x, ev.clientY - dragOrigin.y) < DRAG_THRESHOLD) return;
    startInternalDrag();
  }
  moveInternalDrag(ev);
});
document.addEventListener("mouseup", (ev) => {
  if (!dragOrigin) return;
  if (dragState.active) finishInternalDrag(ev);
  else dragOrigin = null;
});
window.addEventListener("blur", () => {
  dragOrigin = null;
  dragState.ghost?.remove();
  dragState.ghost = null;
  dragState.active = false;
  document.body.classList.remove("dragging");
  document.querySelectorAll(".drop-target").forEach((el) => el.classList.remove("drop-target"));
});

let pendingConflictResolve = null;
function cancelConflict() {
  const resolve = pendingConflictResolve;
  if (!resolve) return;
  pendingConflictResolve = null;
  $("conflict-mask").classList.add("hidden");
  resolve(null);
}

async function resolveConflictStrategy(paths, dstDir) {
  let conflicts;
  try {
    conflicts = await invoke("check_conflicts", { sources: paths, dstDir });
  } catch { return "keep-both"; }
  if (!conflicts.length) return "keep-both";
  return new Promise((resolve) => {
    const mask = $("conflict-mask");
    $("conflict-list").innerHTML =
      `下面 ${conflicts.length} 项在目标位置已经存在：<br>` +
      conflicts.slice(0, 12).map((p) => escapeHtml(p.split(/[\\/]+/).pop() || p)).join("<br>") +
      (conflicts.length > 12 ? `<br>… 还有 ${conflicts.length - 12} 项` : "") +
      `<br><br>这次要怎么处理？（对全部冲突项生效）`;
    mask.classList.remove("hidden");
    const finish = (value) => {
      pendingConflictResolve = null;
      mask.classList.add("hidden");
      resolve(value);
    };
    pendingConflictResolve = finish;
    mask.querySelectorAll("[data-strategy]").forEach((btn) => {
      btn.onclick = () => finish(btn.dataset.strategy);
    });
    $("conflict-cancel").onclick = () => finish(null);
  });
}

async function smartTransfer(paths, dstDir, mode) {
  if (!paths.length || !dstDir) return;
  const strategy = await resolveConflictStrategy(paths, dstDir);
  if (!strategy) return;
  try {
    const r = await invoke("transfer_batch", { sources: paths, dstDir, mode, strategy });
    const verb = mode === "copy" ? "复制" : "移动";
    if (r.failed.length) {
      toast(`完成 ${r.ok} 项，${r.failed.length} 项失败：${r.failed[0]}`);
    } else {
      toast(`已${verb} ${r.ok} 项` +
        (r.skipped ? `，跳过 ${r.skipped} 项` : "") +
        (mode === "move" ? " · Ctrl+Z 可撤销" : ""));
    }
    if (mode === "move" && state.clipboard?.mode === "cut") state.clipboard = null;
    refreshAllColumns();
  } catch (e) {
    $("transfer-progress").classList.add("hidden");
    toast(e);
  }
}

async function doUndo() {
  try {
    const msg = await invoke("undo_last");
    toast(msg || "没有可撤销的操作");
    if (msg) refreshAllColumns();
  } catch (e) { toast(e); }
}

/* 后台操作的字节级进度 */
window.__TAURI__.event.listen("transfer-progress", (event) => {
  const p = event.payload;
  const box = $("transfer-progress");
  box.classList.remove("hidden");
  $("tp-name").textContent = p.name;
  $("tp-pct").textContent = p.percent + "%";
  $("tp-fill").style.width = p.percent + "%";
  $("tp-detail").textContent = `${fmtSize(p.current)} / ${fmtSize(p.total)}`;
  if (p.done) setTimeout(() => box.classList.add("hidden"), 1800);
});

async function refreshAllColumns() {
  for (const c of state.columns) {
    if (c.entries) { clearSel(c); await loadColumn(c); }
  }
  onSelectionChanged(null);
}

/* ---------- 右键菜单 ---------- */

/** ctx: { col, entries, dirPath } —— 菜单动作统一作用于当前选中项 */
function showContextMenu(x, y, ctx) {
  const menu = $("ctx-menu");
  menu.innerHTML = "";
  const add = (label, key, fn, cls = "") => {
    const el = document.createElement("div");
    el.className = "ctx-item " + cls;
    el.innerHTML = `<span>${escapeHtml(label)}</span>` + (key ? `<span class="key">${key}</span>` : "");
    el.addEventListener("click", () => { hideContextMenu(); fn(); });
    menu.appendChild(el);
  };
  const sep = () => {
    const el = document.createElement("div");
    el.className = "ctx-sep";
    menu.appendChild(el);
  };

  const entries = ctx.entries || [];
  const paths = entries.map((e) => e.path);
  if (paths.length) {
    const first = entries[0];
    add(paths.length > 1 ? `打开选中的 ${paths.length} 项` : (first.isDir ? "打开文件夹" : "打开"), "Enter", () => {
      const dir = entries.find((e) => e.isDir);
      if (dir) enterDir(dir, ctx.col);
      entries.filter((e) => !e.isDir).forEach(openEntry);
    });
    if (paths.length === 1) {
      add("在资源管理器中显示", "", () => invoke("reveal_in_explorer", { path: first.path }).catch((e) => toast(e)));
      if (!first.isDir) add("十六进制编辑", "", () => openHexEditor(first.path));
    }
    sep();
    add("复制", "Ctrl+C", () => setClipboard(paths, "copy"));
    add("剪切", "Ctrl+X", () => setClipboard(paths, "cut"));
    if (paths.length === 1) add("重命名", "F2", () => doRename(first));
    sep();
    add("删除", "Del", () => doTrash(paths), "danger");
    if (paths.length === 1) {
      sep();
      add("属性", "", () => showProps(first.path));
    }
  } else {
    add("新建文件夹", "", doCreateFolder);
    if (state.clipboard) add("粘贴", "Ctrl+V", doPaste);
    sep();
    add("刷新", "F5", refreshCurrent);
    add("属性", "", () => showProps(ctx.dirPath));
  }

  menu.classList.remove("hidden");
  const r = menu.getBoundingClientRect();
  menu.style.left = Math.min(x, window.innerWidth - r.width - 8) + "px";
  menu.style.top = Math.min(y, window.innerHeight - r.height - 8) + "px";
}

function hideContextMenu() { $("ctx-menu").classList.add("hidden"); }

/* ---------- 属性 ---------- */

async function showProps(path) {
  try {
    const p = await invoke("get_properties", { path });
    $("props-title").textContent = p.isDir ? "文件夹属性" : "文件属性";
    const rows = [
      ["名称", p.name],
      ["位置", parentOf(p.path) || p.path],
      ["类型", p.isDir ? "文件夹" : (p.name.includes(".") ? p.name.split(".").pop().toUpperCase() + " 文件" : "文件")],
      ["大小", p.isDir ? (p.children != null ? p.children + " 个项目" : "—") : fmtSize(p.size) || "0 B"],
      ["创建时间", fmtDate(p.created)],
      ["修改时间", fmtDate(p.modified)],
      ["属性", p.readOnly ? "只读" : "常规"],
    ];
    $("props-body").innerHTML = rows.map(([k, v]) => `<dt>${k}</dt><dd>${escapeHtml(String(v))}</dd>`).join("");
    $("modal-mask").classList.remove("hidden");
  } catch (e) { toast(e); }
}

/* ---------- 事件绑定 ---------- */

$("btn-back").addEventListener("click", goBack);
$("btn-forward").addEventListener("click", goForward);
$("btn-up").addEventListener("click", goUp);

$("btn-columns").addEventListener("click", () => setView("columns"));
$("btn-list").addEventListener("click", () => setView("list"));

function setView(v) {
  state.view = v;
  $("btn-columns").classList.toggle("active", v === "columns");
  $("btn-list").classList.toggle("active", v === "list");
  // 切换视图时把分栏栈收敛到当前目录
  const col = state.columns[state.columns.length - 1];
  if (col && v === "list") {
    state.columns = [{ ...col, selected: -1 }];
    if (col.entries === null) loadColumn(state.columns[0]);
  }
  render();
}

$("search-box").addEventListener("click", openSearch);

$("btn-preview").addEventListener("click", () => {
  const off = $("app").classList.toggle("no-preview");
  $("btn-preview").classList.toggle("active", !off);
});

$("btn-admin").addEventListener("click", async () => {
  try { await invoke("run_as_admin"); }
  catch (e) { toast(e); }
});

$("props-close").addEventListener("click", () => $("modal-mask").classList.add("hidden"));
$("modal-mask").addEventListener("click", (ev) => {
  if (ev.target === $("modal-mask")) $("modal-mask").classList.add("hidden");
});

document.addEventListener("click", hideContextMenu);
document.addEventListener("contextmenu", (ev) => {
  if (!ev.defaultPrevented) ev.preventDefault();
});

/* ---------- 设置页 ---------- */

async function openSettings() {
  let s;
  try { s = await invoke("get_settings"); }
  catch (e) { toast(e); return; }
  const roots = $("settings-roots");
  roots.innerHTML = "";
  const addRoot = (path, label) => {
    const el = document.createElement("label");
    el.innerHTML = `<input type="checkbox" value="${escapeHtml(path)}"> ${escapeHtml(label)}`;
    roots.appendChild(el);
  };
  for (const d of state.drives) {
    if (d.ready) addRoot(d.letter + "\\", `${d.label} (${d.letter})`);
  }
  const known = new Set([...roots.querySelectorAll("input")].map((i) => i.value.toLowerCase()));
  for (const p of s.scanRoots || []) {
    if (!known.has(p.toLowerCase())) addRoot(p, p);
  }
  const selected = new Set((s.scanRoots || []).map((p) => p.toLowerCase()));
  roots.querySelectorAll("input").forEach((i) => { i.checked = selected.has(i.value.toLowerCase()); });
  $("settings-excludes").value = (s.excludes || []).join("\n");
  $("settings-refresh").value = String(s.refreshSeconds || 300);
  $("settings-autostart").checked = !!s.autostart;
  $("settings-api").checked = s.apiEnabled !== false;
  $("settings-msg").textContent = "";
  try {
    const info = await invoke("api_info");
    $("settings-api-info").textContent = info.enabled && info.port
      ? `本地端口 ${info.port} · 令牌 ${String(info.token).slice(0, 12)}…；MCP 配置：exe --mcp`
      : info.enabled ? "接口未就绪，重启应用后可再试" : "已关闭";
  } catch { $("settings-api-info").textContent = ""; }
  $("settings-mask").classList.remove("hidden");
}

async function saveSettings() {
  const next = {
    scanRoots: [...$("settings-roots").querySelectorAll("input:checked")].map((i) => i.value),
    excludes: $("settings-excludes").value.split(/\r?\n/).map((s) => s.trim()).filter(Boolean),
    refreshSeconds: Number($("settings-refresh").value) || 300,
    autostart: $("settings-autostart").checked,
    apiEnabled: $("settings-api").checked,
  };
  try {
    await invoke("set_settings", { next });
    $("settings-mask").classList.add("hidden");
    toast("设置已保存 · 索引范围需刷新，API 开关需重启生效");
    refreshStatusChip();
  } catch (e) {
    $("settings-msg").textContent = String(e);
  }
}

$("btn-settings").addEventListener("click", openSettings);
$("settings-close").addEventListener("click", () => $("settings-mask").classList.add("hidden"));
$("settings-save").addEventListener("click", saveSettings);
$("settings-audit").addEventListener("click", async () => {
  try {
    const list = await invoke("audit_list", { limit: 100 });
    $("settings-audit-list").textContent = list.length
      ? list.map((e) => `${new Date(e.ts).toLocaleString("zh-CN")}  ${e.ok ? "✓" : "✗"}  ${e.tool}  ${e.args}  → ${e.detail}`).join("\n")
      : "还没有 AI / API 调用记录";
    $("settings-audit-list").classList.remove("hidden");
  } catch (e) { toast(e); }
});
$("settings-audit-clear").addEventListener("click", async () => {
  try {
    await invoke("audit_clear");
    $("settings-audit-list").textContent = "已清空";
    toast("操作记录已清空");
  } catch (e) { toast(e); }
});
$("settings-mask").addEventListener("click", (ev) => {
  if (ev.target === $("settings-mask")) $("settings-mask").classList.add("hidden");
});

document.addEventListener("keydown", (ev) => {
  if (ev.key === "Escape") {
    if (!$("settings-mask").classList.contains("hidden")) {
      $("settings-mask").classList.add("hidden");
      return;
    }
    if (!$("conflict-mask").classList.contains("hidden")) {
      cancelConflict();
      return;
    }
  }
  if (hexEditor.open) { handleHexKey(ev); return; }
  const tag = ev.target.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || ev.target.isContentEditable) return;
  if (tag === "BUTTON" && (ev.key === " " || ev.key === "Enter")) return;
  if (overlayState.open) return;
  if (quickLook.open) { handleQuickLookKey(ev); return; }

  const col = lastColumn();
  const mod = ev.ctrlKey || ev.metaKey;
  const selected = selectedEntries(col);
  const focus = col && col.selected >= 0 && col.entries ? col.entries[col.selected] : null;

  if (mod && ev.code === "Space") return; // 全局热键由 Rust 接管
  if (mod && ev.key.toLowerCase() === "a") {
    if (col && col.entries) { selectAll(col); previewSelection(col); render(); }
    ev.preventDefault();
  }
  else if (ev.altKey && ev.key === "ArrowLeft") { goBack(); ev.preventDefault(); }
  else if (ev.altKey && ev.key === "ArrowRight") { goForward(); ev.preventDefault(); }
  else if (ev.key === "Backspace") { goUp(); ev.preventDefault(); }
  else if (ev.key === "F5") { refreshCurrent(); ev.preventDefault(); }
  else if (ev.key === "Delete") {
    if (selected.length) { doTrash(selected.map((e) => e.path)); ev.preventDefault(); }
  }
  else if (ev.key === "F2") {
    if (focus) { doRename(focus); ev.preventDefault(); }
  }
  else if (mod && ev.key.toLowerCase() === "c") {
    if (selected.length) { setClipboard(selected.map((e) => e.path), "copy"); ev.preventDefault(); }
  }
  else if (mod && ev.key.toLowerCase() === "x") {
    if (selected.length) { setClipboard(selected.map((e) => e.path), "cut"); ev.preventDefault(); }
  }
  else if (mod && ev.key.toLowerCase() === "v") { doPaste(); ev.preventDefault(); }
  else if (mod && ev.key.toLowerCase() === "z") { doUndo(); ev.preventDefault(); }
  else if (ev.key === "Enter") {
    if (focus) {
      if (focus.isDir) enterDir(focus, col);
      else openEntry(focus);
      ev.preventDefault();
    }
  }
  else if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
    if (!col || !col.entries || !col.entries.length) return;
    const base = col.selected >= 0 ? col.selected : (ev.key === "ArrowDown" ? -1 : 0);
    const next = Math.max(0, Math.min(col.entries.length - 1, base + (ev.key === "ArrowDown" ? 1 : -1)));
    if (ev.shiftKey) rangeSel(col, next); else setOnly(col, next);
    previewSelection(col);
    render();
    const scope = state.view === "columns" ? ".col:last-child" : ".list-body";
    let el = content.querySelector(`${scope} [data-idx="${next}"]`);
    if (!el) {
      col.scrollTop = Math.max(0, (next - 6) * 32);
      render();
      el = content.querySelector(`${scope} [data-idx="${next}"]`);
    }
    if (el) el.scrollIntoView({ block: "nearest" });
    ev.preventDefault();
  }
  else if (ev.key === " ") { openQuickLook(); ev.preventDefault(); }
});

/* 资源管理器拖进来：Tauri 原生拖放事件（应用内拖动走上面的鼠标逻辑） */
window.__TAURI__.event.listen("tauri://drag-over", () => content.classList.add("drop-external"));
window.__TAURI__.event.listen("tauri://drag-leave", () => content.classList.remove("drop-external"));
window.__TAURI__.event.listen("tauri://drag-drop", async (event) => {
  content.classList.remove("drop-external");
  const paths = event.payload?.paths || [];
  if (!paths.length) return;
  const dpr = window.devicePixelRatio || 1;
  const x = (event.payload.position?.x || 0) / dpr;
  const y = (event.payload.position?.y || 0) / dpr;
  const under = document.elementFromPoint(x, y);
  const item = under && under.closest(".item[data-is-dir='1'], .lrow[data-is-dir='1']");
  const colEl = under && under.closest(".col");
  const dir = item?.dataset.path
    || (colEl ? state.columns[Number(colEl.dataset.col)]?.path : null)
    || currentPath();
  if (!dir) return;
  await smartTransfer(paths, dir, "copy");
});

/* ---------- 空格 Quick Look ---------- */

const TEXT_EXT = new Set([
  "txt", "md", "json", "jsonc", "js", "ts", "tsx", "jsx", "css", "scss", "html", "htm",
  "xml", "yaml", "yml", "toml", "ini", "log", "csv", "py", "rs", "go", "c", "cpp", "h",
  "hpp", "java", "sh", "ps1", "bat", "sql", "gitignore", "env", "properties", "srt", "svg",
]);
const TEXT_NAMES = new Set(["readme", "license", "makefile", "dockerfile", "changelog"]);
const HTML_EXT = new Set(["html", "htm", "xhtml"]);
const AUDIO_EXT = new Set(["mp3", "m4a", "m4b", "aac", "wav", "ogg", "oga", "opus", "flac", "wma"]);
const VIDEO_EXT = new Set(["mp4", "m4v", "webm", "mov", "mkv", "avi", "wmv", "mpeg", "mpg"]);

const quickLook = { open: false, token: 0, paths: [], idx: 0 };
const QL_VIEWS = ["image", "text", "html", "audio", "video", "hex", "meta"];
const HEX_PAGE = 65_536;
let qlHtmlSource = "";
let qlHtmlMode = "preview";
let hexState = { path: "", offset: 0, total: 0 };

function quickLookPaths() {
  const col = lastColumn();
  if (!col || !col.entries || !col.entries.length) return [];
  const sel = selectedEntries(col);
  return sel.length > 1 ? sel.map((e) => e.path) : col.entries.map((e) => e.path);
}

function entryByPath(path) {
  for (const col of state.columns) {
    if (col.entries) {
      const e = col.entries.find((x) => x.path === path);
      if (e) return e;
    }
  }
  return null;
}

function openQuickLook(startPath = null) {
  if (quickLook.open) return;
  const paths = quickLookPaths();
  if (!paths.length) return;
  let idx = startPath ? paths.indexOf(startPath) : -1;
  if (idx < 0) {
    const col = lastColumn();
    const focus = col && col.selected >= 0 && col.entries ? col.entries[col.selected] : null;
    idx = focus ? Math.max(0, paths.indexOf(focus.path)) : 0;
  }
  quickLook.open = true;
  quickLook.paths = paths;
  quickLook.idx = idx;
  $("quicklook").classList.remove("hidden");
  renderQuickLook();
}

function closeQuickLook() {
  if (!quickLook.open) return;
  quickLook.open = false;
  ++quickLook.token;
  $("ql-audio").pause();
  $("ql-audio").removeAttribute("src");
  $("ql-video").pause();
  $("ql-video").removeAttribute("src");
  $("quicklook").classList.add("hidden");
  content.focus();
}

function stepQuickLook(delta) {
  if (!quickLook.paths.length) return;
  quickLook.idx = (quickLook.idx + delta + quickLook.paths.length) % quickLook.paths.length;
  renderQuickLook();
}

function handleQuickLookKey(ev) {
  // 播放器自身的方向键用来拖进度，不要抢走
  if ((ev.target.tagName === "AUDIO" || ev.target.tagName === "VIDEO") && ev.key.startsWith("Arrow")) return;
  if (ev.key === "Escape" || ev.key === " ") closeQuickLook();
  else if (ev.key === "ArrowDown" || ev.key === "ArrowRight") stepQuickLook(1);
  else if (ev.key === "ArrowUp" || ev.key === "ArrowLeft") stepQuickLook(-1);
  ev.preventDefault();
  ev.stopPropagation();
}

function qlShow(which) {
  for (const v of QL_VIEWS) {
    const el = $("ql-" + v);
    if (el) el.classList.toggle("hidden", v !== which);
  }
  $("ql-body").classList.toggle("ql-fill", ["html", "video", "hex"].includes(which));
  $("ql-view-toggle").classList.toggle("hidden", which !== "html");
  $("ql-loading").classList.add("hidden");
}

/** 给 HTML 补上 UTF-8 声明，中文才不会乱码；sandbox iframe 里脚本不会执行 */
function htmlDocument(text) {
  if (/<head[^>]*>/i.test(text)) {
    return text.replace(/<head[^>]*>/i, (m) => m + '<meta charset="utf-8">');
  }
  if (/<html[^>]*>/i.test(text)) {
    return text.replace(/<html[^>]*>/i, (m) => m + '<head><meta charset="utf-8"></head>');
  }
  return '<meta charset="utf-8">' + text;
}

function showHtmlPreview() {
  $("ql-html").srcdoc = htmlDocument(qlHtmlSource);
  qlHtmlMode = "preview";
  $("ql-view-toggle").textContent = "源码";
  qlShow("html");
}

function toggleHtmlView() {
  if (qlHtmlMode === "preview") {
    $("ql-text").textContent = qlHtmlSource;
    qlHtmlMode = "source";
    $("ql-view-toggle").textContent = "预览";
    $("ql-html").classList.add("hidden");
    $("ql-text").classList.remove("hidden");
    $("ql-body").classList.remove("ql-fill");
  } else {
    showHtmlPreview();
  }
}

async function loadHex(path, offset, token = quickLook.token) {
  const r = await invoke("read_hex_preview", { path, offset, maxBytes: HEX_PAGE });
  if (token !== quickLook.token) return;
  const bytes = Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0));
  let dump = "";
  for (let i = 0; i < bytes.length; i += 16) {
    const row = bytes.subarray(i, i + 16);
    const hex = [...row].map((b) => b.toString(16).padStart(2, "0")).join(" ").padEnd(47, " ");
    const ascii = [...row].map((b) => (b >= 32 && b < 127 ? String.fromCharCode(b) : ".")).join("");
    dump += `${(r.offset + i).toString(16).padStart(8, "0")}  ${hex}  |${ascii}|\n`;
  }
  $("ql-hex-data").textContent = dump || "（空文件）";
  hexState = { path, offset: r.offset, total: r.total };
  $("ql-hex-range").textContent = `${r.offset ? fmtSize(r.offset) : "0 B"} / ${fmtSize(r.total)}`;
  $("ql-hex-prev").disabled = r.offset === 0;
  $("ql-hex-next").disabled = r.offset + bytes.length >= r.total;
  qlShow("hex");
}

function hexPage(delta) {
  loadHex(hexState.path, Math.max(0, hexState.offset + delta)).catch((e) => toast(String(e)));
}

async function renderQuickLook() {
  const path = quickLook.paths[quickLook.idx];
  const token = ++quickLook.token;
  const name = path.split(/[\\/]/).pop() || path;
  const ext = name.includes(".") ? name.split(".").pop().toLowerCase() : "";
  const entry = entryByPath(path);
  const isDir = !!(entry && entry.isDir);
  $("ql-name").textContent = name;
  $("ql-counter").textContent = `${quickLook.idx + 1} / ${quickLook.paths.length}`;
  const icon = entryIcon({ isDir, name });
  $("ql-icon").innerHTML = icon;
  $("ql-meta-icon").innerHTML = icon;

  // 清掉上一项的内容，并停掉正在播放的音视频
  const audio = $("ql-audio");
  const video = $("ql-video");
  audio.pause(); audio.removeAttribute("src");
  video.pause(); video.removeAttribute("src");
  $("ql-image").removeAttribute("src");
  $("ql-text").textContent = "";
  $("ql-html").srcdoc = "";
  $("ql-meta-list").innerHTML = "";
  $("ql-hex-data").textContent = "";
  $("ql-loading").classList.remove("hidden");
  for (const v of QL_VIEWS) $("ql-" + v).classList.add("hidden");

  try {
    if (isDir) { await showQuickLookMeta(path, token); return; }

    if (HTML_EXT.has(ext)) {
      const r = await invoke("read_text_preview", { path, maxBytes: 262144 });
      if (token !== quickLook.token) return;
      qlHtmlSource = r.text || "<p>（空文件）</p>";
      showHtmlPreview();
      return;
    }
    if (IMAGE_EXT.has(ext) && ext !== "svg") {
      const img = $("ql-image");
      const r = await invoke("read_image_preview", { path });
      if (token !== quickLook.token) return;
      img.onload = () => { if (token === quickLook.token) qlShow("image"); };
      img.onerror = () => { if (token === quickLook.token) { qlShow("meta"); showQuickLookMeta(path); } };
      img.src = r.dataUrl;
      img.classList.remove("hidden");
      return; // loading 由 onload / onerror 关闭
    }
    if (AUDIO_EXT.has(ext) || VIDEO_EXT.has(ext)) {
      const kind = AUDIO_EXT.has(ext) ? "audio" : "video";
      const url = await invoke("media_url", { path });
      if (token !== quickLook.token) return;
      $(kind === "audio" ? "ql-audio" : "ql-video").src = url;
      qlShow(kind);
      return;
    }
    if (TEXT_EXT.has(ext) || TEXT_NAMES.has(name.toLowerCase())) {
      const r = await invoke("read_text_preview", { path, maxBytes: 65536 });
      if (token !== quickLook.token) return;
      $("ql-text").textContent = r.text || "（空文件）";
      if (r.truncated) $("ql-text").textContent = "… 文件较大，仅显示前 64 KB …\n\n" + $("ql-text").textContent;
      qlShow("text");
      return;
    }
    // 其余一律按二进制看十六进制：EXE / DLL / 压缩包 / 数据库 …
    await loadHex(path, 0, token);
  } catch (e) {
    if (token !== quickLook.token) return;
    $("ql-text").textContent = `打不开这个文件：${e}\n\n试试在资源管理器中打开。`;
    qlShow("text");
  }
}

async function showQuickLookMeta(path, token = quickLook.token) {
  const p = await invoke("get_properties", { path });
  if (token !== quickLook.token) return;
  const rows = [
    ["类型", p.isDir ? "文件夹" : kindOf(p.name)],
    ["大小", p.isDir ? (p.children != null ? `${p.children} 个项目` : "—") : fmtSize(p.size) || "0 B"],
    ["修改时间", fmtDate(p.modified)],
    ["创建时间", fmtDate(p.created)],
    ["属性", p.readOnly ? "只读" : "常规"],
    ["位置", parentOf(p.path) || p.path],
  ];
  $("ql-meta-list").innerHTML = rows
    .map(([k, v]) => `<dt>${k}</dt><dd>${escapeHtml(String(v))}</dd>`)
    .join("");
  qlShow("meta");
}

$("ql-close").addEventListener("click", closeQuickLook);
$("ql-backdrop").addEventListener("click", closeQuickLook);
$("ql-view-toggle").addEventListener("click", toggleHtmlView);
$("ql-hex-prev").addEventListener("click", () => hexPage(-HEX_PAGE));
$("ql-hex-next").addEventListener("click", () => hexPage(HEX_PAGE));

/* ---------- 十六进制编辑器（右键进入，可改并写回） ---------- */

const HEX_PAGE_SIZE = 65_536;
const hexEditor = {
  open: false, path: "", total: 0, offset: 0,
  bytes: new Uint8Array(0), edits: new Map(),
  cursor: -1, editing: null, token: 0,
  closingArmed: false, reloadArmed: false,
};

function asciiOf(b) { return b >= 32 && b < 127 ? String.fromCharCode(b) : "."; }

function hexByteAt(abs) {
  if (hexEditor.edits.has(abs)) return hexEditor.edits.get(abs);
  const i = abs - hexEditor.offset;
  return i >= 0 && i < hexEditor.bytes.length ? hexEditor.bytes[i] : 0;
}

function refreshHexCells(off) {
  const b = hexByteAt(off);
  document.querySelectorAll(`.hex-cell[data-off="${off}"]`).forEach((el) => {
    el.classList.toggle("changed", hexEditor.edits.has(off));
    el.textContent = el.dataset.kind === "hex"
      ? b.toString(16).padStart(2, "0").toUpperCase()
      : asciiOf(b);
  });
}

function updateHexStatus() {
  const n = hexEditor.edits.size;
  $("hex-status").textContent = n ? `已改 ${n} 字节 · 未保存` : "未修改";
  $("hex-status").classList.toggle("dirty", n > 0);
  const name = hexEditor.path.split(/[\\/]+/).pop() || hexEditor.path;
  $("hex-title").textContent = name + (n ? " *" : "");
}

function makeHexCell(off, kind, text) {
  const el = document.createElement("span");
  el.className = `hex-cell ${kind}` +
    (hexEditor.edits.has(off) ? " changed" : "") +
    (hexEditor.cursor === off ? " selected" : "");
  el.dataset.off = String(off);
  el.dataset.kind = kind;
  el.textContent = text;
  return el;
}

function renderHexDump() {
  const root = $("hex-dump");
  root.innerHTML = "";
  const frag = document.createDocumentFragment();
  for (let i = 0; i < hexEditor.bytes.length; i += 16) {
    const line = document.createElement("div");
    line.className = "hexline";
    const off = document.createElement("span");
    off.className = "hexoff";
    off.textContent = (hexEditor.offset + i).toString(16).padStart(8, "0");
    line.appendChild(off);
    const hex = document.createElement("span");
    hex.className = "hexbytes";
    const ascii = document.createElement("span");
    ascii.className = "hexascii";
    for (let j = 0; j < 16 && i + j < hexEditor.bytes.length; j++) {
      const abs = hexEditor.offset + i + j;
      const b = hexByteAt(abs);
      hex.appendChild(makeHexCell(abs, "hex", b.toString(16).padStart(2, "0").toUpperCase()));
      ascii.appendChild(makeHexCell(abs, "ascii", asciiOf(b)));
    }
    line.appendChild(hex);
    line.appendChild(ascii);
    frag.appendChild(line);
  }
  root.appendChild(frag);
  $("hex-range").textContent =
    `${hexEditor.offset ? fmtSize(hexEditor.offset) : "0 B"} / ${fmtSize(hexEditor.total)} · ${hexEditor.bytes.length} B`;
  $("hex-prev").disabled = hexEditor.offset === 0;
  $("hex-next").disabled = hexEditor.offset + hexEditor.bytes.length >= hexEditor.total;
}

async function loadHexPage(offset) {
  const token = ++hexEditor.token;
  try {
    const r = await invoke("read_hex_preview", { path: hexEditor.path, offset, maxBytes: HEX_PAGE_SIZE });
    if (!hexEditor.open || token !== hexEditor.token) return;
    hexEditor.bytes = Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0));
    hexEditor.offset = r.offset;
    hexEditor.total = r.total;
    hexEditor.cursor = -1;
    hexEditor.editing = null;
    renderHexDump();
    updateHexStatus();
  } catch (e) {
    toast(e);
  }
}

function openHexEditor(path) {
  if (hexEditor.open) return;
  hexEditor.open = true;
  hexEditor.path = path;
  hexEditor.total = 0;
  hexEditor.offset = 0;
  hexEditor.bytes = new Uint8Array(0);
  hexEditor.edits.clear();
  hexEditor.cursor = -1;
  hexEditor.closingArmed = false;
  hexEditor.reloadArmed = false;
  $("hex-icon").innerHTML = ICON.file;
  $("hex-editor").classList.remove("hidden");
  loadHexPage(0);
}

function closeHexEditor() {
  if (!hexEditor.open) return;
  if (hexEditor.editing) cancelHexEdit();
  if (hexEditor.edits.size && !hexEditor.closingArmed) {
    hexEditor.closingArmed = true;
    toast("有未保存的改动 · 再按一次 Esc 放弃并关闭");
    setTimeout(() => { hexEditor.closingArmed = false; }, 3000);
    return;
  }
  hexEditor.open = false;
  hexEditor.closingArmed = false;
  ++hexEditor.token;
  $("hex-editor").classList.add("hidden");
  content.focus();
}

function applyHexByte(off, byte) {
  const i = off - hexEditor.offset;
  const original = i >= 0 && i < hexEditor.bytes.length ? hexEditor.bytes[i] : 0;
  if (byte === original) hexEditor.edits.delete(off);
  else hexEditor.edits.set(off, byte);
}

function refreshHexSelection() {
  document.querySelectorAll(".hex-cell.selected").forEach((el) => el.classList.remove("selected"));
  if (hexEditor.cursor < 0) return;
  document.querySelectorAll(`.hex-cell[data-off="${hexEditor.cursor}"]`).forEach((el) => el.classList.add("selected"));
  const el = document.querySelector(`.hex-cell[data-off="${hexEditor.cursor}"]`);
  if (el) el.scrollIntoView({ block: "nearest" });
}

function moveHexCursor(delta) {
  const from = hexEditor.cursor < 0 ? hexEditor.offset : hexEditor.cursor;
  let next = from + delta;
  next = Math.max(hexEditor.offset, Math.min(hexEditor.offset + hexEditor.bytes.length - 1, next));
  if (next < 0) return;
  hexEditor.cursor = next;
  refreshHexSelection();
}

function startHexEdit(off, kind, el) {
  if (hexEditor.editing) commitHexEdit();
  hexEditor.cursor = off;
  refreshHexSelection();
  hexEditor.editing = { el, off, kind };
  el.classList.add("editing");
  el.textContent = "";
  el.contentEditable = "true";
  el.focus();
}

function commitHexEdit() {
  const e = hexEditor.editing;
  if (!e) return;
  hexEditor.editing = null;
  e.el.contentEditable = "false";
  e.el.classList.remove("editing");
  const raw = e.el.textContent;
  if (e.kind === "hex") {
    const clean = raw.replace(/[^0-9a-fA-F]/g, "").slice(0, 2);
    if (clean.length === 2) applyHexByte(e.off, parseInt(clean, 16));
  } else {
    const ch = raw.slice(0, 1);
    if (ch) applyHexByte(e.off, ch.charCodeAt(0) & 0xff);
  }
  refreshHexCells(e.off);
  updateHexStatus();
}

function cancelHexEdit() {
  const e = hexEditor.editing;
  if (!e) return;
  hexEditor.editing = null;
  e.el.contentEditable = "false";
  e.el.classList.remove("editing");
  refreshHexCells(e.off);
}

async function saveHexEdits() {
  if (hexEditor.editing) commitHexEdit();
  const entries = [...hexEditor.edits.entries()].sort((a, b) => a[0] - b[0]);
  if (!entries.length) { toast("还没有改动"); return; }
  // 把连续的改动合并成几段写回，避免一次写整页覆盖别处的修改
  const groups = [];
  let start = entries[0][0];
  let bytes = [entries[0][1]];
  for (let i = 1; i < entries.length; i++) {
    const [off, b] = entries[i];
    if (off === start + bytes.length) bytes.push(b);
    else { groups.push([start, bytes]); start = off; bytes = [b]; }
  }
  groups.push([start, bytes]);
  try {
    for (const [off, list] of groups) {
      let binary = "";
      for (const b of list) binary += String.fromCharCode(b);
      await invoke("write_hex_patch", { path: hexEditor.path, offset: off, data: btoa(binary) });
    }
    toast(`已写回 ${entries.length} 个字节`);
    hexEditor.edits.clear();
    updateHexStatus();
    renderHexDump();
    $("hex-status").textContent = "已保存";
  } catch (e) {
    toast(e);
  }
}

function handleHexKey(ev) {
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "s") {
    saveHexEdits(); ev.preventDefault(); return;
  }
  if (ev.key === "Escape") {
    if (hexEditor.editing) cancelHexEdit();
    else closeHexEditor();
    ev.preventDefault(); return;
  }
  if (hexEditor.editing) return; // 输入交给 contenteditable
  const delta = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -16, ArrowDown: 16 }[ev.key];
  if (delta !== undefined) { moveHexCursor(delta); ev.preventDefault(); }
}

$("hex-dump").addEventListener("click", (ev) => {
  const cell = ev.target.closest(".hex-cell");
  if (cell) startHexEdit(Number(cell.dataset.off), cell.dataset.kind, cell);
});
$("hex-dump").addEventListener("input", (ev) => {
  const e = hexEditor.editing;
  if (!e || ev.target !== e.el) return;
  const clean = e.kind === "hex"
    ? e.el.textContent.replace(/[^0-9a-fA-F]/g, "").slice(0, 2).toUpperCase()
    : e.el.textContent.slice(0, 1);
  if (e.el.textContent !== clean) e.el.textContent = clean;
  const range = document.createRange();
  range.selectNodeContents(e.el);
  range.collapse(false);
  const sel = getSelection();
  sel.removeAllRanges();
  sel.addRange(range);
  if (clean.length === (e.kind === "hex" ? 2 : 1)) {
    commitHexEdit();
    moveHexCursor(1);
  }
});
$("hex-save").addEventListener("click", saveHexEdits);
$("hex-reload").addEventListener("click", () => {
  if (hexEditor.edits.size && !hexEditor.reloadArmed) {
    hexEditor.reloadArmed = true;
    toast("再点一次「重新读取」，放弃未保存的改动");
    setTimeout(() => { hexEditor.reloadArmed = false; }, 3000);
    return;
  }
  hexEditor.reloadArmed = false;
  hexEditor.edits.clear();
  loadHexPage(hexEditor.offset);
  toast("已重新读取");
});
$("hex-close").addEventListener("click", closeHexEditor);
$("hex-backdrop").addEventListener("click", closeHexEditor);
$("hex-prev").addEventListener("click", () => loadHexPage(Math.max(0, hexEditor.offset - HEX_PAGE_SIZE)));
$("hex-next").addEventListener("click", () => loadHexPage(hexEditor.offset + HEX_PAGE_SIZE));
$("ql-hex-edit").addEventListener("click", () => {
  const path = quickLook.paths[quickLook.idx];
  closeQuickLook();
  openHexEditor(path);
});

/* ---------- P2：极速搜索浮层 ---------- */

const overlayState = {
  open: false,
  mode: "name", // name = 文件名索引；content = 文件内容全文
  sel: 0,
  hits: [],
  timer: null,
  poll: null,
  lastPhase: "",
};

function openSearch() {
  if (overlayState.open) return;
  overlayState.open = true;
  overlayState.sel = 0;
  overlayState.hits = [];
  $("overlay").classList.remove("hidden");
  const input = $("overlay-input");
  input.value = "";
  renderHits();
  refreshIndexStatus(true);
  input.focus();
  overlayState.poll = setInterval(() => refreshIndexStatus(false), 1200);
}

function closeSearch() {
  if (!overlayState.open) return;
  overlayState.open = false;
  $("overlay").classList.add("hidden");
  clearInterval(overlayState.poll);
  content.focus();
}

async function refreshIndexStatus(first) {
  let s;
  try {
    s = await invoke("index_status");
  } catch {
    return;
  }
  const el = $("overlay-status");
  const n = s.indexed.toLocaleString("zh-CN");
  if (s.phase === "scanning") {
    el.textContent = `正在索引… 已收录 ${n} 项，可立即搜索`;
  } else if (s.phase === "ready") {
    const mode =
      s.mode === "live"
        ? `实时监听中 · ${s.journalVolumes} 卷`
        : "快照模式 · 每 5 分钟自动刷新（以管理员运行可启用实时监听）";
    const lr = s.lastRefresh
      ? ` · 上次刷新 ${new Date(s.lastRefresh).toLocaleTimeString("zh-CN", { hour12: false })}`
      : "";
    el.textContent = `${mode} · ${n} 项${lr}` + (s.truncated ? ` · 已达上限 ${s.maxRecords.toLocaleString("zh-CN")}` : "");
  } else {
    el.textContent = "索引尚未启动";
  }
  // 扫描刚完成时刷新一次结果，让用户看到新入库的内容
  if (!first && overlayState.lastPhase === "scanning" && s.phase === "ready") {
    doSearch();
  }
  overlayState.lastPhase = s.phase;
}

function queueSearch() {
  clearTimeout(overlayState.timer);
  overlayState.timer = setTimeout(doSearch, 90);
}

async function doSearch() {
  const q = $("overlay-input").value.trim();
  if (!q) {
    overlayState.hits = [];
    renderHits();
    return;
  }
  try {
    if (overlayState.mode === "content") {
      overlayState.hits = await invoke("content_grep", { q, dir: currentPath(), maxHits: 80 });
    } else {
      overlayState.hits = await invoke("search", { q, limit: 200 });
    }
  } catch {
    overlayState.hits = [];
  }
  overlayState.sel = 0;
  renderHits();
}

function renderHits() {
  const box = $("overlay-results");
  box.innerHTML = "";
  const q = $("overlay-input").value.trim();

  if (!overlayState.hits.length) {
    const empty = document.createElement("div");
    empty.className = "col-empty";
    empty.textContent = !q ? "输入关键词开始搜索"
      : overlayState.mode === "content" ? "内容里没找到——换个词，或点右下角切回文件名搜索"
      : "没有匹配结果——换个关键词，或试试 ext:pdf、size:>10mb";
    box.appendChild(empty);
    return;
  }

  overlayState.hits.slice(0, 80).forEach((h, i) => {
    const el = document.createElement("div");
    el.className = "hit" + (i === overlayState.sel ? " selected" : "");
    if (h.line !== undefined) {
      // 内容命中：显示文件路径、行号和命中行
      el.innerHTML =
        `<span class="ico">${entryIcon({ name: h.path, isDir: false })}</span>` +
        `<span class="body"><div class="nm">${highlight(h.text, q)}</div><div class="pt">${escapeHtml(h.path)}</div></span>` +
        `<span class="ln">:${h.line}</span>`;
    } else {
      const meta = h.isDir ? "文件夹" : fmtSize(h.size);
      const marked = highlight(h.name, q);
      const note = marked.includes("<mark>") ? "" : `<span class="py-tag">拼音</span>`;
      el.innerHTML =
        `<span class="ico">${entryIcon(h)}</span>` +
        `<span class="body"><div class="nm">${marked}${note}</div><div class="pt">${escapeHtml(h.path)}</div></span>` +
        `<span class="meta">${meta}</span>`;
    }
    el.addEventListener("mousemove", () => {
      if (overlayState.sel !== i) {
        overlayState.sel = i;
        updateSel();
      }
    });
    el.addEventListener("click", () => activateHit(h));
    box.appendChild(el);
  });

  if (overlayState.hits.length > 80) {
    const tip = document.createElement("div");
    tip.className = "col-empty";
    tip.textContent = `仅显示前 80 条，共 ${overlayState.hits.length} 条——输入更精确的词缩小范围`;
    box.appendChild(tip);
  }
}

function updateSel() {
  document.querySelectorAll("#overlay-results .hit").forEach((el, i) => {
    el.classList.toggle("selected", i === overlayState.sel);
  });
  const sel = document.querySelector("#overlay-results .hit.selected");
  if (sel) sel.scrollIntoView({ block: "nearest" });
}

function activateHit(h) {
  if (h.isDir) {
    closeSearch();
    navigateTo(h.path);
  } else {
    invoke("open_path", { path: h.path }).catch((e) => toast(e));
  }
}

/* 命中词高亮：把查询中的普通词在文件名里标出来 */
function highlight(name, q) {
  const terms = q
    .split(/\s+/)
    .map((t) => t.replace(/^"+|"+$/g, ""))
    .filter((t) => t && !/^(ext|size):/i.test(t))
    .map((t) => t.toLowerCase());
  if (!terms.length) return escapeHtml(name);

  const lower = name.toLowerCase();
  const ranges = [];
  for (const t of terms) {
    let i = 0;
    while ((i = lower.indexOf(t, i)) >= 0) {
      ranges.push([i, i + t.length]);
      i += t.length;
    }
  }
  if (!ranges.length) return escapeHtml(name);

  ranges.sort((a, b) => a[0] - b[0]);
  const merged = [];
  for (const r of ranges) {
    const last = merged[merged.length - 1];
    if (last && r[0] <= last[1]) last[1] = Math.max(last[1], r[1]);
    else merged.push([r[0], r[1]]);
  }
  let html = "", pos = 0;
  for (const [s, e] of merged) {
    html += escapeHtml(name.slice(pos, s)) + "<mark>" + escapeHtml(name.slice(s, e)) + "</mark>";
    pos = e;
  }
  html += escapeHtml(name.slice(pos));
  return html;
}

$("overlay-input").addEventListener("input", queueSearch);
$("overlay-input").addEventListener("keydown", (ev) => {
  const max = Math.min(overlayState.hits.length, 80) - 1;
  if (ev.key === "Escape") {
    closeSearch();
  } else if (ev.key === "ArrowDown") {
    overlayState.sel = Math.min(overlayState.sel + 1, Math.max(max, 0));
    updateSel();
    ev.preventDefault();
  } else if (ev.key === "ArrowUp") {
    overlayState.sel = Math.max(overlayState.sel - 1, 0);
    updateSel();
    ev.preventDefault();
  } else if (ev.key === "Enter") {
    const h = overlayState.hits[overlayState.sel];
    if (h) activateHit(h);
  }
  ev.stopPropagation();
});
$("overlay-backdrop").addEventListener("click", closeSearch);
$("btn-search-mode").addEventListener("click", () => {
  overlayState.mode = overlayState.mode === "name" ? "content" : "name";
  const content = overlayState.mode === "content";
  $("btn-search-mode").textContent = content ? "搜文件名" : "搜内容";
  $("overlay-input").placeholder = content
    ? "在当前文件夹里按内容搜索 · 试试 TODO、函数名、配置项"
    : "搜索这台电脑 · 支持拼音 bg、ext:pdf、size:>10mb、完整短语";
  queueSearch();
});

$("btn-rescan").addEventListener("click", async () => {
  try {
    await invoke("rescan");
    toast("正在重新建立索引…");
    refreshIndexStatus(true);
  } catch (e) {
    toast(e);
  }
});

// 全局热键 Ctrl+Space（Rust 侧注册，事件转发到这里）
window.__TAURI__.event.listen("hotkey-search", () => openSearch());

/* ---------- 启动 ---------- */

(async function init() {
  $("btn-columns").classList.add("active");
  await loadSidebar();
  const home = (await invoke("user_folders")).find((f) => f.name === "文档");
  await navigateTo(home ? home.path : "C:\\");
  content.focus();
  refreshStatusChip();
  setInterval(refreshStatusChip, 20000);
  try {
    if (!(await invoke("is_admin"))) $("btn-admin").classList.remove("hidden");
  } catch { /* 老版本后端忽略 */ }
})();