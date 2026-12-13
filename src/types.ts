export type ServiceType = "bat" | "cmd" | "exe" | "ps1" | "command";
export type EncodingMode = "auto" | "utf-8" | "gbk";
export type ServiceStatus = "stopped" | "starting" | "running" | "crashed";

export interface AutoRestartPolicy {
  enabled: boolean;
  maxRetries: number;
  delayMs: number;
}

export interface AppSettings {
  launchOnBoot: boolean;
  minimizeToTrayOnClose: boolean;
  startMinimized: boolean;
  autoStartAllOnLaunch: boolean;
  batchStartDelayMs: number;
  defaultEncoding: EncodingMode;
  maxLogLinesInMemory: number;
  logRetentionDays: number;
  maxLogFileSizeMb: number;
  notifyOnCrash: boolean;
  hideChildWindows: boolean;
}

export interface ServiceConfig {
  id: string;
  name: string;
  group: string;
  type: ServiceType;
  program: string;
  args: string;
  workingDir: string;
  env: Record<string, string>;
  encoding: EncodingMode;
  includeInBatchStart: boolean;
  saveLogToFile: boolean;
  remark: string;
  autoRestart: AutoRestartPolicy;
}

export interface AppConfig {
  version: number;
  settings: AppSettings;
  services: ServiceConfig[];
}

export interface ServiceRuntimeState {
  serviceId: string;
  status: ServiceStatus;
  pid: number | null;
  startedAt: string | null;
  exitCode: number | null;
  restartCount: number;
}

export interface ServiceMetrics {
  serviceId: string;
  cpuPercent: number;
  memoryMb: number;
  ports: number[];
}

export interface AppInfo {
  isAdmin: boolean;
  isPortable: boolean;
  dataDir: string;
}

export interface ServiceSnapshot {
  config: ServiceConfig;
  runtime: ServiceRuntimeState;
}

export interface LogEntry {
  id: number;
  serviceId: string;
  timestamp: string;
  stream: "stdout" | "stderr" | "system";
  text: string;
}

export interface LogAppendPayload {
  serviceId: string;
  entries: LogEntry[];
}
