<div align="center">

# ProcessTray

**轻量级 Windows 系统托盘进程管理工具 — 告别黑窗口，静默托管与实时日志一把抓**

[![Tauri](https://img.shields.io/badge/Tauri-2.0-24C8D8?logo=tauri&logoColor=white)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-1.80+-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![React](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)](https://react.dev/)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6?logo=windows&logoColor=white)]()
[![License](https://img.shields.io/badge/License-MIT-green.svg)](#license)

</div>

---

## 📖 简介

在 Windows 上同时运行多个 `.bat` 脚本、`.exe` 服务或命令行工具时，常常面临两个痛点：
- 打开控制台会弹出满屏“黑窗口”，占用任务栏，一不小心点错关闭按钮就会导致服务中断；
- 用隐藏窗口方式启动后，既看不到实时日志，又很难精准彻底地结束由 `.bat` 拉起的子进程树。

**ProcessTray** 基于 **Tauri 2 + Rust + React** 构建，常驻 Windows 右下角系统托盘，让你在无任何黑窗口的环境下统一启停服务、查看实时彩色日志、监控 CPU/内存与监听端口，并在停止时自动回收整个进程树。

---

## 🖼️ 界面预览

![ProcessTray 界面预览](./docs/screenshot.png)

---

## ✨ 核心特性

- **多格式统一托管**：支持 `.bat`、`.cmd`、`.exe`、`.ps1` 及任意自定义命令行（`cmd /c`），支持直接将文件拖入左侧列表快速添加。
- **彻底无黑窗运行**：使用 Windows `CREATE_NO_WINDOW` 创建子进程并接管标准输入输出，告别杂乱的控制台黑窗。
- **进程树完整回收**：基于 **Windows Job Object**（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）管理进程树，停止服务或退出程序时连带清理 `.bat` 派生出的所有子进程（如 `java.exe`、`node.exe`、`python.exe`），不残留孤儿进程。
- **实时彩色日志终端**：
  - 捕获 `stdout` / `stderr` 与系统状态日志，支持 ANSI 彩色转义码渲染；
  - 智能区分普通 `stderr` 日志与真实错误（如 `error`、`fatal`、`panic` 等），避免 Go 等语言标准日志满屏误标红；
  - 支持按服务独立设置及快速切换 **`自动检测 / UTF-8 / GBK`** 编码，解决 Windows 中文乱码；
  - 支持关键词搜索、仅看错误/系统、自动滚屏锁定、清屏、复制、磁盘日志落盘与按天/大小自动轮转清理。
- **资源与端口监控**：实时统计进程树 **CPU 占用**、**内存占用（MB）** 以及正在监听的 **TCP 端口**（基于 `GetExtendedTcpTable`）。
- **分组与批量控制**：支持服务分组折叠展示、按组一键启停、全局一键启动/停止（可配置启动间隔）以及拖拽排序。
- **异常自动重启**：支持按服务配置非 0 退出码自动重启策略（最大重试次数 + 退避延迟），并发送 Windows 桌面通知。
- **右下角系统托盘常驻**：
  - 关闭主窗口默认最小化到托盘，不中断运行中的服务；
  - 托盘图标随状态三态变色（空闲 / 运行中 / 存在异常），右键菜单支持一键启停、逐个服务控制、开机自启与以管理员身份重启；
  - 单实例保护，重复启动自动唤醒已有主窗口。
- **便携模式与配置备份**：支持配置文件导入/导出，以及零配置切换便携模式。

---

## 🚀 快速开始

### 方式一：直接运行构建产物

编译完成后直接运行可执行文件（单文件约 12 MB，依赖 Windows 内置 WebView2）：

```powershell
.\src-tauri\target\release\process-tray.exe
```

> **便携模式**：在 `process-tray.exe` 同级目录下新建一个空文件 `portable.flag`（或放置 `config.json`），程序会自动将配置和磁盘日志保存在当前目录；默认保存在 `%APPDATA%\ProcessTray\`。

### 方式二：从源码构建

#### 环境要求
- [Node.js](https://nodejs.org/) >= 18
- [Rust](https://www.rust-lang.org/tools/install) (MSVC toolchain)
- Visual Studio 2022 Build Tools（包含「使用 C++ 的桌面开发」工作负载与 Windows SDK）

#### 开发与构建命令

```powershell
# 1. 安装前端依赖
npm install

# 2. 启动开发模式（热重载）
npx tauri dev

# 3. 构建单文件 Release 可执行程序
npx tauri build --no-bundle

# 4. 如需同时生成 NSIS / MSI 安装包
npx tauri build
```

---

## 🛠️ 技术栈

- **前端**：React 19 + TypeScript + Vite + Lucide Icons
- **桌面框架**：Tauri 2（`tray-icon`、`dialog`、`notification`、`opener`、`single-instance`）
- **后端核心**：Rust + `windows-sys`（Job Object / `CREATE_NO_WINDOW` / `GetExtendedTcpTable` / 注册表自启）+ `sysinfo` + `encoding_rs`

---

## 📄 开源协议

本项目基于 [MIT License](LICENSE) 开源（详见仓库根目录 `DESIGN.md` 获取完整架构与设计细节）。
