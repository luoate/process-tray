import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ask, message } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  ChevronDown,
  ChevronRight,
  Copy,
  Edit3,
  FileText,
  FolderOpen,
  Play,
  Plus,
  RotateCw,
  Search,
  Settings,
  ShieldCheck,
  Square,
  Terminal,
  Trash2,
} from "lucide-react";
import { renderAnsiText } from "./ansi";
import { ServiceModal } from "./components/ServiceModal";
import { SettingsModal } from "./components/SettingsModal";
import type {
  AppConfig,
  AppInfo,
  AppSettings,
  EncodingMode,
  LogAppendPayload,
  LogEntry,
  ServiceConfig,
  ServiceMetrics,
  ServiceRuntimeState,
  ServiceSnapshot,
} from "./types";

function formatUptime(startedAt: string | null, nowMs: number): string {
  if (!startedAt) return "";
  const start = Date.parse(startedAt);
  if (Number.isNaN(start)) return "";
  const diff = Math.max(0, Math.floor((nowMs - start) / 1000));
  const h = Math.floor(diff / 3600);
  const m = Math.floor((diff % 3600) / 60);
  const s = diff % 60;
  return [h, m, s].map((v) => String(v).padStart(2, "0")).join(":");
}

function statusLabel(rt: ServiceRuntimeState): string {
  switch (rt.status) {
    case "running":
      return "运行中";
    case "starting":
      return "启动中";
    case "crashed":
      return `异常(${rt.exitCode ?? -1})`;
    default:
      return "已停止";
  }
}

const ERROR_PATTERN =
  /\b(error|fatal|panic|exception|traceback|critical|failed)\b|\[error\]|\[err\]/i;

function classifyLogLine(entry: LogEntry): {
  tag: string;
  cls: string;
  isError: boolean;
} {
  if (entry.stream === "system") {
    return { tag: "SYS", cls: "system", isError: false };
  }
  if (entry.stream === "stderr") {
    if (ERROR_PATTERN.test(entry.text)) {
      return { tag: "ERR", cls: "error", isError: true };
    }
    return { tag: "LOG", cls: "stderr-info", isError: false };
  }
  if (ERROR_PATTERN.test(entry.text)) {
    return { tag: "ERR", cls: "error", isError: true };
  }
  return { tag: "OUT", cls: "stdout", isError: false };
}

export const App: React.FC = () => {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [services, setServices] = useState<ServiceSnapshot[]>([]);
  const [metricsById, setMetricsById] = useState<Record<string, ServiceMetrics>>({});
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [serviceQuery, setServiceQuery] = useState("");
  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});
  const [logsByService, setLogsByService] = useState<Record<string, LogEntry[]>>({});
  const [logFilter, setLogFilter] = useState("");
  const [onlyErrors, setOnlyErrors] = useState(false);
  const [autoScroll, setAutoScroll] = useState(true);
  const [nowMs, setNowMs] = useState(Date.now());
  const [isDragOver, setIsDragOver] = useState(false);
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [dragTargetId, setDragTargetId] = useState<string | null>(null);

  const [serviceModalOpen, setServiceModalOpen] = useState(false);
  const [editingService, setEditingService] = useState<ServiceConfig | null>(null);
  const [droppedPath, setDroppedPath] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);

  const logContainerRef = useRef<HTMLDivElement | null>(null);
  const maxLogRef = useRef<number>(5000);

  const loadAll = useCallback(async () => {
    const [cfg, list, info] = await Promise.all([
      invoke<AppConfig>("get_config"),
      invoke<ServiceSnapshot[]>("list_services"),
      invoke<AppInfo>("get_app_info"),
    ]);
    setConfig(cfg);
    setAppInfo(info);
    maxLogRef.current = cfg.settings.maxLogLinesInMemory || 5000;
    setServices(list);
    setSelectedId((prev) => {
      if (prev && list.some((s) => s.config.id === prev)) return prev;
      return list[0]?.config.id ?? null;
    });
  }, []);

  const loadLogsFor = useCallback(async (serviceId: string) => {
    const entries = await invoke<LogEntry[]>("get_service_logs", { serviceId });
    setLogsByService((prev) => ({ ...prev, [serviceId]: entries }));
  }, []);

  useEffect(() => {
    loadAll();
  }, [loadAll]);

  useEffect(() => {
    if (selectedId) {
      loadLogsFor(selectedId);
    }
  }, [selectedId, loadLogsFor]);

  useEffect(() => {
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const unsubs: Array<() => void> = [];

    listen<ServiceRuntimeState>("service:state", (e) => {
      const next = e.payload;
      setServices((prev) =>
        prev.map((item) =>
          item.config.id === next.serviceId ? { ...item, runtime: next } : item
        )
      );
      if (next.status === "stopped" || next.status === "crashed") {
        setMetricsById((prev) => {
          const copy = { ...prev };
          delete copy[next.serviceId];
          return copy;
        });
      }
    }).then((u) => unsubs.push(u));

    listen<ServiceMetrics[]>("service:metrics", (e) => {
      const map: Record<string, ServiceMetrics> = {};
      for (const m of e.payload) {
        map[m.serviceId] = m;
      }
      setMetricsById(map);
    }).then((u) => unsubs.push(u));

    listen<LogAppendPayload>("log:append", (e) => {
      const { serviceId, entries } = e.payload;
      setLogsByService((prev) => {
        const cur = prev[serviceId] || [];
        const merged = cur.concat(entries);
        const cap = maxLogRef.current;
        return {
          ...prev,
          [serviceId]: merged.length > cap ? merged.slice(merged.length - cap) : merged,
        };
      });
    }).then((u) => unsubs.push(u));

    listen("services:updated", () => loadAll()).then((u) => unsubs.push(u));
    listen("config:updated", () => loadAll()).then((u) => unsubs.push(u));
    listen<string>("tray:select-service", (e) => {
      setSelectedId(e.payload);
    }).then((u) => unsubs.push(u));

    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "enter" || event.payload.type === "over") {
          setIsDragOver(true);
        } else if (event.payload.type === "leave") {
          setIsDragOver(false);
        } else if (event.payload.type === "drop") {
          setIsDragOver(false);
          const first = event.payload.paths?.[0];
          if (first) {
            setEditingService(null);
            setDroppedPath(first);
            setServiceModalOpen(true);
          }
        }
      })
      .then((u) => unsubs.push(u));

    return () => {
      unsubs.forEach((u) => u());
    };
  }, [loadAll]);

  const selectedSnapshot = useMemo(
    () => services.find((s) => s.config.id === selectedId) ?? null,
    [services, selectedId]
  );

  const selectedMetrics = selectedSnapshot
    ? metricsById[selectedSnapshot.config.id] ?? null
    : null;

  const existingGroups = useMemo(() => {
    const set = new Set<string>();
    for (const s of services) {
      if (s.config.group.trim()) set.add(s.config.group.trim());
    }
    return Array.from(set);
  }, [services]);

  const filteredServices = useMemo(() => {
    const q = serviceQuery.trim().toLowerCase();
    if (!q) return services;
    return services.filter(
      (s) =>
        s.config.name.toLowerCase().includes(q) ||
        s.config.program.toLowerCase().includes(q) ||
        s.config.group.toLowerCase().includes(q)
    );
  }, [services, serviceQuery]);

  const groupedServices = useMemo(() => {
    const hasNamedGroups = filteredServices.some((s) => s.config.group.trim() !== "");
    if (!hasNamedGroups) {
      return [{ groupKey: "", label: "", items: filteredServices }];
    }
    const order: string[] = [];
    const map = new Map<string, ServiceSnapshot[]>();
    for (const item of filteredServices) {
      const key = item.config.group.trim();
      if (!map.has(key)) {
        map.set(key, []);
        order.push(key);
      }
      map.get(key)!.push(item);
    }
    return order.map((k) => ({
      groupKey: k,
      label: k || "未分组",
      items: map.get(k)!,
    }));
  }, [filteredServices]);

  const currentLogs = useMemo(() => {
    if (!selectedId) return [];
    const list = logsByService[selectedId] || [];
    const q = logFilter.trim().toLowerCase();
    return list.filter((entry) => {
      if (onlyErrors) {
        const info = classifyLogLine(entry);
        if (!info.isError && entry.stream !== "system") return false;
      }
      if (q && !entry.text.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [selectedId, logsByService, logFilter, onlyErrors]);

  useEffect(() => {
    if (autoScroll && logContainerRef.current) {
      logContainerRef.current.scrollTop = logContainerRef.current.scrollHeight;
    }
  }, [currentLogs, autoScroll, selectedId]);

  const handleLogScroll = () => {
    const el = logContainerRef.current;
    if (!el) return;
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 28;
    if (atBottom !== autoScroll) {
      setAutoScroll(atBottom);
    }
  };

  const runningCount = useMemo(
    () =>
      services.filter(
        (s) => s.runtime.status === "running" || s.runtime.status === "starting"
      ).length,
    [services]
  );

  const handleSaveService = async (svc: ServiceConfig) => {
    const saved = await invoke<ServiceConfig>("save_service", { service: svc });
    await loadAll();
    setSelectedId(saved.id);
  };

  const handleDeleteService = async (svc: ServiceConfig) => {
    const confirmed = await ask(`确定删除服务「${svc.name}」吗？（若正在运行会先停止）`, {
      title: "删除服务",
      kind: "warning",
    });
    if (!confirmed) return;
    await invoke("delete_service", { serviceId: svc.id });
    await loadAll();
  };

  const handleReorderDrop = async (targetId: string) => {
    if (!draggingId || draggingId === targetId) {
      setDraggingId(null);
      setDragTargetId(null);
      return;
    }
    const ids = services.map((s) => s.config.id);
    const fromIdx = ids.indexOf(draggingId);
    const toIdx = ids.indexOf(targetId);
    if (fromIdx === -1 || toIdx === -1) return;

    const nextIds = [...ids];
    const [moved] = nextIds.splice(fromIdx, 1);
    nextIds.splice(toIdx, 0, moved);

    setDraggingId(null);
    setDragTargetId(null);
    await invoke("reorder_services", { orderedIds: nextIds });
    await loadAll();
  };

  const handleStart = (id: string) => invoke("start_service", { serviceId: id });
  const handleStop = (id: string) => invoke("stop_service", { serviceId: id });
  const handleRestart = (id: string) => invoke("restart_service", { serviceId: id });
  const handleStartAll = () => invoke("start_all_services");
  const handleStopAll = () => invoke("stop_all_services");
  const handleStartGroup = (groupName: string) =>
    invoke("start_group_services", { groupName });
  const handleStopGroup = (groupName: string) =>
    invoke("stop_group_services", { groupName });

  const handleClearLogs = async () => {
    if (!selectedId) return;
    await invoke("clear_service_logs", { serviceId: selectedId });
    setLogsByService((prev) => ({ ...prev, [selectedId]: [] }));
  };

  const handleCopyLogs = async () => {
    const text = currentLogs
      .map((l) => `${l.timestamp} [${l.stream.toUpperCase()}] ${l.text}`)
      .join("\n");
    if (text) {
      await navigator.clipboard.writeText(text);
    }
  };

  const handleOpenWorkingDir = async (svc: ServiceConfig) => {
    const target =
      svc.workingDir.trim() ||
      svc.program.slice(0, Math.max(svc.program.lastIndexOf("\\"), svc.program.lastIndexOf("/")));
    if (!target) {
      await message("当前服务未配置工作目录或文件路径", { title: "无法打开目录", kind: "warning" });
      return;
    }
    try {
      await invoke("open_folder", { path: target });
    } catch (err) {
      await message(String(err), { title: "打开目录失败", kind: "error" });
    }
  };

  const handleOpenLogDir = async (serviceId: string) => {
    try {
      const dir = await invoke<string>("get_service_log_dir", { serviceId });
      await invoke("open_folder", { path: dir });
    } catch (err) {
      await message(String(err), { title: "打开日志目录失败", kind: "error" });
    }
  };

  const handleQuickEncodingChange = async (svc: ServiceConfig, encoding: EncodingMode) => {
    await invoke("save_service", { service: { ...svc, encoding } });
    await loadAll();
  };

  const handleSaveSettings = async (next: AppSettings) => {
    const updated = await invoke<AppConfig>("update_settings", { settings: next });
    setConfig(updated);
    maxLogRef.current = updated.settings.maxLogLinesInMemory || 5000;
  };

  const renderServiceRow = ({ config: svc, runtime: rt }: ServiceSnapshot) => {
    const isRunning = rt.status === "running" || rt.status === "starting";
    const metrics = metricsById[svc.id];
    return (
      <div
        key={svc.id}
        draggable={!serviceQuery.trim()}
        onDragStart={() => setDraggingId(svc.id)}
        onDragOver={(e) => {
          if (!draggingId) return;
          e.preventDefault();
          if (dragTargetId !== svc.id) setDragTargetId(svc.id);
        }}
        onDragLeave={() => {
          if (dragTargetId === svc.id) setDragTargetId(null);
        }}
        onDrop={(e) => {
          if (!draggingId) return;
          e.preventDefault();
          handleReorderDrop(svc.id);
        }}
        onDragEnd={() => {
          setDraggingId(null);
          setDragTargetId(null);
        }}
        className={`service-item ${selectedId === svc.id ? "active" : ""} ${
          dragTargetId === svc.id ? "drag-target" : ""
        }`}
        onClick={() => setSelectedId(svc.id)}
      >
        <div className="service-item-left">
          <span className={`status-dot ${rt.status}`} />
          <div className="service-meta">
            <div className="service-name">{svc.name}</div>
            <div className="service-sub">
              <span className="type-badge">{svc.type}</span>
              <span>{statusLabel(rt)}</span>
              {metrics && <span>· {metrics.memoryMb.toFixed(0)}MB</span>}
            </div>
          </div>
        </div>

        <button
          className="quick-btn"
          title={isRunning ? "停止" : "启动"}
          onClick={(e) => {
            e.stopPropagation();
            isRunning ? handleStop(svc.id) : handleStart(svc.id);
          }}
        >
          {isRunning ? <Square size={12} /> : <Play size={12} />}
        </button>
      </div>
    );
  };

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand">
          <div className="brand-logo">&gt;_</div>
          <span className="brand-title">ProcessTray</span>
          <span className="stat-pill">
            运行中 {runningCount} / {services.length}
          </span>
          {appInfo?.isAdmin && (
            <span
              className="stat-pill"
              style={{
                color: "#15803d",
                background: "#f0fdf4",
                borderColor: "#86efac",
              }}
              title="当前以管理员权限运行"
            >
              <ShieldCheck size={12} style={{ verticalAlign: "-2px", marginRight: 4 }} />
              管理员
            </span>
          )}
        </div>

        <div className="topbar-actions">
          <div className="search-box">
            <Search size={14} />
            <input
              className="search-input"
              placeholder="搜索服务..."
              value={serviceQuery}
              onChange={(e) => setServiceQuery(e.target.value)}
            />
          </div>

          <button
            className="btn btn-primary"
            onClick={() => {
              setEditingService(null);
              setDroppedPath(null);
              setServiceModalOpen(true);
            }}
          >
            <Plus size={14} /> 添加服务
          </button>

          <button
            className="btn btn-success"
            disabled={services.length === 0}
            onClick={handleStartAll}
          >
            <Play size={14} /> 一键启动
          </button>

          <button
            className="btn btn-danger"
            disabled={runningCount === 0}
            onClick={handleStopAll}
          >
            <Square size={14} /> 一键停止
          </button>

          <button
            className="btn btn-icon"
            title="全局设置"
            onClick={() => setSettingsOpen(true)}
          >
            <Settings size={15} />
          </button>
        </div>
      </header>

      <div className="workspace">
        <aside className={`sidebar ${isDragOver ? "drag-over" : ""}`}>
          <div className="sidebar-header">
            <span>托管服务列表</span>
            <span>拖拽排序 / 拖入添加</span>
          </div>

          <div className="service-list">
            {filteredServices.length === 0 ? (
              <div className="empty-state" style={{ fontSize: 12.5 }}>
                <Terminal size={28} strokeWidth={1.5} />
                <div>
                  暂无服务
                  <br />
                  点击右上角「添加服务」或直接拖入 .bat / .exe
                </div>
              </div>
            ) : (
              groupedServices.map((grp) => {
                if (!grp.label) {
                  return grp.items.map(renderServiceRow);
                }
                const collapsed = !!collapsedGroups[grp.groupKey];
                return (
                  <div key={grp.groupKey} className="group-block">
                    <div
                      className="group-header"
                      onClick={() =>
                        setCollapsedGroups((prev) => ({
                          ...prev,
                          [grp.groupKey]: !prev[grp.groupKey],
                        }))
                      }
                    >
                      <div className="group-title">
                        {collapsed ? <ChevronRight size={13} /> : <ChevronDown size={13} />}
                        <span>{grp.label}</span>
                        <span style={{ color: "var(--text-muted)" }}>
                          ({grp.items.length})
                        </span>
                      </div>
                      <div
                        className="group-actions"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <button
                          className="group-btn"
                          title="启动本组"
                          onClick={() => handleStartGroup(grp.groupKey)}
                        >
                          <Play size={11} />
                        </button>
                        <button
                          className="group-btn"
                          title="停止本组"
                          onClick={() => handleStopGroup(grp.groupKey)}
                        >
                          <Square size={11} />
                        </button>
                      </div>
                    </div>
                    {!collapsed && grp.items.map(renderServiceRow)}
                  </div>
                );
              })
            )}
          </div>
        </aside>

        <main className="main-pane">
          {selectedSnapshot ? (
            <>
              <div className="detail-header">
                <div style={{ minWidth: 0 }}>
                  <div className="detail-title-row">
                    <span className={`status-dot ${selectedSnapshot.runtime.status}`} />
                    <span className="detail-name">{selectedSnapshot.config.name}</span>
                    <span className="type-badge">{selectedSnapshot.config.type}</span>
                    <span className="stat-pill">
                      {statusLabel(selectedSnapshot.runtime)}
                      {selectedSnapshot.runtime.pid
                        ? ` · PID ${selectedSnapshot.runtime.pid}`
                        : ""}
                      {selectedSnapshot.runtime.startedAt
                        ? ` · ${formatUptime(selectedSnapshot.runtime.startedAt, nowMs)}`
                        : ""}
                    </span>
                  </div>
                  <div className="detail-path" title={selectedSnapshot.config.program}>
                    {selectedSnapshot.config.program}{" "}
                    {selectedSnapshot.config.args}
                  </div>
                  {(selectedMetrics || selectedSnapshot.runtime.restartCount > 0) && (
                    <div className="metrics-row">
                      {selectedMetrics && (
                        <>
                          <span className="metric-pill">
                            CPU {selectedMetrics.cpuPercent.toFixed(1)}%
                          </span>
                          <span className="metric-pill">
                            内存 {selectedMetrics.memoryMb.toFixed(1)} MB
                          </span>
                          {selectedMetrics.ports.length > 0 && (
                            <span className="metric-pill">
                              监听端口:{" "}
                              {selectedMetrics.ports.map((p) => `:${p}`).join(", ")}
                            </span>
                          )}
                        </>
                      )}
                      {selectedSnapshot.runtime.restartCount > 0 && (
                        <span className="metric-pill">
                          已自动重启 {selectedSnapshot.runtime.restartCount} 次
                        </span>
                      )}
                    </div>
                  )}
                </div>

                <div className="detail-actions">
                  {selectedSnapshot.runtime.status === "running" ||
                  selectedSnapshot.runtime.status === "starting" ? (
                    <>
                      <button
                        className="btn btn-danger"
                        onClick={() => handleStop(selectedSnapshot.config.id)}
                      >
                        <Square size={14} /> 停止
                      </button>
                      <button
                        className="btn"
                        onClick={() => handleRestart(selectedSnapshot.config.id)}
                      >
                        <RotateCw size={14} /> 重启
                      </button>
                    </>
                  ) : (
                    <button
                      className="btn btn-success"
                      onClick={() => handleStart(selectedSnapshot.config.id)}
                    >
                      <Play size={14} /> 启动
                    </button>
                  )}

                  <button
                    className="btn"
                    title="打开工作目录"
                    onClick={() => handleOpenWorkingDir(selectedSnapshot.config)}
                  >
                    <FolderOpen size={14} /> 目录
                  </button>
                  <button
                    className="btn"
                    onClick={() => {
                      setEditingService(selectedSnapshot.config);
                      setDroppedPath(null);
                      setServiceModalOpen(true);
                    }}
                  >
                    <Edit3 size={14} /> 编辑
                  </button>
                  <button
                    className="btn btn-icon"
                    title="删除服务"
                    onClick={() => handleDeleteService(selectedSnapshot.config)}
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
              </div>

              <div className="log-toolbar">
                <div className="log-toolbar-group">
                  <div className="search-box">
                    <Search size={13} />
                    <input
                      className="search-input"
                      style={{ width: 180 }}
                      placeholder="过滤日志关键词..."
                      value={logFilter}
                      onChange={(e) => setLogFilter(e.target.value)}
                    />
                  </div>

                  <button
                    className={`toggle-chip ${onlyErrors ? "active" : ""}`}
                    onClick={() => setOnlyErrors((v) => !v)}
                  >
                    <AlertTriangle size={13} /> 仅错误/系统
                  </button>

                  <select
                    className="select-input"
                    value={selectedSnapshot.config.encoding}
                    title="切换输出编码（下次输出生效）"
                    onChange={(e) =>
                      handleQuickEncodingChange(
                        selectedSnapshot.config,
                        e.target.value as EncodingMode
                      )
                    }
                  >
                    <option value="auto">编码: 自动</option>
                    <option value="utf-8">编码: UTF-8</option>
                    <option value="gbk">编码: GBK</option>
                  </select>
                </div>

                <div className="log-toolbar-group">
                  <button
                    className={`toggle-chip ${autoScroll ? "active" : ""}`}
                    onClick={() => setAutoScroll((v) => !v)}
                  >
                    自动滚屏 {autoScroll ? "开" : "关"}
                  </button>
                  <button className="btn" onClick={handleClearLogs}>
                    清空
                  </button>
                  <button className="btn" onClick={handleCopyLogs}>
                    <Copy size={13} /> 复制
                  </button>
                  <button
                    className="btn"
                    title="打开磁盘日志文件夹"
                    onClick={() => handleOpenLogDir(selectedSnapshot.config.id)}
                  >
                    <FileText size={13} /> 日志目录
                  </button>
                </div>
              </div>

              <div
                className="log-viewer"
                ref={logContainerRef}
                onScroll={handleLogScroll}
              >
                {currentLogs.length === 0 ? (
                  <div className="empty-state">
                    <div>暂无日志输出</div>
                  </div>
                ) : (
                  currentLogs.map((entry) => {
                    const info = classifyLogLine(entry);
                    return (
                      <div key={entry.id} className="log-line">
                        <span className="log-ts">{entry.timestamp}</span>
                        <span className={`log-tag ${info.cls}`}>{info.tag}</span>
                        <span className={`log-text ${info.cls}`}>
                          {renderAnsiText(entry.text)}
                        </span>
                      </div>
                    );
                  })
                )}
              </div>
            </>
          ) : (
            <div className="empty-state">
              <Terminal size={42} strokeWidth={1.3} />
              <div style={{ fontSize: 15, fontWeight: 600, color: "#0f172a" }}>
                欢迎使用 ProcessTray
              </div>
              <div style={{ fontSize: 13, maxWidth: 380 }}>
                添加你的 .bat / .exe / .ps1 或命令行服务，后台静默运行且不弹黑窗，
                关闭窗口后自动隐藏在右下角系统托盘。
              </div>
              <button
                className="btn btn-primary"
                onClick={() => {
                  setEditingService(null);
                  setDroppedPath(null);
                  setServiceModalOpen(true);
                }}
              >
                <Plus size={14} /> 添加第一个服务
              </button>
            </div>
          )}
        </main>
      </div>

      {serviceModalOpen && (
        <ServiceModal
          initial={editingService}
          droppedPath={droppedPath}
          existingGroups={existingGroups}
          defaultEncoding={config?.settings.defaultEncoding ?? "auto"}
          onClose={() => setServiceModalOpen(false)}
          onSave={handleSaveService}
        />
      )}

      {settingsOpen && config && (
        <SettingsModal
          settings={config.settings}
          appInfo={appInfo}
          onClose={() => setSettingsOpen(false)}
          onSave={handleSaveSettings}
          onConfigReloaded={loadAll}
        />
      )}
    </div>
  );
};
