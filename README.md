# EveryFinder

> Mac 有访达，Windows 凭什么不能有？—— 它还是 AI 的「磁盘上下文层」。

EveryFinder 是一个 Windows 原生质感的文件管理器（分栏视图、Mica、键盘优先），内置类 Everything 的极速索引。对 AI 的定位很克制：**不重复 agent 自带的文件读写**，只补它做不到的部分——整盘索引、内容全文检索、上下文打包、二进制字节级修改、跨工具撤销与审计。

## 安装

```powershell
# 一键安装（portable，含开始菜单快捷方式）
irm https://raw.githubusercontent.com/hailuo1122/everyfinder/main/install.ps1 | iex
```

或者从 [Releases](https://github.com/hailuo1122/everyfinder/releases) 下载 `EveryFinder-0.1.0-portable.zip` 解压即用。

给 AI harness 一键配置 MCP（Claude Code / Cursor / Windsurf / Cline / Gemini CLI / Continue）：

```powershell
npx -y github:hailuo1122/everyfinder install
npx -y github:hailuo1122/everyfinder doctor
```

配置里写的是本机 `everyfinder.exe --mcp`；GUI 需要正在运行，且设置里「AI / MCP 接口」开启。

## 核心特性

- **分栏 / 列表视图**：访达式逐层深入，横向推入；虚拟滚动，5000 项只挂几十个 DOM 节点
- **键盘优先**：Ctrl+Space 搜索、空格 Quick Look、方向键移动、Ctrl/Shift 多选、Ctrl+A、F2、Del、Ctrl+Z
- **Quick Look 预览器**：图片、文本/代码、HTML（沙箱/源码）、音乐/视频（Range 流）、其余二进制 hex 查看
- **十六进制编辑**：右键进入，点字节改，Ctrl+S 写回；双击 EXE 仍是执行程序
- **拼音搜索**：「报告」可用 `baogao` / `bg`；搜索浮层可切「搜内容」全文检索
- **索引**：16 线程扫描、字符倒排桶、边扫边搜；USN 实时监听（管理员）/ 自动快照双轨
- **文件操作**：后台进度、同名冲突策略、50 步撤销、操作审计
- **设置**：索引盘、排除规则、刷新间隔、开机自启、AI/MCP 开关
- **设计**：档案铜 `#B0713F`（暗色 `#CF9257`）、Segoe UI Variable、Mica、克制动效

## 给 AI 用：CLI / MCP / 本地 API

### 定位：不抢 agent 的活

agent 已经有 Read/Write/Edit/shell。EveryFinder 只提供它做不好或做不到的：

| agent 自带 | EveryFinder 补位 |
|---|---|
| 遍历目录找文件 | 常驻索引，毫秒级按文件名/拼音/ext:/size: 定位 |
| grep 当前工作区 | 整盘内容检索 + 文件名命中合并成上下文包 |
| 文本写入 | 二进制字节级读写（改 EXE 某个 offset） |
| git 回滚代码 | 非代码文件也能撤销最近 50 步，且每次调用留痕 |

### CLI（零配置，默认 JSON）

```powershell
everyfinder --search "年度报告"          # 文件名 + 拼音
everyfinder --grep "TODO" --dir . --ext rs
everyfinder --context "登录校验逻辑" --dir . --max-files 12
everyfinder --read .\src\main.rs --start 20 --count 80
everyfinder --outline .\src\main.rs            # 函数/类/import 结构图
everyfinder --project .                        # 项目概览
everyfinder --dedupe D:\Downloads              # 重复文件
everyfinder --space D:\                        # 空间占用
everyfinder --hex-read .\app.exe --offset 0
everyfinder --hex-write .\app.exe 0 "q80="
everyfinder --status
everyfinder --help
```

`--search / --context / --status` 需要 GUI 正在运行（共享索引）；其余可独立使用。仓库根目录 `SKILL.md` 可直接作为 agent skill。

### MCP（只暴露 9 个差异化工具）

```json
{
  "mcpServers": {
    "everyfinder": {
      "command": "D:\\path\\to\\EveryFinder.exe",
      "args": ["--mcp"]
    }
  }
}
```

前提：GUI 正在运行，设置里「AI / MCP 接口」开启（默认开）。通过 `%APPDATA%\EveryFinder\bridge.json` 的端口+令牌连接本机回环 API。

工具：`status`、`search`、`grep`、`read_file`、`context`、`analyze`、`hex_read`、`hex_write`、`undo`、`fs_action`（通用 CRUD 合并为一个，仅在与 GUI 协同时使用，平时请用 agent 自己的文件工具）。

`analyze` 是一个工具四种动作：`outline`（函数/类/import 结构图）、`project`（语言分布/README/入口/关键文件）、`dedupe`（重复文件与浪费空间）、`space`（按子目录统计占用）。只返回结论，不吐整坨源码。

另有 `ef:///<路径>` resources 和 `codebase_overview / find_todos / trace_symbol / disk_cleanup` prompts。

安全：会改文件的工具支持 `dryRun: true`；每次调用写入 `%APPDATA%\EveryFinder\audit.jsonl`（设置页可查看/清空）。`open`（在 fs_action 里）会执行 EXE、`hex_write` 直接改文件，务必先预演。

也可直接调 HTTP：`POST http://127.0.0.1:<port>/<token>/<method>`。

## 搜索语法

| 写法 | 含义 |
|---|---|
| `报告` / `baogao` / `bg` | 汉字子串、拼音全拼、拼音首字母 |
| `"年度 报告"` | 完整短语 |
| `ext:pdf` | 扩展名过滤 |
| `size:>10mb` / `size:<1gb` | 大小过滤 |

## 路线图

| 期 | 内容 | 状态 |
|---|---|---|
| P1/P2 | 浏览内核、自研索引、搜索浮层、USN 双轨 | ✅ |
| P0 补齐 | 多选、Quick Look、拼音、拖拽、进度/冲突/撤销 | ✅ |
| 产品化 | 设置页、NSIS 安装包、正式图标、提权 | ✅ |
| 预览器 | HTML / 音视频 / 可写回的十六进制编辑器 | ✅ |
| AI 适配 | 内容 grep、读文件、上下文打包、CLI、精简 MCP、dry-run/审计/50 步撤销 | ✅ |
| 深水区 | 代码结构 outline、项目概览、文件去重/空间分析、MFT 直读、多标签 | 规划中 |

## 开发

```powershell
tauri dev / tauri build
cargo check --offline
cargo test --offline
```

前端纯静态 HTML/CSS/JS，无构建步骤。

## 架构

```
src/                  前端
src-tauri/src/
  main.rs / fsx.rs / drives.rs / index.rs / query.rs / pinyin.rs（内置码表）
  content.rs          内容全文检索、按行读文件
  stream.rs           本地 Range 流服务
  ops.rs              批量传输、进度、冲突、50 步撤销
  audit.rs            操作审计
  settings.rs / admin.rs
  api.rs              本机 HTTP API
  mcp.rs              MCP stdio server（--mcp，9 个工具）
  cli.rs              CLI（--search/--grep/--context/...）
```

## 设计

- 档案铜 `#B0713F`（暗色 `#CF9257`），Segoe UI Variable，Mica
- 选中态：铜色底 + 左侧 2px notch，三处视图统一
- 性能：Win32 一次取全元数据、倒排桶无逐记录 HashSet、查询最短桶+二分、虚拟滚动
