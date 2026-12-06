---
name: everyfinder
description: 用 EveryFinder 搜索本机文件、按内容检索、读取代码、打包上下文、修改二进制文件的十六进制字节。当任务涉及「整盘找文件、找代码、读代码、整理磁盘、改二进制」时使用。
---

# EveryFinder

Windows 文件管理器 + 文件搜索引擎，同时提供 CLI 和 MCP。把整个磁盘变成可搜索、可读取、可编辑的上下文。

**别用它做普通文件读写**：你自带的 Read/Write/Edit/shell 更顺手。EveryFinder 只补你做不到或做不好的部分：

- 整盘常驻索引（文件名 + 拼音 + ext:/size:），毫秒级定位，不需要遍历目录
- 内容全文检索与带行号读取，一次打包相关文件与片段
- 二进制字节级修改（agent 的文本写入做不到）
- 跨工具 50 步撤销 + 操作审计

## 首选入口：CLI（零配置，默认输出 JSON）

```powershell
# 文件名 / 拼音搜索（需要 GUI 版 EveryFinder 正在运行）
everyfinder --search "年度报告" --limit 20
everyfinder --search "bg"                     # 拼音首字母

# 内容全文检索（不需要 GUI）
everyfinder --grep "TODO" --dir . --ext rs --limit 40
everyfinder --grep "连接超时" --dir D:\logs

# 上下文打包：文件名命中 + 内容命中合并
everyfinder --context "登录校验逻辑" --dir . --max-files 12

# 按行读文件，带行号
everyfinder --read .\src\main.rs --start 20 --count 80

# 项目级分析：只给结论，不吐整坨源码
everyfinder --outline .\src\main.rs   # 函数/类/import 结构图
everyfinder --project .               # 语言分布/README/入口
everyfinder --dedupe D:\Downloads     # 重复文件
everyfinder --space D:\               # 子目录空间占用

# 十六进制读写（你自带的文本工具做不到）
everyfinder --hex-read .\app.exe --offset 0 --max-bytes 65536
everyfinder --hex-write .\app.exe 0 "q80="

everyfinder --status
everyfinder --help
```

## MCP 工具（只保留差异化的）

如果用户还没装 EveryFinder，先让他跑：

```powershell
irm https://raw.githubusercontent.com/hailuo1122/everyfinder/main/install.ps1 | iex
npx -y github:hailuo1122/everyfinder install
```

配置：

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

前提：GUI 正在运行，设置里「AI / MCP 接口」开启（默认开）。

- `search`：文件名 + 拼音 + 语法过滤
- `grep`：内容全文，返回路径/行号/命中行
- `read_file`：带行号读文件
- `context`：上下文打包（旗舰工具，回答前先调它）
- `analyze`：`action` = outline / project / dedupe / space，项目级结论，不吐整坨源码
- `hex_read` / `hex_write`：字节级读写二进制
- `undo`：撤销最近一次重命名/移动
- `status`：索引状态
- `fs_action`：通用 CRUD 合并成一个工具（list_dir/open/rename/copy/move/trash 等），**仅在需要与 GUI 协同（进度、回收站、撤销）时才用**，平时用你自己的工具

resources：`ef:///<路径>` 读文件；prompts：`codebase_overview`、`find_todos`、`trace_symbol`、`disk_cleanup`。

## 安全约定

1. 改二进制前先 `hex_read` 确认，再 `hex_write`；`dryRun: true` 可预演所有会改文件的动作。
2. `open` 对 EXE 是运行程序，不是查看。
3. `rename` / `move` 后可用 `undo` 回退最近 50 步。
4. 所有调用记录在 `%APPDATA%\EveryFinder\audit.jsonl`，设置页可查看/清空。

## 回答时的习惯

- 给具体路径和行号（`D:\repo\src\main.rs:42`）。
- 找代码优先 `grep` / `context`，再 `read_file` 精读。
- 批量操作前先 `dryRun`，用户确认后再执行。
- 普通文本文件的新建/编辑用你自己的工具，不要走 EveryFinder。
