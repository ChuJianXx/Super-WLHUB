import { AppWindow, Check, RefreshCw, Search, Sparkles } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorMessage } from "../lib/api";
import { truncate } from "../lib/format";
import type {
  DeviceInfo,
  ForegroundApp,
  LocalProfile,
  SceneRule,
  TargetSpec,
} from "../types";
import { parseTargetValue, targetValue, uid } from "../types";
import { Button, Modal, Switch, useToast } from "./ui";

const DEFAULT_SLOTS = [1, 2, 3, 4];

export function RuleDialog({
  open,
  scene,
  devices,
  localProfiles,
  defaultDeviceId,
  onClose,
  onSaved,
}: {
  open: boolean;
  scene: SceneRule | null;
  devices: DeviceInfo[];
  localProfiles: LocalProfile[];
  defaultDeviceId: string | null;
  onClose: () => void;
  onSaved: (scenes: SceneRule[]) => void;
}) {
  const { notify } = useToast();
  const [processName, setProcessName] = useState("");
  const [windowTitleContains, setWindowTitleContains] = useState("");
  const [enabled, setEnabled] = useState(true);
  const [note, setNote] = useState("");
  const [scope, setScope] = useState<"all" | "devices">("all");
  const [selectedDevices, setSelectedDevices] = useState<string[]>([]);
  const [defaultTarget, setDefaultTarget] = useState("keep");
  const [deviceTargets, setDeviceTargets] = useState<Record<string, string>>({});
  const [apps, setApps] = useState<ForegroundApp[]>([]);
  const [appsLoading, setAppsLoading] = useState(false);
  const [search, setSearch] = useState("");
  const [saving, setSaving] = useState(false);
  const savingRef = useRef(false);
  const processInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setProcessName(scene?.processName ?? "");
    setWindowTitleContains(scene?.windowTitleContains ?? "");
    setEnabled(scene?.enabled ?? true);
    setNote(scene?.note ?? "");
    setScope(scene?.scope === "devices" ? "devices" : "all");
    setSelectedDevices(
      scene?.scope === "devices"
        ? [...scene.deviceIds]
        : devices.map((d) => d.id),
    );
    setDefaultTarget(targetValue(scene?.targets.default));
    const nextTargets: Record<string, string> = {};
    for (const device of devices) {
      const raw = scene?.targets[`device:${device.id}`];
      nextTargets[device.id] = raw ? targetValue(raw) : "";
    }
    setDeviceTargets(nextTargets);
    setSearch("");
    savingRef.current = false;
    setSaving(false);
    const focusTimer = window.setTimeout(() => processInput.current?.focus(), 60);
    let cancelled = false;
    setAppsLoading(true);
    api
      .runningApps()
      .then((items) => {
        if (!cancelled) setApps(items);
      })
      .catch(() => {
        if (!cancelled) setApps([]);
      })
      .finally(() => {
        if (!cancelled) setAppsLoading(false);
      });
    return () => {
      cancelled = true;
      window.clearTimeout(focusTimer);
    };
    // Only reset the form when the dialog opens or switches to another scene.
    // `devices` is refreshed by the 520 ms live poll and must not wipe user input.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, scene?.id]);

  const filteredApps = useMemo(() => {
    const keyword = search.trim().toLowerCase();
    return apps
      .filter(
        (app) =>
          !keyword ||
          app.processName.toLowerCase().includes(keyword) ||
          app.windowTitle.toLowerCase().includes(keyword),
      )
      .slice(0, 8);
  }, [apps, search]);

  const defaultSpec = parseTargetValue(defaultTarget);
  const defaultLabel = defaultSpec.kind === "onboard" ? `配置 ${defaultSpec.slot}` : "保持原选择";
  const toggleDevice = (id: string, checked: boolean) => {
    setSelectedDevices((current) =>
      checked ? [...new Set([...current, id])] : current.filter((item) => item !== id),
    );
  };

  const save = async () => {
    if (savingRef.current) return;
    if (!processName.trim()) {
      notify("请填写可执行文件名，例如 game.exe", "error");
      processInput.current?.focus();
      return;
    }
    if (scope === "devices" && selectedDevices.length === 0) {
      notify("仅指定设备的场景至少勾选一台设备", "error");
      return;
    }
    const targets: Record<string, TargetSpec> = {
      ...(scene?.targets ?? {}),
      default: parseTargetValue(defaultTarget),
    };
    for (const device of devices) {
      const key = `device:${device.id}`;
      const value = deviceTargets[device.id] ?? "";
      if ((scope === "devices" && !selectedDevices.includes(device.id)) || !value) {
        delete targets[key];
      } else {
        targets[key] = parseTargetValue(value);
      }
    }
    const next: SceneRule = {
      id: scene?.id ?? uid("scene"),
      processName: processName.trim(),
      windowTitleContains: windowTitleContains.trim(),
      enabled,
      scope,
      deviceIds: scope === "devices" ? selectedDevices : [],
      targets,
      note: note.trim(),
      createdAt: scene?.createdAt ?? new Date().toISOString(),
    };
    savingRef.current = true;
    setSaving(true);
    try {
      const scenes = await api.upsertScene(next);
      onSaved(scenes);
      notify(scene ? "应用场景已更新" : "应用场景已创建", "success");
      onClose();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      savingRef.current = false;
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      closeDisabled={saving}
      title={scene ? "编辑应用场景" : "新增应用场景"}
      subtitle="仅在目标应用位于前台时临时切换配置；离开后自动恢复原选择。可为每台设备分别选择板载配置或本地软件配置。"
      size="xl"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button variant="primary" onClick={() => void save()} loading={saving} icon={<Check size={16} />}>
            {scene ? "保存场景" : "创建场景"}
          </Button>
        </>
      }
    >
      <div className="rule-form">
        <div className="rule-form-head">
          <label className="field grow">
            <span>可执行文件名</span>
            <div className="input-with-icon">
              <Search size={16} />
              <input
                ref={processInput}
                value={processName}
                onChange={(event) => setProcessName(event.target.value)}
                placeholder="例如 VALORANT-Win64-Shipping.exe"
                onKeyDown={(event) => {
                  if (event.key === "Enter") event.preventDefault();
                }}
              />
            </div>
          </label>
          <label className="switch-inline rule-enabled">
            <Switch checked={enabled} onChange={setEnabled} label="启用规则" />
            <span>{enabled ? "启用场景" : "暂时停用"}</span>
          </label>
        </div>

        <div className="app-picker">
          <div className="app-picker-head">
            <span>
              <Sparkles size={14} /> 正在运行的应用
            </span>
            <div className="app-picker-search">
              <Search size={13} />
              <input
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                placeholder="筛选进程或窗口标题"
              />
            </div>
          </div>
          {appsLoading ? (
            <div className="app-picker-empty">
              <RefreshCw size={14} className="spin" /> 正在枚举前台应用…
            </div>
          ) : filteredApps.length === 0 ? (
            <div className="app-picker-empty">暂无匹配应用，可直接手动填写进程名</div>
          ) : (
            <div className="app-picker-grid">
              {filteredApps.map((app) => (
                <button
                  key={`${app.processName}-${app.pid}`}
                  type="button"
                  className={`app-pick ${app.processName.toLowerCase() === processName.toLowerCase() ? "is-picked" : ""}`}
                  onClick={() => {
                    setProcessName(app.processName);
                    if (!windowTitleContains.trim() && app.windowTitle && !app.windowTitle.includes("演示")) {
                      setWindowTitleContains("");
                    }
                  }}
                >
                  <AppWindow size={14} />
                  <span className="app-pick-main">
                    <strong>{truncate(app.processName, 28)}</strong>
                    <small>{truncate(app.windowTitle || "无窗口标题", 30)}</small>
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>

        <div className="rule-form-grid">
          <label className="field">
            <span>窗口标题包含（可选）</span>
            <input
              value={windowTitleContains}
              onChange={(event) => setWindowTitleContains(event.target.value)}
              placeholder="同一程序按项目或窗口区分，不区分大小写"
            />
          </label>
          <label className="field">
            <span>备注（可选）</span>
            <input
              value={note}
              onChange={(event) => setNote(event.target.value)}
              placeholder="例如：修图时使用高精度配置"
              maxLength={240}
            />
          </label>
        </div>

        <div className="scene-scope-block">
          <div className="scene-section-title">
            <span>生效范围</span>
            <small>规则顺序即优先级；本场景为每台设备独立解析目标</small>
          </div>
          <div className="scene-scope-options">
            <button
              type="button"
              className={`scope-option ${scope === "all" ? "is-active" : ""}`}
              onClick={() => setScope("all")}
            >
              <strong>全部设备</strong>
              <small>对当前与以后接入的设备生效；新设备使用下方规则默认目标</small>
            </button>
            <button
              type="button"
              className={`scope-option ${scope === "devices" ? "is-active" : ""}`}
              onClick={() => {
                setScope("devices");
                if (selectedDevices.length === 0) setSelectedDevices(
                  defaultDeviceId ? [defaultDeviceId] : devices.slice(0, 1).map((d) => d.id),
                );
              }}
            >
              <strong>仅指定设备</strong>
              <small>只切换勾选的设备，其他设备保持原状或走它们自己的规则</small>
            </button>
          </div>
          {scope === "devices" && (
            <div className="scene-device-checks">
              {devices.map((device) => {
                const checked = selectedDevices.includes(device.id);
                return (
                  <label key={device.id} className={`scene-device-check ${checked ? "is-checked" : ""}`}>
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={(event) => toggleDevice(device.id, event.target.checked)}
                    />
                    <span>{device.displayName}</span>
                    <small>{device.modelNameEn}</small>
                  </label>
                );
              })}
            </div>
          )}
        </div>

        <div className="scene-target-block">
          <div className="scene-section-title">
            <span>每设备目标配置</span>
            <small>例如：幻切板载 2、影切板载 3、花•兽 X 应用本地“办公低延迟”</small>
          </div>
          <div className="scene-target-table">
            {devices.map((device) => {
              const visible = scope === "all" || selectedDevices.includes(device.id);
              const profiles = device.modelKey === "oyrein-pong-zero"
                ? []
                : localProfiles.filter((profile) => profile.deviceId === device.id);
              const value = deviceTargets[device.id] ?? "";
              return (
                <div key={device.id} className={`scene-target-row ${visible ? "" : "is-muted"}`}>
                  <div className="scene-target-device">
                    <span className="scene-device-dot" />
                    <span>
                      <strong>{device.displayName}</strong>
                      <small>
                        {device.modelNameEn} · {device.connectionLabel}
                        {!visible && scope === "devices" ? " · 不在本场景范围" : ""}
                      </small>
                    </span>
                  </div>
                  <div className="scene-target-select">
                    <select
                      value={value}
                      disabled={!visible}
                      aria-label={`${device.displayName} 的目标配置`}
                      onChange={(event) =>
                        setDeviceTargets((current) => ({ ...current, [device.id]: event.target.value }))
                      }
                    >
                      <option value="">跟随规则默认（{defaultLabel}）</option>
                      <option value="keep">保持原选择配置（不覆盖）</option>
                      {DEFAULT_SLOTS.slice(0, device.profileCount).map((slot) => (
                        <option key={slot} value={`onboard:${slot}`}>
                          板载配置 {slot}
                        </option>
                      ))}
                      {profiles.map((profile) => (
                        <option key={profile.id} value={`local:${profile.id}`}>
                          本地软件配置 · {profile.name}
                        </option>
                      ))}
                    </select>
                    {value.startsWith("local:") && (
                      <span className="target-local-badge">按需写入并回读</span>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
          <label className="field rule-default-target">
            <span>规则默认目标（设备未单独指定时）</span>
            <select value={defaultTarget} onChange={(event) => setDefaultTarget(event.target.value)}>
              <option value="keep">不切换（保持原选择配置）</option>
              {DEFAULT_SLOTS.slice(0, 3).map((slot) => (
                <option key={slot} value={`onboard:${slot}`}>
                  切换到板载配置 {slot}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>
    </Modal>
  );
}
