import React, { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, X } from "lucide-react";
import type { EncodingMode, ServiceConfig, ServiceType } from "../types";

interface Props {
  initial?: ServiceConfig | null;
  droppedPath?: string | null;
  existingGroups: string[];
  defaultEncoding: EncodingMode;
  onClose: () => void;
  onSave: (service: ServiceConfig) => Promise<void>;
}

function inferTypeFromPath(path: string): ServiceType {
  const lower = path.toLowerCase();
  if (lower.endsWith(".bat")) return "bat";
  if (lower.endsWith(".cmd")) return "cmd";
  if (lower.endsWith(".ps1")) return "ps1";
  if (lower.endsWith(".exe")) return "exe";
  return "command";
}

function inferNameFromPath(path: string): string {
  const parts = path.split(/[\\/]/);
  const file = parts[parts.length - 1] || path;
  return file.replace(/\.[^.]+$/, "");
}

function inferDirFromPath(path: string): string {
  const idx = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return idx > 0 ? path.slice(0, idx) : "";
}

export const ServiceModal: React.FC<Props> = ({
  initial,
  droppedPath,
  existingGroups,
  defaultEncoding,
  onClose,
  onSave,
}) => {
  const [name, setName] = useState("");
  const [group, setGroup] = useState("");
  const [type, setType] = useState<ServiceType>("bat");
  const [program, setProgram] = useState("");
  const [args, setArgs] = useState("");
  const [workingDir, setWorkingDir] = useState("");
  const [encoding, setEncoding] = useState<EncodingMode>(defaultEncoding);
  const [envText, setEnvText] = useState("");
  const [includeInBatchStart, setIncludeInBatchStart] = useState(true);
  const [saveLogToFile, setSaveLogToFile] = useState(false);
  const [remark, setRemark] = useState("");
  const [autoRestartEnabled, setAutoRestartEnabled] = useState(false);
  const [maxRetries, setMaxRetries] = useState(3);
  const [delayMs, setDelayMs] = useState(2000);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (initial) {
      setName(initial.name);
      setGroup(initial.group || "");
      setType(initial.type);
      setProgram(initial.program);
      setArgs(initial.args);
      setWorkingDir(initial.workingDir);
      setEncoding(initial.encoding);
      setEnvText(
        Object.entries(initial.env || {})
          .map(([k, v]) => `${k}=${v}`)
          .join("\n")
      );
      setIncludeInBatchStart(initial.includeInBatchStart);
      setSaveLogToFile(initial.saveLogToFile);
      setRemark(initial.remark || "");
      setAutoRestartEnabled(initial.autoRestart?.enabled ?? false);
      setMaxRetries(initial.autoRestart?.maxRetries ?? 3);
      setDelayMs(initial.autoRestart?.delayMs ?? 2000);
    } else if (droppedPath) {
      setProgram(droppedPath);
      setType(inferTypeFromPath(droppedPath));
      setName(inferNameFromPath(droppedPath));
      setWorkingDir(inferDirFromPath(droppedPath));
    }
  }, [initial, droppedPath]);

  const handleBrowseFile = async () => {
    const selected = await open({
      multiple: false,
      filters: [
        {
          name: "可执行文件与脚本",
          extensions: ["bat", "cmd", "exe", "ps1"],
        },
        { name: "所有文件", extensions: ["*"] },
      ],
    });
    if (typeof selected === "string" && selected) {
      setProgram(selected);
      setType(inferTypeFromPath(selected));
      if (!name.trim()) {
        setName(inferNameFromPath(selected));
      }
      if (!workingDir.trim()) {
        setWorkingDir(inferDirFromPath(selected));
      }
    }
  };

  const handleBrowseDir = async () => {
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected === "string" && selected) {
      setWorkingDir(selected);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError("");
    if (!name.trim()) {
      setError("请输入服务名称");
      return;
    }
    if (!program.trim()) {
      setError("请输入程序路径或命令");
      return;
    }

    const env: Record<string, string> = {};
    for (const line of envText.split(/\r?\n/)) {
      const trimmed = line.trim();
      if (!trimmed || trimmed.startsWith("#")) continue;
      const eq = trimmed.indexOf("=");
      if (eq > 0) {
        env[trimmed.slice(0, eq).trim()] = trimmed.slice(eq + 1);
      }
    }

    setSaving(true);
    try {
      await onSave({
        id: initial?.id || "",
        name: name.trim(),
        group: group.trim(),
        type,
        program: program.trim(),
        args: args.trim(),
        workingDir: workingDir.trim(),
        env,
        encoding,
        includeInBatchStart,
        saveLogToFile,
        remark: remark.trim(),
        autoRestart: {
          enabled: autoRestartEnabled,
          maxRetries: Math.max(1, maxRetries),
          delayMs: Math.max(500, delayMs),
        },
      });
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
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
          <span>{initial ? "编辑托管服务" : "添加托管服务"}</span>
          <button type="button" className="btn btn-icon" onClick={onClose}>
            <X size={15} />
          </button>
        </div>

        <div className="modal-body">
          {error && (
            <div style={{ color: "#dc2626", fontSize: 12.5 }}>{error}</div>
          )}

          <div className="form-grid">
            <div className="form-row">
              <label className="form-label">服务名称 *</label>
              <input
                className="form-input"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="例如：Backend API"
              />
            </div>

            <div className="form-row">
              <label className="form-label">所属分组（可选）</label>
              <input
                className="form-input"
                list="service-group-options"
                value={group}
                onChange={(e) => setGroup(e.target.value)}
                placeholder="例如：核心服务"
              />
              <datalist id="service-group-options">
                {existingGroups.map((g) => (
                  <option key={g} value={g} />
                ))}
              </datalist>
            </div>
          </div>

          <div className="form-grid">
            <div className="form-row">
              <label className="form-label">执行类型</label>
              <select
                className="form-input"
                value={type}
                onChange={(e) => setType(e.target.value as ServiceType)}
              >
                <option value="bat">批处理 (.bat)</option>
                <option value="cmd">批处理 (.cmd)</option>
                <option value="exe">可执行文件 (.exe)</option>
                <option value="ps1">PowerShell (.ps1)</option>
                <option value="command">自定义命令 (cmd /c)</option>
              </select>
            </div>

            <div className="form-row">
              <label className="form-label">输出日志编码</label>
              <select
                className="form-input"
                value={encoding}
                onChange={(e) => setEncoding(e.target.value as EncodingMode)}
              >
                <option value="auto">自动检测 (UTF-8 / GBK)</option>
                <option value="utf-8">UTF-8</option>
                <option value="gbk">GBK (Windows 中文默认)</option>
              </select>
            </div>
          </div>

          <div className="form-row">
            <label className="form-label">
              {type === "command" ? "命令内容 *" : "程序 / 脚本路径 *"}
            </label>
            <div className="input-with-btn">
              <input
                className="form-input"
                value={program}
                onChange={(e) => setProgram(e.target.value)}
                placeholder={
                  type === "command"
                    ? "例如：python -u server.py 或 npm run dev"
                    : "选择 .bat / .exe / .ps1 文件路径"
                }
              />
              {type !== "command" && (
                <button
                  type="button"
                  className="btn"
                  onClick={handleBrowseFile}
                >
                  <FolderOpen size={14} /> 浏览
                </button>
              )}
            </div>
          </div>

          <div className="form-grid">
            <div className="form-row">
              <label className="form-label">启动参数（可选）</label>
              <input
                className="form-input"
                value={args}
                onChange={(e) => setArgs(e.target.value)}
                placeholder="例如：--port 8080"
              />
            </div>

            <div className="form-row">
              <label className="form-label">备注（可选）</label>
              <input
                className="form-input"
                value={remark}
                onChange={(e) => setRemark(e.target.value)}
                placeholder="服务用途说明"
              />
            </div>
          </div>

          <div className="form-row">
            <label className="form-label">工作目录（留空则默认程序所在目录）</label>
            <div className="input-with-btn">
              <input
                className="form-input"
                value={workingDir}
                onChange={(e) => setWorkingDir(e.target.value)}
                placeholder="例如：D:\servers\api"
              />
              <button type="button" className="btn" onClick={handleBrowseDir}>
                <FolderOpen size={14} /> 选择
              </button>
            </div>
          </div>

          <div className="form-row">
            <label className="form-label">环境变量（每行一个 KEY=VALUE，可选）</label>
            <textarea
              className="form-textarea"
              rows={2}
              value={envText}
              onChange={(e) => setEnvText(e.target.value)}
              placeholder={"PORT=8080\nNODE_ENV=production"}
            />
          </div>

          <div className="form-grid">
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={includeInBatchStart}
                onChange={(e) => setIncludeInBatchStart(e.target.checked)}
              />
              参与「一键启动全部」
            </label>

            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={saveLogToFile}
                onChange={(e) => setSaveLogToFile(e.target.checked)}
              />
              将日志写入磁盘文件
            </label>
          </div>

          <div
            style={{
              border: "1px solid var(--border)",
              borderRadius: 8,
              padding: 10,
              display: "flex",
              flexDirection: "column",
              gap: 10,
            }}
          >
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={autoRestartEnabled}
                onChange={(e) => setAutoRestartEnabled(e.target.checked)}
              />
              异常退出时自动重启（非 0 退出码触发）
            </label>
            {autoRestartEnabled && (
              <div className="form-grid">
                <div className="form-row">
                  <label className="form-label">最大重试次数</label>
                  <input
                    type="number"
                    min={1}
                    max={50}
                    className="form-input"
                    value={maxRetries}
                    onChange={(e) => setMaxRetries(Number(e.target.value) || 1)}
                  />
                </div>
                <div className="form-row">
                  <label className="form-label">退避延迟 (ms)</label>
                  <input
                    type="number"
                    min={500}
                    max={60000}
                    step={500}
                    className="form-input"
                    value={delayMs}
                    onChange={(e) => setDelayMs(Number(e.target.value) || 2000)}
                  />
                </div>
              </div>
            )}
          </div>
        </div>

        <div className="modal-footer">
          <button type="button" className="btn" onClick={onClose}>
            取消
          </button>
          <button type="submit" className="btn btn-primary" disabled={saving}>
            {saving ? "保存中..." : "保存配置"}
          </button>
        </div>
      </form>
    </div>
  );
};
