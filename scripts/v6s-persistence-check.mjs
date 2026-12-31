import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createV6sHydrationController, v6sOverviewMatchesDevice } from "../src/lib/v6sPersistence.ts";

const repoRoot = path.resolve(import.meta.dirname, "..");

function makeOverview(role, activeProfileIndex = 0) {
  return {
    role,
    snapshot: { activeProfileIndex },
  };
}

async function runBehavioralTests() {
  // 1. Cache-first hydration triggers 0 HID reads when trusted cache matches deviceId.
  let cachedOverview = makeOverview("wiredMouse", 0);
  let hardwareCalls = 0;
  let cacheCalls = 0;
  const controller = createV6sHydrationController({
    readCached: async (deviceId) => {
      cacheCalls += 1;
      return v6sOverviewMatchesDevice(cachedOverview, deviceId) ? cachedOverview : null;
    },
    readHardware: async () => {
      hardwareCalls += 1;
      await new Promise((r) => setTimeout(r, 20));
      return cachedOverview;
    },
  });

  const first = await controller.hydrate("scyrox-v6s-wired");
  assert.equal(first.source, "cache");
  assert.equal(hardwareCalls, 0, "cache hit must perform 0 HID reads");
  assert.equal(cacheCalls, 1);

  // 2. Role mismatch rejects wired cache when receiver channel is active, triggering 1 read.
  const mismatch = await controller.hydrate("scyrox-v6s-receiver");
  assert.equal(mismatch.source, "hardware");
  assert.equal(hardwareCalls, 1, "role mismatch must force 1 HID read");

  // 3. Single-flight deduplication collapses concurrent forceRefresh / cold hydrations into 1 HID read.
  cachedOverview = null;
  let concurrentHardwareCalls = 0;
  const coldController = createV6sHydrationController({
    readCached: async () => null,
    readHardware: async () => {
      concurrentHardwareCalls += 1;
      await new Promise((r) => setTimeout(r, 30));
      return makeOverview("wiredMouse", 2);
    },
  });
  const [a, b, c] = await Promise.all([
    coldController.hydrate("scyrox-v6s-wired"),
    coldController.hydrate("scyrox-v6s-wired"),
    coldController.forceRefresh(),
  ]);
  assert.equal(concurrentHardwareCalls, 1, "concurrent cold reads must single-flight to 1 HID read");
  assert.equal(a.overview?.snapshot.activeProfileIndex, 2);
  assert.equal(b.overview?.snapshot.activeProfileIndex, 2);
  assert.equal(c?.snapshot.activeProfileIndex, 2);

  // 4. Profile switch reuses updated backend cache with 0 extra HID reads.
  let postSwitchHardwareCalls = 0;
  const switchController = createV6sHydrationController({
    readCached: async () => makeOverview("wiredMouse", 3),
    readHardware: async () => {
      postSwitchHardwareCalls += 1;
      return makeOverview("wiredMouse", 3);
    },
  });
  const synced = await switchController.syncAfterProfileSwitch("scyrox-v6s-wired", 4);
  assert.equal(synced?.snapshot.activeProfileIndex, 3);
  assert.equal(postSwitchHardwareCalls, 0, "profile switch must reuse updated cache without extra HID read");

  // 5. Failed write with restoredOnFailure=true and no overview requests refresh instead of caching bogus target.
  assert.equal(
    switchController.shouldRefreshAfterWriteOutcome({
      success: false,
      restoredOnFailure: true,
      overview: null,
    }),
    true,
  );
  assert.equal(
    switchController.shouldRefreshAfterWriteOutcome({
      success: false,
      restoredOnFailure: false,
      overview: null,
    }),
    false,
  );
}

function runSourceGuardChecks() {
  const appSrc = fs.readFileSync(path.join(repoRoot, "src/App.tsx"), "utf8");
  const v6sSrc = fs.readFileSync(path.join(repoRoot, "src/components/V6sProviderPage.tsx"), "utf8");
  const libSrc = fs.readFileSync(path.join(repoRoot, "src-tauri/src/lib.rs"), "utf8");

  assert.ok(appSrc.includes("const RetainedV6sProviderPage = memo("), "App.tsx must retain V6sProviderPage");
  assert.ok(appSrc.includes("aria-hidden={!active}"), "RetainedV6sProviderPage must toggle aria-hidden");
  assert.ok(!v6sSrc.includes("void refresh(); }, [mode]"), "V6sProviderPage must NOT refresh on mode switch");
  assert.ok(v6sSrc.includes("cmd_cached_scyrox_v6s"), "V6sProviderPage must hydrate from cmd_cached_scyrox_v6s");
  assert.match(v6sSrc, /if\s*\(!active\)\s*\{\s*stopRecording\(\);/, "V6sProviderPage must stop recording when hidden");
  assert.match(appSrc, /\(previous,\s*next\)\s*=>\s*previous\.active\s*===\s*next\.active\s*&&\s*!next\.active/, "RetainedV6sProviderPage memo comparator must allow active true->false transition");
  assert.ok(v6sSrc.includes("未检测到赛洛斯 V6S"), "manual refresh must surface disconnect instead of silently keeping stale overview");
  assert.ok(libSrc.includes("fn cmd_cached_scyrox_v6s("), "Tauri backend must expose cmd_cached_scyrox_v6s");

  const writeMatches = libSrc.match(/service\.run_scyrox_write\(/g) ?? [];
  assert.equal(writeMatches.length, 10, `expected all 10 Tauri V6S write commands to serialize and sync cache via service.run_scyrox_write, found ${writeMatches.length}`);
}

await runBehavioralTests();
runSourceGuardChecks();

// Deep-hunt hardening source guards
const appSource = fs.readFileSync(path.join(repoRoot, "src/App.tsx"), "utf8");
assert.match(appSource, /switchSeq !== deviceSwitchSeqRef\.current/, "App poll must guard against deviceSwitchSeqRef");
assert.match(appSource, /<ProfilesPage\s+key=\{live\.selectedDeviceId/, "ProfilesPage must key by selectedDeviceId");

const ruleDialogSource = fs.readFileSync(path.join(repoRoot, "src/components/RuleDialog.tsx"), "utf8");
assert.match(ruleDialogSource, /\.\.\.\(scene\?\.targets \?\? \{\}\)/, "RuleDialog must preserve offline device & model targets");

const uiSource = fs.readFileSync(path.join(repoRoot, "src/components/ui.tsx"), "utf8");
assert.match(uiSource, /closeDisabled\?: boolean/, "Modal must support closeDisabled");
assert.match(uiSource, /closeDisabled=\{busy\}/, "ConfirmDialog must pass closeDisabled={busy}");

const serviceSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/service.rs"), "utf8");
assert.match(
  serviceSource,
  /(?:struct V6sAutoShared\b|type V6sAutoShared\s*=\s*ExternalShared\s*;)/,
  "service.rs must coordinate V6S manual/auto switch via V6sAutoShared (shared engine alias is allowed)",
);
assert.match(serviceSource, /wait_timeout\(guard, remaining\)/, "ScyroxSingleFlightSlot::wait must bound wait time");

const storeSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/store.rs"), "utf8");
assert.match(storeSource, /file\.sync_all\(\)/, "atomic_write_json must call sync_all");
assert.match(storeSource, /ErrorKind::InvalidData/, "Store::open must not wipe hub.json on transient IO errors");

const scyroxSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/scyrox.rs"), "utf8");
assert.match(scyroxSource, /len >= 36 && frame\[39\] <= 1/, "decode_snapshot_stream must bounds-check len >= 36 for ripple_control");


// Round-3 self-audit source guards
const macroEditorSource = fs.readFileSync(path.join(repoRoot, "src/components/MacroEditor.tsx"), "utf8");
assert.match(macroEditorSource, /loadSeqRef\.current/, "MacroEditor must guard async load with loadSeqRef");
assert.match(macroEditorSource, /appendRecordedStep\(\{ kind: "mouseDown"/, "MacroEditor must only track held mouse button when mouseDown appended");

const tauriLibSource = fs.readFileSync(path.join(repoRoot, "src-tauri/src/lib.rs"), "utf8");
assert.match(tauriLibSource, /fn cmd_import_config\([\s\S]*?sync_tray_auto_switch/, "cmd_import_config must sync tray auto_switch state");

const foregroundSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/foreground.rs"), "utf8");
assert.match(foregroundSource, /\.min\(buffer\.len\(\)\)/, "foreground.rs must clamp Win32 UTF-16 slice lengths");

const settingsPageSource = fs.readFileSync(path.join(repoRoot, "src/pages/SettingsPage.tsx"), "utf8");
assert.match(settingsPageSource, /file\.size > 5 \* 1024 \* 1024/, "SettingsPage must guard oversized import files");

// Round-4 deep-dive source guards
const deviceSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/device.rs"), "utf8");
assert.match(deviceSource, /optional_read_sized\(1, 0x97, &\[id\], 6\)/, "device.rs must request 6 bytes for special_dpi_active");
assert.match(deviceSource, /if size > 2040 \{/, "device.rs read_macro_raw must cap firmware-reported size");
assert.match(deviceSource, /current\.dpi_stages\.len\(\) < active/, "device.rs write_profile_diff_core must bounds-check dpi_stages slice");

const modelsSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/models.rs"), "utf8");
assert.match(modelsSource, /LOD_PROTOCOL_VALUES/, "models.rs must accept all protocol LOD steps including HUAN M");
assert.match(modelsSource, /self\.model_key = model\.key\.clone\(\)/, "DeviceRecord::validate must canonicalize model_key");

const catalogSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/catalog.rs"), "utf8");
assert.match(catalogSource, /"receiver" \| "demo" => &self\.capabilities\.polling_rates_wireless/, "catalog.rs polling_rates_for must fail-closed to wired");

const macroRecorderSource = fs.readFileSync(path.join(repoRoot, "src/lib/macroRecorder.ts"), "utf8");
assert.match(macroRecorderSource, /0x68 \+ index/, "macroRecorder.ts must map F13..F24 to HID 0x68..0x73");

const profileMetaSource = fs.readFileSync(path.join(repoRoot, "src/components/ProfileMetaDialog.tsx"), "utf8");
assert.match(profileMetaSource, /wasOpenRef/, "ProfileMetaDialog must only hydrate on open transition");
assert.match(profileMetaSource, /closeDisabled=\{saving\}/, "ProfileMetaDialog must prevent close while saving");

const curveDialogSource = fs.readFileSync(path.join(repoRoot, "src/components/BeastXv2CurveDialog.tsx"), "utf8");
assert.match(curveDialogSource, /wasOpenRef/, "BeastXv2CurveDialog must only hydrate on open transition");

const autoPageSource = fs.readFileSync(path.join(repoRoot, "src/pages/AutoPage.tsx"), "utf8");
assert.match(autoPageSource, /savingLocalRef\.current/, "AutoPage must synchronously guard saveCurrentAsLocal re-entry");
assert.match(autoPageSource, /const sceneMutating = sceneBusy \|\| reordering \|\| deleting/, "AutoPage must mutually exclude scene mutations");

// Round-5 deep-dive source guards (Wave 1 + Wave 2)
assert.match(serviceSource, /const RECEIVER_IMAGE_WRITES_ENABLED: bool = false;/, "RECEIVER_IMAGE_WRITES_ENABLED hard redline must remain false");
assert.match(serviceSource, /hid_interactive_count: Mutex<usize>/, "InteractiveHidGuard must use nested refcount instead of bare AtomicBool");
assert.match(serviceSource, /scyrox_io_lock: Mutex<\(\)>/, "HubService must serialize Scyrox V6S HID I/O with scyrox_io_lock");
assert.match(serviceSource, /fn run_scyrox_write/, "HubService must expose serialized run_scyrox_write");
assert.match(serviceSource, /let Ok\(_io_guard\) = service\.scyrox_io_lock\.try_lock\(\)/, "drive_v6s_auto_switch must acquire scyrox_io_lock via try_lock");
assert.match(serviceSource, /if cfg!\(debug_assertions\)/, "import_config_json must block demo_mode escalation in release builds");

const providersSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/providers.rs"), "utf8");
assert.match(providersSource, /pub fn provider_for_device_id\(id: &str\) -> Option<&'static dyn DeviceProvider>/, "provider_for_device_id must return Option instead of panicking");

const protocolSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/protocol.rs"), "utf8");
assert.match(protocolSource, /raw\[0\] == 0 && is_status\(raw\[1\]\)/, "protocol.rs must require leading zero before offset-1 status");

const v2ScreenSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/beast_x_v2_screen.rs"), "utf8");
assert.match(v2ScreenSource, /let frame = &raw\[offset\.\.offset \+ REPORT_LEN\];/, "beast_x_v2_screen.rs must bound frame slice to REPORT_LEN");

const receiverProtoSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/receiver_protocol.rs"), "utf8");
assert.match(receiverProtoSource, /if status == Some\(STATUS_NOT_READY\) \{\s*busy_resends \+= 1;\s*total_resends \+= 1;/, "receiver_protocol.rs must account for A3 alternation in total_resends");

const receiverImgSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/receiver_image.rs"), "utf8");
assert.match(receiverImgSource, /png::ColorType::GrayscaleAlpha => 2/, "receiver_image.rs must decode GrayscaleAlpha PNGs");

const autostartSource = fs.readFileSync(path.join(repoRoot, "crates/huan-core/src/autostart.rs"), "utf8");
assert.match(autostartSource, /create_subkey\(RUN_KEY\)/, "autostart.rs must create Run subkey if absent");
assert.match(autostartSource, /strip_prefix\(r"\\\\\?\\"\)/, "autostart.rs must strip extended-length path prefix");

assert.match(tauriLibSource, /async fn cmd_restore_backup[\s\S]*?spawn_blocking/, "cmd_restore_backup must run in spawn_blocking");
assert.match(tauriLibSource, /service\.run_scyrox_write/, "Scyrox write commands must serialize through service.run_scyrox_write");
assert.match(tauriLibSource, /if let RunEvent::Exit = event/, "lib.rs must run single shutdown in RunEvent::Exit");

const devicePageSource = fs.readFileSync(path.join(repoRoot, "src/pages/DevicePage.tsx"), "utf8");
assert.doesNotMatch(devicePageSource, /lodMm === 0\.7 \? 1 : 0/, "DevicePage must not round HUAN M LOD values to integer mm");
assert.match(devicePageSource, /api\.switchProfile\(profile, selectedInfo\?\.id\)/, "DevicePage switchProfile must pass selectedInfo?.id");
assert.match(devicePageSource, /switchingRef\.current/, "DevicePage must guard switchProfile with synchronous ref lock");

const activityPageSource = fs.readFileSync(path.join(repoRoot, "src/pages/ActivityPage.tsx"), "utf8");
assert.match(activityPageSource, /clearingRef\.current/, "ActivityPage must guard clear with synchronous ref lock");
assert.match(activityPageSource, /timestamp\.slice\(0, 10\)/, "ActivityPage date grouping must include year");

const buttonMapperSource = fs.readFileSync(path.join(repoRoot, "src/components/ButtonMapper.tsx"), "utf8");
assert.match(buttonMapperSource, /action\.modifiers < 0 \|\| action\.modifiers > 15/, "ButtonMapper must validate keyboard modifiers 0..=15");

const mockBridgeSource = fs.readFileSync(path.join(repoRoot, "src/lib/mockBridge.ts"), "utf8");
assert.match(mockBridgeSource, /case "cmd_quit_app":/, "mockBridge must align cmd_quit_app with api.ts");
assert.match(mockBridgeSource, /case "cmd_write_scyrox_v6s":/, "mockBridge must handle Scyrox V6S commands");
assert.match(mockBridgeSource, /dev\.autoOrigin = null;/, "mockBridge cmd_restore_backup must clear dev.autoOrigin");
assert.match(mockBridgeSource, /URL\.revokeObjectURL/, "mockBridge must revoke replaced receiver blob URLs");

console.log("PASS v6s-persistence-check: all behavioral and source-guard assertions passed.");
