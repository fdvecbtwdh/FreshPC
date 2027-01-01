// FreshPC 占位页：真正的 UI 由后续 worker 实现。
// 这里只验证 Tauri 后端命令可用（list_apps / get_settings）。
import { invoke } from "@tauri-apps/api/core";
import "./styles.css";

const app = document.querySelector<HTMLDivElement>("#app")!;
app.innerHTML = `
  <main>
    <h1>FreshPC</h1>
    <p>UI 占位页（后端核心已就绪，见 docs/dev.md）。</p>
    <pre id="status">loading…</pre>
  </main>
`;

const status = document.querySelector<HTMLPreElement>("#status")!;

async function boot(): Promise<void> {
  try {
    const settings = await invoke<{ autoUpdateCatalog: boolean }>("get_settings");
    const catalog = await invoke<{ apps: { id: string; nameZh: string }[] }>("list_apps");
    status.textContent =
      `autoUpdateCatalog=${settings.autoUpdateCatalog}\n` +
      `apps=${catalog.apps.length}\n` +
      catalog.apps.map((a) => `- ${a.id}: ${a.nameZh}`).join("\n");
  } catch (err) {
    status.textContent = `error: ${String(err)}`;
  }
}

void boot();
