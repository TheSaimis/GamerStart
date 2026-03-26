import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

type DiskStat = {
  mount: string;
  totalBytes: number;
  usedBytes: number;
};

type Stats = {
  cpuShort: string;
  gpuShort: string;
  ramShort: string;
  storageShort: string;
  cpuPercent: number;
  ramUsedBytes: number;
  ramTotalBytes: number;
  gpuLoadPercent: number | null;
  bootUsedBytes: number;
  bootTotalBytes: number;
  disks: DiskStat[];
};

type AppSettings = {
  toggleHotkey: string;
  panelOpacity: number;
  clickThrough: boolean;
};

const DEFAULT_SETTINGS: AppSettings = {
  toggleHotkey: "ctrl+alt+g",
  panelOpacity: 0.92,
  clickThrough: false,
};

const POLL_MS = 2000;

function applyPanelOpacity(opacity: number) {
  const v = Math.min(1, Math.max(0.25, opacity));
  document.documentElement.style.setProperty("--panel-bg-alpha", String(v));
}

function updateOpacityReadout(opacity: number) {
  const el = document.querySelector<HTMLElement>("#opacity-readout");
  if (!el) return;
  const pct = Math.round(opacity * 100);
  el.textContent = `${pct}%`;
}

function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const u = ["KB", "MB", "GB", "TB"];
  let v = n;
  let i = -1;
  do {
    v /= 1024;
    i += 1;
  } while (v >= 1024 && i < u.length - 1);
  return `${v.toFixed(i === 0 ? 0 : 1)} ${u[i]}`;
}

function pct(part: number, total: number): string {
  if (total <= 0) return "0%";
  return `${Math.min(100, Math.round((part / total) * 100))}%`;
}

function render(stats: Stats) {
  const cpuLine = document.querySelector<HTMLElement>("#cpu-line");
  const gpuLine = document.querySelector<HTMLElement>("#gpu-line");
  const ramLine = document.querySelector<HTMLElement>("#ram-line");
  const diskLine = document.querySelector<HTMLElement>("#disk-line");

  if (cpuLine) {
    cpuLine.textContent = `${stats.cpuShort} · ${stats.cpuPercent.toFixed(0)}%`;
  }

  if (gpuLine) {
    const load =
      stats.gpuLoadPercent != null ? ` · ${stats.gpuLoadPercent.toFixed(0)}%` : "";
    gpuLine.textContent = `${stats.gpuShort}${load}`;
  }

  if (ramLine) {
    ramLine.textContent = `${stats.ramShort} · ${fmtBytes(stats.ramUsedBytes)} / ${fmtBytes(
      stats.ramTotalBytes,
    )} (${pct(stats.ramUsedBytes, stats.ramTotalBytes)})`;
  }

  if (diskLine) {
    const u = stats.bootTotalBytes > 0 ? stats.bootUsedBytes : sumUsed(stats.disks);
    const t = stats.bootTotalBytes > 0 ? stats.bootTotalBytes : sumTotal(stats.disks);
    if (t > 0) {
      diskLine.textContent = `${stats.storageShort} · ${fmtBytes(u)} / ${fmtBytes(t)} (${pct(
        u,
        t,
      )})`;
    } else {
      diskLine.textContent = stats.storageShort;
    }
  }
}

function sumUsed(disks: DiskStat[]): number {
  return disks.reduce((a, d) => a + d.usedBytes, 0);
}

function sumTotal(disks: DiskStat[]): number {
  return disks.reduce((a, d) => a + d.totalBytes, 0);
}

async function tick() {
  try {
    const stats = await invoke<Stats>("get_stats");
    render(stats);
  } catch {
    // ignore transient errors
  }
}

function setActiveTab(which: "stats" | "settings") {
  const tabs = document.querySelectorAll<HTMLButtonElement>(".tab");
  const statsPanel = document.querySelector<HTMLElement>('[data-tab-panel="stats"]');
  const settingsPanel = document.querySelector<HTMLElement>('[data-tab-panel="settings"]');

  tabs.forEach((btn) => {
    const isActive = btn.dataset.tab === which;
    btn.classList.toggle("tab-active", isActive);
    btn.setAttribute("aria-selected", isActive ? "true" : "false");
  });

  if (statsPanel) {
    statsPanel.hidden = which !== "stats";
  }
  if (settingsPanel) {
    settingsPanel.hidden = which !== "settings";
  }
}

async function loadAndBindSettings() {
  let s: AppSettings = { ...DEFAULT_SETTINGS };
  try {
    const loaded = await invoke<AppSettings>("get_settings");
    s = { ...DEFAULT_SETTINGS, ...loaded };
  } catch {
    // Non-Tauri / early load: keep defaults from HTML + DEFAULT_SETTINGS
  }

  applyPanelOpacity(s.panelOpacity);
  updateOpacityReadout(s.panelOpacity);

  const hotkeyEl = document.querySelector<HTMLInputElement>("#setting-hotkey");
  const opacityEl = document.querySelector<HTMLInputElement>("#setting-opacity");
  const clickEl = document.querySelector<HTMLInputElement>("#setting-click-through");

  if (hotkeyEl) hotkeyEl.value = s.toggleHotkey;
  if (opacityEl) opacityEl.value = String(s.panelOpacity);
  if (clickEl) clickEl.checked = s.clickThrough;

  const save = async (next: AppSettings) => {
    const prev = s;
    try {
      await invoke("save_settings", { s: next });
      s = next;
    } catch {
      if (hotkeyEl) hotkeyEl.value = prev.toggleHotkey;
      if (opacityEl) opacityEl.value = String(prev.panelOpacity);
      if (clickEl) clickEl.checked = prev.clickThrough;
      applyPanelOpacity(prev.panelOpacity);
      updateOpacityReadout(prev.panelOpacity);
    }
  };

  hotkeyEl?.addEventListener("change", async () => {
    const next: AppSettings = {
      ...s,
      toggleHotkey: hotkeyEl.value.trim(),
    };
    await save(next);
  });

  opacityEl?.addEventListener("input", () => {
    const v = parseFloat(opacityEl.value);
    if (!Number.isFinite(v)) return;
    applyPanelOpacity(v);
    updateOpacityReadout(v);
  });

  opacityEl?.addEventListener("change", async () => {
    const v = parseFloat(opacityEl.value);
    if (!Number.isFinite(v)) return;
    const next: AppSettings = { ...s, panelOpacity: v };
    await save(next);
  });

  clickEl?.addEventListener("change", async () => {
    const next: AppSettings = { ...s, clickThrough: clickEl.checked };
    await save(next);
  });
}

window.addEventListener("DOMContentLoaded", () => {
  void tick();
  window.setInterval(() => void tick(), POLL_MS);

  void loadAndBindSettings();

  /* Sync tab visibility (some WebViews need JS + CSS so Settings never paints over Stats). */
  setActiveTab("stats");

  document.querySelectorAll<HTMLButtonElement>(".tab").forEach((btn) => {
    btn.addEventListener("click", () => {
      const t = btn.dataset.tab;
      if (t === "stats" || t === "settings") setActiveTab(t);
    });
  });

  const dragArea = document.querySelector<HTMLElement>("#drag-area");
  dragArea?.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    const t = e.target as HTMLElement | null;
    if (t?.closest("button, a, input, select, textarea, label")) return;
    void getCurrentWebviewWindow().startDragging();
  });
});
