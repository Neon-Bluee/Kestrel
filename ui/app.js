const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const state = {
  places: [],
  showHidden: false,
  splitMode: false,
  previewOpen: true,
  activePane: 0,
  panes: [],
  paletteOpen: false,
  paletteHits: [],
  paletteIndex: 0,
  searchTimer: null,
};

function makeTab(path) {
  return { id: crypto.randomUUID(), path, parent: null, entries: [], selected: 0 };
}
function activePaneObj() { return state.panes[state.activePane]; }
function activeTabObj(pane = activePaneObj()) { return pane.tabs[pane.activeTab]; }
function escapeHtml(str) {
  return String(str).replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}
function formatSize(bytes) {
  if (!bytes) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0, val = bytes;
  while (val >= 1024 && i < units.length - 1) { val /= 1024; i++; }
  return `${val < 10 && i > 0 ? val.toFixed(1) : Math.round(val)} ${units[i]}`;
}
function formatDate(ms) {
  if (!ms) return "—";
  return new Date(ms).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}
function baseName(p) {
  if (p === "/" || p.endsWith(":\\")) return p;
  const parts = p.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] || p;
}
function iconFor(entry) {
  if (entry.kind === "dir") return "📁";
  if (entry.kind === "symlink") return "🔗";
  const ext = entry.extension || "";
  if (["png", "jpg", "jpeg", "gif", "webp", "svg", "avif"].includes(ext)) return "🖼";
  if (ext === "pdf") return "📕";
  if (["rs", "ts", "js", "py", "c", "cpp", "json", "toml", "md", "html", "css"].includes(ext)) return "📄";
  if (["zip", "tar", "gz", "7z", "rar"].includes(ext)) return "📦";
  return "📃";
}

async function navigate(paneIdx, path) {
  const pane = state.panes[paneIdx];
  const tab = pane.tabs[pane.activeTab];
  try {
    const listing = await invoke("list_dir", { path, showHidden: state.showHidden, sortBy: "name", sortOrder: "asc" });
    tab.path = listing.path;
    tab.parent = listing.parent;
    tab.entries = listing.entries;
    tab.selected = Math.min(tab.selected, Math.max(0, tab.entries.length - 1));
    if (paneIdx === state.activePane) invoke("watch_dir", { path: listing.path }).catch(() => {});
    render();
    if (paneIdx === state.activePane && state.previewOpen) loadSelectedPreview();
  } catch (err) {
    setStatus(`Error: ${err}`);
  }
}

async function loadSelectedPreview() {
  const tab = activeTabObj();
  const entry = tab?.entries[tab.selected];
  const titleEl = document.getElementById("preview-title");
  const metaEl = document.getElementById("preview-meta");
  const bodyEl = document.getElementById("preview-body");
  if (!entry) {
    titleEl.textContent = "Quick Preview";
    metaEl.textContent = "";
    bodyEl.innerHTML = `<div class="empty-state">Folder is empty</div>`;
    return;
  }
  titleEl.textContent = entry.name;
  metaEl.textContent = entry.kind === "dir" ? "Folder" : formatSize(entry.size);
  try {
    const payload = await invoke("preview_file", { path: entry.path });
    if (payload.kind === "text") {
      metaEl.textContent = `${payload.language} · ${formatSize(payload.size)}${payload.truncated ? " (128 KB head)" : ""}`;
      bodyEl.innerHTML = `<pre class="preview-code">${escapeHtml(payload.content)}</pre>`;
    } else if (payload.kind === "image") {
      bodyEl.innerHTML = `<img class="preview-img" src="${escapeHtml(convertFileSrc(payload.path))}" alt="${escapeHtml(entry.name)}" />`;
    } else if (payload.kind === "pdf") {
      bodyEl.innerHTML = `<iframe class="preview-pdf" src="${escapeHtml(convertFileSrc(payload.path))}"></iframe>`;
    } else if (payload.kind === "directory") {
      bodyEl.innerHTML = `<div class="empty-state">${payload.item_count} items inside</div>`;
    } else {
      bodyEl.innerHTML = `<div class="empty-state">Binary file (${escapeHtml(payload.extension || "unknown")}) · ${formatSize(payload.size)}</div>`;
    }
  } catch (err) {
    bodyEl.innerHTML = `<div class="empty-state">Preview unavailable: ${escapeHtml(err)}</div>`;
  }
}

function renderPlaces() {
  const curPath = activeTabObj()?.path;
  const container = document.getElementById("places-list");
  container.innerHTML = state.places
    .map((p) => `<button class="place-btn ${curPath === p.path ? "active" : ""}" data-path="${escapeHtml(p.path)}">${escapeHtml(p.label)}</button>`)
    .join("");
  container.querySelectorAll(".place-btn").forEach((btn) => {
    btn.addEventListener("click", () => navigate(state.activePane, btn.dataset.path));
  });
}

function renderBreadcrumbs() {
  const path = activeTabObj()?.path || "/";
  const el = document.getElementById("breadcrumbs");
  const isUnix = path.startsWith("/");
  const parts = path.split(/[\\/]/).filter(Boolean);
  const crumbs = [];
  if (isUnix) crumbs.push({ label: "/", path: "/" });
  let acc = "";
  for (const part of parts) {
    acc = isUnix ? `${acc}/${part}` : acc ? `${acc}\\${part}` : `${part}\\`;
    crumbs.push({ label: part, path: acc });
  }
  el.innerHTML = crumbs
    .map((c, i) => `${i > 0 ? `<span class="crumb-sep">/</span>` : ""}<button class="crumb" data-path="${escapeHtml(c.path)}">${escapeHtml(c.label)}</button>`)
    .join("");
  el.querySelectorAll(".crumb").forEach((b) => {
    b.addEventListener("click", () => navigate(state.activePane, b.dataset.path));
  });
}

function renderPanes() {
  const container = document.getElementById("panes-container");
  const visibleCount = state.splitMode ? 2 : 1;
  container.innerHTML = "";
  for (let pIdx = 0; pIdx < visibleCount; pIdx++) {
    const pane = state.panes[pIdx];
    const tab = pane.tabs[pane.activeTab];
    const paneEl = document.createElement("div");
    paneEl.className = `pane ${pIdx === state.activePane ? "focused" : ""}`;
    paneEl.addEventListener("mousedown", () => {
      if (state.activePane !== pIdx) {
        state.activePane = pIdx;
        invoke("watch_dir", { path: tab.path }).catch(() => {});
        render();
        if (state.previewOpen) loadSelectedPreview();
      }
    });
    const tabsHtml = pane.tabs.map((t, tIdx) => `
      <div class="tab ${tIdx === pane.activeTab ? "active" : ""}" data-tab="${tIdx}">
        <span class="tab-name">${escapeHtml(baseName(t.path))}</span>
        ${pane.tabs.length > 1 ? `<span class="tab-close" data-close="${tIdx}">✕</span>` : ""}
      </div>`).join("");
    const rowsHtml = tab.entries.length === 0
      ? `<div class="empty-state">No files in this directory</div>`
      : tab.entries.map((entry, rIdx) => `
        <div class="file-row ${rIdx === tab.selected ? "selected" : ""}" data-row="${rIdx}">
          <span>${iconFor(entry)}</span>
          <span class="file-name">${escapeHtml(entry.name)}</span>
          <span class="file-meta">${entry.kind === "dir" ? "Folder" : formatSize(entry.size)}</span>
          <span class="file-meta">${formatDate(entry.modified_ms)}</span>
        </div>`).join("");
    paneEl.innerHTML = `<div class="tab-strip">${tabsHtml}<button class="tab-add" title="New Tab (⌘T)">+</button></div><div class="file-list">${rowsHtml}</div>`;
    paneEl.querySelectorAll(".tab").forEach((el) => {
      el.addEventListener("click", (e) => {
        if (e.target.dataset.close !== undefined) { closeTab(pIdx, Number(e.target.dataset.close)); return; }
        pane.activeTab = Number(el.dataset.tab);
        navigate(pIdx, pane.tabs[pane.activeTab].path);
      });
    });
    paneEl.querySelector(".tab-add").addEventListener("click", () => addTab(pIdx));
    paneEl.querySelectorAll(".file-row").forEach((row) => {
      const rIdx = Number(row.dataset.row);
      row.addEventListener("click", () => {
        state.activePane = pIdx;
        tab.selected = rIdx;
        render();
        if (state.previewOpen) loadSelectedPreview();
      });
      row.addEventListener("dblclick", () => activateEntry(pIdx, tab.entries[rIdx]));
    });
    container.appendChild(paneEl);
  }
}

async function activateEntry(paneIdx, entry) {
  if (!entry) return;
  if (entry.kind === "dir") await navigate(paneIdx, entry.path);
  else invoke("open_item", { path: entry.path }).catch((e) => setStatus(`Open failed: ${e}`));
}
function addTab(paneIdx = state.activePane) {
  const pane = state.panes[paneIdx];
  const currentPath = pane.tabs[pane.activeTab].path;
  pane.tabs.push(makeTab(currentPath));
  pane.activeTab = pane.tabs.length - 1;
  navigate(paneIdx, currentPath);
}
function closeTab(paneIdx, tabIdx) {
  const pane = state.panes[paneIdx];
  if (pane.tabs.length <= 1) return;
  pane.tabs.splice(tabIdx, 1);
  pane.activeTab = Math.min(pane.activeTab, pane.tabs.length - 1);
  navigate(paneIdx, pane.tabs[pane.activeTab].path);
}
function setStatus(msg) { document.getElementById("status-left").textContent = msg; }
function render() {
  renderPlaces(); renderBreadcrumbs(); renderPanes();
  const tab = activeTabObj();
  document.getElementById("status-left").textContent = `${tab.entries.length} items`;
  document.getElementById("status-right").textContent = tab.path;
  document.getElementById("btn-hidden").classList.toggle("active", state.showHidden);
  document.getElementById("btn-split").classList.toggle("active", state.splitMode);
  document.getElementById("btn-preview").classList.toggle("active", state.previewOpen);
  document.getElementById("preview-drawer").classList.toggle("hidden", !state.previewOpen);
}
function togglePalette(open) {
  state.paletteOpen = open;
  document.getElementById("palette-backdrop").classList.toggle("hidden", !open);
  if (open) {
    const input = document.getElementById("palette-input");
    input.value = ""; state.paletteHits = []; state.paletteIndex = 0; renderPalette(); input.focus();
  }
}
function renderPalette() {
  const list = document.getElementById("palette-results");
  if (!state.paletteHits.length) { list.innerHTML = `<div class="empty-state">Type to search with Nucleo fuzzy matching</div>`; return; }
  list.innerHTML = state.paletteHits.map((h, i) => `
    <div class="hit-row ${i === state.paletteIndex ? "active" : ""}" data-hit="${i}">
      <span>${h.is_dir ? "📁" : "📄"} ${escapeHtml(h.name)}</span>
      <span class="hit-path">${escapeHtml(h.relative_path)}</span>
    </div>`).join("");
  list.querySelectorAll(".hit-row").forEach((el) => {
    el.addEventListener("click", () => openSearchHit(state.paletteHits[Number(el.dataset.hit)]));
  });
}
async function openSearchHit(hit) {
  if (!hit) return;
  togglePalette(false);
  if (hit.is_dir) { await navigate(state.activePane, hit.full_path); }
  else {
    const parent = hit.full_path.replace(/[\\/][^\\/]+$/, "") || "/";
    await navigate(state.activePane, parent);
    const tab = activeTabObj();
    const idx = tab.entries.findIndex((e) => e.path === hit.full_path);
    if (idx >= 0) { tab.selected = idx; render(); if (state.previewOpen) loadSelectedPreview(); }
  }
}
async function runFuzzySearch(query) {
  if (!query.trim()) { state.paletteHits = []; renderPalette(); return; }
  try {
    state.paletteHits = await invoke("search_files", { root: activeTabObj().path, query, includeHidden: state.showHidden, limit: 40 });
    state.paletteIndex = 0; renderPalette();
  } catch (err) { setStatus(`Search error: ${err}`); }
}

document.getElementById("btn-back").addEventListener("click", () => { const p = activeTabObj()?.parent; if (p) navigate(state.activePane, p); });
document.getElementById("btn-search").addEventListener("click", () => togglePalette(true));
document.getElementById("btn-hidden").addEventListener("click", () => { state.showHidden = !state.showHidden; navigate(state.activePane, activeTabObj().path); });
document.getElementById("btn-split").addEventListener("click", () => { state.splitMode = !state.splitMode; if (!state.splitMode) state.activePane = 0; render(); });
document.getElementById("btn-preview").addEventListener("click", () => { state.previewOpen = !state.previewOpen; render(); if (state.previewOpen) loadSelectedPreview(); });
document.getElementById("btn-new-folder").addEventListener("click", async () => {
  const name = prompt("New folder name:");
  if (!name) return;
  try { await invoke("make_folder", { parent: activeTabObj().path, name }); await navigate(state.activePane, activeTabObj().path); }
  catch (err) { setStatus(`Create folder failed: ${err}`); }
});
document.getElementById("palette-backdrop").addEventListener("click", (e) => { if (e.target.id === "palette-backdrop") togglePalette(false); });
document.getElementById("palette-input").addEventListener("input", (e) => {
  clearTimeout(state.searchTimer);
  const q = e.target.value;
  state.searchTimer = setTimeout(() => runFuzzySearch(q), 90);
});

window.addEventListener("keydown", (e) => {
  const mod = e.metaKey || e.ctrlKey;
  if (state.paletteOpen) {
    if (e.key === "Escape") { togglePalette(false); return; }
    if (e.key === "ArrowDown") { e.preventDefault(); state.paletteIndex = Math.min(state.paletteIndex + 1, Math.max(0, state.paletteHits.length - 1)); renderPalette(); return; }
    if (e.key === "ArrowUp") { e.preventDefault(); state.paletteIndex = Math.max(0, state.paletteIndex - 1); renderPalette(); return; }
    if (e.key === "Enter") { e.preventDefault(); openSearchHit(state.paletteHits[state.paletteIndex]); }
    return;
  }
  if (mod && e.key.toLowerCase() === "k") { e.preventDefault(); togglePalette(true); return; }
  if (mod && e.key.toLowerCase() === "t") { e.preventDefault(); addTab(); return; }
  if (mod && e.key.toLowerCase() === "w") { e.preventDefault(); closeTab(state.activePane, activePaneObj().activeTab); return; }
  if (mod && e.key.toLowerCase() === "\\") { e.preventDefault(); state.splitMode = !state.splitMode; if (!state.splitMode) state.activePane = 0; render(); return; }
  if (mod && e.key.toLowerCase() === ".") { e.preventDefault(); state.showHidden = !state.showHidden; navigate(state.activePane, activeTabObj().path); return; }
  const tab = activeTabObj();
  if (!tab) return;
  if (e.key === "ArrowDown" || e.key === "j") { e.preventDefault(); tab.selected = Math.min(tab.selected + 1, Math.max(0, tab.entries.length - 1)); render(); if (state.previewOpen) loadSelectedPreview(); }
  else if (e.key === "ArrowUp" || e.key === "k") { e.preventDefault(); tab.selected = Math.max(0, tab.selected - 1); render(); if (state.previewOpen) loadSelectedPreview(); }
  else if (e.key === "Enter") { e.preventDefault(); activateEntry(state.activePane, tab.entries[tab.selected]); }
  else if (e.key === "Backspace") { e.preventDefault(); if (tab.parent) navigate(state.activePane, tab.parent); }
  else if (e.key === " ") { e.preventDefault(); state.previewOpen = !state.previewOpen; render(); if (state.previewOpen) loadSelectedPreview(); }
  else if (e.key === "/") { e.preventDefault(); togglePalette(true); }
});

async function bootstrap() {
  state.places = await invoke("get_places");
  const startPath = state.places[0]?.path || "/";
  state.panes = [{ tabs: [makeTab(startPath)], activeTab: 0 }, { tabs: [makeTab(startPath)], activeTab: 0 }];
  await navigate(0, startPath);
  await navigate(1, startPath);
  await listen("fs-changed", (event) => {
    state.panes.forEach((pane, idx) => {
      const tab = pane.tabs[pane.activeTab];
      if (tab.path === event.payload) navigate(idx, tab.path);
    });
  });
}
bootstrap();
