import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Config, PortInfo, Reading, StatusSnapshot } from "./types";

export const api = {
  listSerialPorts: () => invoke<PortInfo[]>("list_serial_ports"),
  getConfig: () => invoke<Config>("get_config"),
  setConfig: (config: Config) => invoke<void>("set_config", { config }),
  getStatus: () => invoke<StatusSnapshot>("get_status"),
  startPipeline: () => invoke<void>("start_pipeline"),
  stopPipeline: () => invoke<void>("stop_pipeline"),
  testSupabase: (url: string, key: string) =>
    invoke<void>("test_supabase", { url, key }),
};

export function onReading(cb: (r: Reading | null) => void): Promise<UnlistenFn> {
  return listen<Reading | null>("reading", (e) => cb(e.payload));
}

export function onStatus(cb: (s: StatusSnapshot) => void): Promise<UnlistenFn> {
  return listen<StatusSnapshot>("status", (e) => cb(e.payload));
}

export function onLog(cb: (line: string) => void): Promise<UnlistenFn> {
  return listen<string>("log", (e) => cb(e.payload));
}
