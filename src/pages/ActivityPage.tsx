import {
  AppWindow,
  CheckCircle2,
  Clock,
  Filter,
  FolderOpen,
  History,
  Radio,
  Trash2,
  Zap,
} from "lucide-react";
import { useMemo, useState } from "react";
import { api, errorMessage } from "../lib/api";
import { formatDateTime, formatFullDateTime, relativeTime, truncate } from "../lib/format";
import type { ActivityEvent, ProfileMeta } from "../types";
import {
  Button,
  ConfirmDialog,
  PageHeader,
  ProfilePill,
  StatusDot,
  activityFilterGroup,
  activityVisual,
  useToast,
} from "../components/ui";

const FILTERS = [
  { key: "all", label: "全部记录" },
  { key: "switch", label: "自动切换" },
  { key: "rules", label: "规则与配置" },
  { key: "device", label: "设备连接" },
  { key: "errors", label: "异常" },
];

export function ActivityPage({
  activity,
  profileMeta,
  onRefreshAll,
}: {
  activity: ActivityEvent[];
  profileMeta: ProfileMeta[];
  onRefreshAll: () => Promise<void>;
}) {
  const { notify } = useToast();
  const [filter, setFilter] = useState("all");
  const [confirmClear, setConfirmClear] = useState(false);
  const [clearing, setClearing] = useState(false);

  const counts = useMemo(() => {
    const map: Record<string, number> = { all: activity.length };
    for (const event of activity) {
      const group = activityFilterGroup(event);
      map[group] = (map[group] ?? 0) + 1;
    }
    return map;
  }, [activity]);

  const filtered = useMemo(() => {
    if (filter === "all") return activity;
    return activity.filter((event) => activityFilterGroup(event) === filter);
  }, [activity, filter]);

  const clear = async () => {
    setClearing(true);
    try {
      await api.clearActivity();
      await onRefreshAll();
      notify("活动记录已清空");
      setConfirmClear(false);
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setClearing(false);
    }
  };

  const switchCount = activity.filter((event) => event.kind === "auto-switch" && event.source === "auto").length;
  const errorCount = counts.errors ?? 0;

  return (
    <div className="page page-activity">
      <PageHeader
        eyebrow="ACTIVITY"
        title="活动记录"
        subtitle="自动切换、规则修改、设备连接与配置写入都会留痕，便于核对每一次变化。"
        actions={
          <>
            <Button variant="secondary" icon={<FolderOpen size={16} />} onClick={() => void api.openDataDir()}>
              打开数据目录
            </Button>
            <Button variant="ghost" icon={<Trash2 size={16} />} onClick={() => setConfirmClear(true)} disabled={activity.length === 0}>
              清空记录
            </Button>
          </>
        }
      />

      <div className="activity-summary-grid">
        <div className="activity-summary panel">
          <span className="summary-icon tone-bg-mint"><History size={20} /></span>
          <div><small>累计记录</small><b>{activity.length}<i> 条</i></b></div>
          <span className="summary-caption">最近保留 200 条</span>
        </div>
        <div className="activity-summary panel">
          <span className="summary-icon tone-bg-blue"><Zap size={20} /></span>
          <div><small>自动切换</small><b>{switchCount}<i> 次</i></b></div>
          <span className="summary-caption">由规则引擎执行</span>
        </div>
        <div className={`activity-summary panel ${errorCount > 0 ? "has-error" : ""}`}>
          <span className={`summary-icon ${errorCount > 0 ? "tone-bg-red" : "tone-bg-teal"}`}>{errorCount > 0 ? <Radio size={20} /> : <CheckCircle2 size={20} />}</span>
          <div><small>需要关注</small><b>{errorCount}<i> 条</i></b></div>
          <span className="summary-caption">{errorCount > 0 ? "请检查设备连接与回读" : "暂无异常记录"}</span>
        </div>
      </div>

      <section className="activity-panel panel">
        <div className="activity-toolbar">
          <div className="activity-filter-label"><Filter size={15} /> <span>筛选记录</span></div>
          <div className="filter-chips">
            {FILTERS.map((item) => (
              <button
                key={item.key}
                type="button"
                className={`filter-chip ${filter === item.key ? "is-active" : ""}`}
                onClick={() => setFilter(item.key)}
              >
                {item.label}
                <span>{counts[item.key] ?? 0}</span>
              </button>
            ))}
          </div>
          <span className="activity-sync"><StatusDot tone="mint" pulse /> 实时同步</span>
        </div>

        {filtered.length === 0 ? (
          <div className="activity-empty">
            <span className="activity-empty-icon"><Clock size={30} /></span>
            <h3>{activity.length === 0 ? "还没有活动记录" : "此分类下暂无记录"}</h3>
            <p>{activity.length === 0 ? "应用自动切换、规则调整或保存设备配置后，事件会按时间顺序出现在这里。" : "尝试切换到“全部记录”，或执行一次自动切换后再查看。"}</p>
          </div>
        ) : (
          <div className="timeline">
            {filtered.map((event, index) => {
              const visual = activityVisual(event.kind);
              const Icon = visual.icon;
              const meta = event.profile ? profileMeta.find((item) => item.slot === event.profile) : null;
              const showDateDivider = index === 0 || formatDateTime(filtered[index - 1].timestamp).slice(0, 5) !== formatDateTime(event.timestamp).slice(0, 5);
              return (
                <div key={event.id} className="timeline-group">
                  {showDateDivider && <div className="timeline-date">{formatDateTime(event.timestamp).slice(0, 5)}</div>}
                  <div className={`timeline-row event-tone-${visual.tone}`}>
                    <div className="timeline-rail">
                      <span className={`timeline-icon tone-bg-${visual.tone}`}><Icon size={17} /></span>
                    </div>
                    <div className="timeline-card">
                      <div className="timeline-main">
                        <div className="timeline-title-row">
                          <h3>{event.title}</h3>
                          <span className={`source-tag source-${event.source}`}>
                            {event.source === "auto" ? "自动" : event.source === "manual" ? "手动" : "系统"}
                          </span>
                        </div>
                        <p title={event.detail}>{event.kind === "auto-switch" && event.detail.length > 100 ? truncate(event.detail, 100) : event.detail}</p>
                        {(event.process || meta) && (
                          <div className="timeline-tags">
                            {event.process && <span className="timeline-tag process-tag"><AppWindow size={12} /> {event.process}</span>}
                            {meta && <ProfilePill meta={meta} compact active />}
                          </div>
                        )}
                      </div>
                      <div className="timeline-time">
                        <time title={formatFullDateTime(event.timestamp)}>{formatDateTime(event.timestamp)}</time>
                        <span>{relativeTime(event.timestamp)}</span>
                      </div>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <ConfirmDialog
        open={confirmClear}
        title="清空活动记录"
        message="将清除全部历史动态（设备备份、应用规则与配置不受影响），确定继续吗？"
        confirmLabel="清空记录"
        danger
        busy={clearing}
        onClose={() => setConfirmClear(false)}
        onConfirm={() => void clear()}
      />
    </div>
  );
}
