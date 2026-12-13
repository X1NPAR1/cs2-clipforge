import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { errorMessage } from "../../lib/ipc";

export type UpdateStatus =
  | { state: "checking"; message: string }
  | { state: "none"; message: string }
  | { state: "available"; message: string; version: string; notes: string | null; install: () => Promise<void> }
  | { state: "downloading"; message: string; progress: number }
  | { state: "error"; message: string };

/**
 * Checks GitHub Releases (latest.json, signature-verified by the Tauri updater).
 * `manual` controls whether "no update"/errors are surfaced.
 */
export async function checkForUpdates(onStatus: (s: UpdateStatus) => void, manual = false) {
  if (manual) onStatus({ state: "checking", message: "Checking for updates…" });
  try {
    const update = await check();
    if (!update) {
      if (manual) onStatus({ state: "none", message: `You're on the latest version (${__APP_VERSION__}).` });
      return;
    }
    onStatus({
      state: "available",
      message: `Version ${update.version} is available.`,
      version: update.version,
      notes: update.body ?? null,
      install: async () => {
        let total = 0;
        let got = 0;
        await update.downloadAndInstall((ev) => {
          if (ev.event === "Started") total = ev.data.contentLength ?? 0;
          if (ev.event === "Progress") {
            got += ev.data.chunkLength;
            onStatus({ state: "downloading", message: "Downloading update…", progress: total ? got / total : 0 });
          }
        });
        await relaunch();
      },
    });
  } catch (e) {
    if (manual) onStatus({ state: "error", message: `Update check failed: ${errorMessage(e)}` });
  }
}
