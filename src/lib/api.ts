import { mockInvoke } from "./mockBridge";
import type {
  AppRule,
  AppSettings,
  BackupInfo,
  BootstrapState,
  ExportResult,
  ForegroundApp,
  LiveState,
  LocalProfile,
  MacroSlot,
  MacroStep,
  ProfileMeta,
  ProfileSettings,
  ReceiverState,
  ReceiverImageInfo,
  ReceiverImagePreview,
  ReceiverImageApplyResult,
  ReceiverImageSelection,
  ReceiverImageExport,
  ReceiverImageWriteResult,
  SceneRule,
  TargetSpec,
} from "../types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime() {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauriRuntime()) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }
  return mockInvoke<T>(cmd, args ?? {});
}

export const api = {
  bootstrap: () => call<BootstrapState>("cmd_bootstrap"),
  liveState: () => call<LiveState>("cmd_live_state"),
  refreshDevice: () => call<LiveState>("cmd_refresh_device"),
  oyreinWindowVisible: (visible: boolean) => call<null>("cmd_oyrein_window_visible", { visible }),
  oyreinWindowVisibleState: () => call<boolean>("cmd_oyrein_window_visible_state"),
  setDemoMode: (enabled: boolean) => call<LiveState>("cmd_set_demo_mode", { enabled }),
  switchProfile: (profile: number, deviceId?: string | null) =>
    call<LiveState>("cmd_switch_profile", { profile, deviceId: deviceId ?? null }),
  applyProfile: (profile: ProfileSettings, deviceId?: string | null) =>
    call<LiveState>("cmd_apply_profile", { profile, deviceId: deviceId ?? null }),
  renameProfile: (profile: number, name: string, deviceId?: string | null) =>
    call<LiveState>("cmd_rename_profile", { profile, name, deviceId: deviceId ?? null }),
  resetProfile: (profile: number, deviceId?: string | null) =>
    call<LiveState>("cmd_reset_profile", { profile, deviceId: deviceId ?? null }),
  readMacros: (deviceId?: string | null) =>
    call<MacroSlot[]>("cmd_read_macros", { deviceId: deviceId ?? null }),
  writeMacro: (slot: number, name: string, steps: MacroStep[], deviceId?: string | null) =>
    call<MacroSlot[]>("cmd_write_macro", { slot, name, steps, deviceId: deviceId ?? null }),
  deleteMacro: (slot: number, deviceId?: string | null) =>
    call<MacroSlot[]>("cmd_delete_macro", { slot, deviceId: deviceId ?? null }),
  detectOfficialHub: () => call<string | null>("cmd_detect_official_hub"),
  launchOfficialHub: (path?: string | null) => call<string>("cmd_launch_official_hub", { path: path ?? null }),
  readReceiverState: (deviceId?: string | null) => call<ReceiverState>("cmd_read_receiver_state", { deviceId: deviceId ?? null }),
  setReceiverState: (kind: "lcd" | "parameter" | "mic", enabled: boolean, deviceId?: string | null) =>
    call<ReceiverState>("cmd_set_receiver_state", { deviceId: deviceId ?? null, kind, enabled }),
  readReceiverImages: (deviceId?: string | null) => call<ReceiverImageInfo[]>("cmd_read_receiver_images", { deviceId: deviceId ?? null }),
  readReceiverImagePreviews: (deviceId?: string | null) => call<ReceiverImagePreview[]>("cmd_read_receiver_image_previews", { deviceId: deviceId ?? null }),
  applyReceiverImageSet: (images: ReceiverImageSelection[], deviceId?: string | null) => call<ReceiverImageApplyResult>("cmd_apply_receiver_image_set", { deviceId: deviceId ?? null, images }),
  exportReceiverImages: (deviceId?: string | null) => call<ReceiverImageExport[]>("cmd_export_receiver_images", { deviceId: deviceId ?? null }),
  replaceReceiverMainImage: (png: number[], deviceId?: string | null) => call<ReceiverImageWriteResult>("cmd_replace_receiver_main_image", { deviceId: deviceId ?? null, png }),
  pairHuanReceiver: (deviceId?: string | null) => call<string>("cmd_pair_huan_receiver", { deviceId: deviceId ?? null }),
  restoreReceiverImagesFromLatestExport: (deviceId?: string | null) => call<string>("cmd_restore_receiver_images_from_latest_export", { deviceId: deviceId ?? null }),
  clearReceiverImageExpressions: (deviceId?: string | null) => call<string>("cmd_clear_receiver_image_expressions", { deviceId: deviceId ?? null }),
  selectDevice: (id: string) => call<LiveState>("cmd_select_device", { id }),
  upsertScene: (scene: SceneRule) => call<SceneRule[]>("cmd_upsert_scene", { scene }),
  deleteScene: (id: string) => call<SceneRule[]>("cmd_delete_scene", { id }),
  reorderScenes: (ids: string[]) => call<SceneRule[]>("cmd_reorder_scenes", { ids }),
  setDeviceFallback: (deviceId: string, target: TargetSpec) =>
    call<LiveState>("cmd_set_device_fallback", { deviceId, target }),
  setDeviceDefault: (deviceId: string, target: TargetSpec) =>
    call<LiveState>("cmd_set_device_default", { deviceId, target }),
  upsertLocalProfile: (profile: LocalProfile) =>
    call<LocalProfile>("cmd_upsert_local_profile", { profile }),
  deleteLocalProfile: (deviceId: string, id: string) =>
    call<void>("cmd_delete_local_profile", { deviceId, id }),
  updateSettings: (settings: AppSettings) => call<LiveState>("cmd_update_settings", { settings }),
  upsertRule: (rule: AppRule) => call<AppRule[]>("cmd_upsert_rule", { rule }),
  deleteRule: (id: string) => call<AppRule[]>("cmd_delete_rule", { id }),
  reorderRules: (ids: string[]) => call<AppRule[]>("cmd_reorder_rules", { ids }),
  updateProfileMeta: (profileMeta: ProfileMeta[]) =>
    call<ProfileMeta[]>("cmd_update_profile_meta", { profileMeta }),
  runningApps: () => call<ForegroundApp[]>("cmd_running_apps"),
  setDemoForeground: (processName: string | null, windowTitle?: string) =>
    call<LiveState>("cmd_set_demo_foreground", { processName, windowTitle: windowTitle ?? null }),
  listBackups: () => call<BackupInfo[]>("cmd_list_backups"),
  restoreBackup: (id: string) => call<LiveState>("cmd_restore_backup", { id }),
  exportConfig: () => call<ExportResult>("cmd_export_config"),
  importConfig: (json: string) => call<SceneRule[]>("cmd_import_config", { json }),
  clearActivity: () => call<void>("cmd_clear_activity"),
  openDataDir: () => call<void>("cmd_open_data_dir"),
  windowMinimize: () => call<void>("cmd_window_minimize"),
  windowToggleMaximize: () => call<void>("cmd_window_toggle_maximize"),
  windowClose: () => call<void>("cmd_window_close"),
  quit: () => call<void>("cmd_quit_app"),
};

export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string") return message;
  }
  return String(error);
}
