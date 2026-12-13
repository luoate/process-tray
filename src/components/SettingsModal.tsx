import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { Download, ShieldAlert, Upload, X } from "lucide-react";
import type { AppInfo, AppSettings, EncodingMode } from "../types";

interface Props {
  settings: AppSettings;
  appInfo: AppInfo | null;
  onClose: () => void;
  onSave: (next: AppSettings) => Promise<void>;
  onConfigReloaded: () => Promise<void>;
}

export const SettingsModal: React.FC<Props> = ({
  settings,
  appInfo,
  onClose,
  onSave,
  onConfigReloaded,
}) => {
  const [form, setForm] = useState<AppSettings>({ ...settings });
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setError("");
    setMessage("");
    try {
      await onSave(form);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleExport = async () => {
    setError("");
    setMessage("");
    const dest = await save({
      defaultPath: "processtray-backup.json",
      filters: [{ name: "JSON 配置文件", extensions: ["json"] }],
    });
    if (!dest) return;
    try {
      await invoke("export_config", { path: dest });
      setMessage("配置已导出成功");
    } catch (err) {
      setError(String(err));
    }
  };

  const handleImport = async (replaceAll: boolean) => {
    setError("");
    setMessage("");
    const src = await open({
      multiple: false,
      filters: [{ name: "JSON 配置文件", extensions: ["json"] }],
    });
    if (typeof src !== "string" || !src) return;
    if (replaceAll) {
      const ok = await ask("覆盖导入会停止当前运行中的服务并替换现有全部配置，确定继续吗？", {
        title: "确认覆盖导入",
        kind: "warning",
      });
      if (!ok) return;
    }
    try {
      await invoke("import_config", { path: src, replaceAll });
      await onConfigReloaded();
      setMessage(replaceAll ? "已覆盖导入配置" : "已合并导入服务列表");
    } catch (err) {
      setError(String(err));
    }
  };

  const handleRestartAsAdmin = async () => {
    const ok = await ask("以管理员身份重启将先停止所有正在运行的服务，是否继续？", {
      title: "管理员重启",
      kind: "warning",
    });
    if (!ok) return;
    try {
      await invoke("restart_as_admin");
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <form
        className="modal"
        onClick={(e) => e.stopPropagation()}
        onSubmit={handleSubmit}
      >
        <div className="modal-header">
          <span>全局设置</span>
          <button type="button" className="btn btn-icon" onClick={onClose}>
            <X size={15} />
          </button>
        </div>

        <div className="modal-body">
          {error && <div style={{ color: "#dc2626", fontSize: 12.5 }}>{error}</div>}
          {message && <div style={{ color: "#16a34a", fontSize: 12.5 }}>{message}</div>}

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={form.minimizeToTrayOnClose}
              onChange={(e) =>
                setForm({ ...form, minimizeToTrayOnClose: e.target.checked })
              }
            />
            点击主窗口关闭按钮时最小化到右下角托盘（保持服务继续运行）
          </label>

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={form.launchOnBoot}
              onChange={(e) =>
                setForm({ ...form, launchOnBoot: e.target.checked })
              }
            />
            开机自动启动（静默最小化到托盘）
          </label>

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={form.startMinimized}
              onChange={(e) =>
                setForm({ ...form, startMinimized: e.target.checked })
              }
            />
            打开应用时默认隐藏到托盘
          </label>

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={form.autoStartAllOnLaunch}
              onChange={(e) =>
                setForm({ ...form, autoStartAllOnLaunch: e.target.checked })
              }
            />
            启动管理器后自动「一键启动」所有托管服务
          </label>

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={form.notifyOnCrash}
              onChange={(e) =>
                setForm({ ...form, notifyOnCrash: e.target.checked })
              }
            />
            服务异常退出时发送 Windows 桌面通知
          </label>

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={form.hideChildWindows}
              onChange={(e) =>
                setForm({ ...form, hideChildWindows: e.target.checked })
              }
            />
            自动隐藏脚本派生的子窗口（服务启动后 15 秒内持续扫描收掉弹出的黑窗）
          </label>

          <div className="form-grid">
            <div className="form-row">
              <label className="form-label">一键启动间隔 (ms)</label>
              <input
                type="number"
                min={0}
                max={10000}
                step={100}
                className="form-input"
                value={form.batchStartDelayMs}
                onChange={(e) =>
                  setForm({
                    ...form,
                    batchStartDelayMs: Number(e.target.value) || 0,
                  })
                }
              />
            </div>

            <div className="form-row">
              <label className="form-label">内存保留最大日志行数</label>
              <input
                type="number"
                min={200}
                max={50000}
                step={500}
                className="form-input"
                value={form.maxLogLinesInMemory}
                onChange={(e) =>
                  setForm({
                    ...form,
                    maxLogLinesInMemory: Number(e.target.value) || 5000,
                  })
                }
              />
            </div>
          </div>

          <div className="form-grid">
            <div className="form-row">
              <label className="form-label">磁盘日志保留天数 (0=不清理)</label>
              <input
                type="number"
                min={0}
                max={365}
                className="form-input"
                value={form.logRetentionDays}
                onChange={(e) =>
                  setForm({
                    ...form,
                    logRetentionDays: Number(e.target.value) || 0,
                  })
                }
              />
            </div>

            <div className="form-row">
              <label className="form-label">单日志文件轮转上限 (MB)</label>
              <input
                type="number"
                min={1}
                max={500}
                className="form-input"
                value={form.maxLogFileSizeMb}
                onChange={(e) =>
                  setForm({
                    ...form,
                    maxLogFileSizeMb: Number(e.target.value) || 10,
                  })
                }
              />
            </div>
          </div>

          <div className="form-row">
            <label className="form-label">新增服务默认编码</label>
            <select
              className="form-input"
              value={form.defaultEncoding}
              onChange={(e) =>
                setForm({
                  ...form,
                  defaultEncoding: e.target.value as EncodingMode,
                })
              }
            >
              <option value="auto">自动检测 (UTF-8 / GBK)</option>
              <option value="utf-8">UTF-8</option>
              <option value="gbk">GBK (Windows 中文默认)</option>
            </select>
          </div>

          <div
            style={{
              borderTop: "1px solid var(--border)",
              paddingTop: 12,
              display: "flex",
              flexDirection: "column",
              gap: 8,
            }}
          >
            <div className="form-label">配置导入与导出</div>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button type="button" className="btn" onClick={handleExport}>
                <Download size={13} /> 导出配置
              </button>
              <button type="button" className="btn" onClick={() => handleImport(false)}>
                <Upload size={13} /> 合并导入服务
              </button>
              <button type="button" className="btn" onClick={() => handleImport(true)}>
                <Upload size={13} /> 覆盖导入全部
              </button>
            </div>
          </div>

          {appInfo && (
            <div
              style={{
                borderTop: "1px solid var(--border)",
                paddingTop: 12,
                fontSize: 12,
                color: "var(--text-secondary)",
                display: "flex",
                flexDirection: "column",
                gap: 6,
              }}
            >
              <div>
                运行模式：{appInfo.isPortable ? "便携模式" : "标准模式"} ·{" "}
                {appInfo.isAdmin ? "管理员权限" : "普通用户权限"}
              </div>
              <div style={{ wordBreak: "break-all" }}>数据目录：{appInfo.dataDir}</div>
              {!appInfo.isAdmin && (
                <div>
                  <button
                    type="button"
                    className="btn"
                    onClick={handleRestartAsAdmin}
                  >
                    <ShieldAlert size={13} /> 以管理员身份重启管理器
                  </button>
                </div>
              )}
            </div>
          )}
        </div>

        <div className="modal-footer">
          <button type="button" className="btn" onClick={onClose}>
            取消
          </button>
          <button type="submit" className="btn btn-primary" disabled={saving}>
            {saving ? "保存中..." : "保存设置"}
          </button>
        </div>
      </form>
    </div>
  );
};
