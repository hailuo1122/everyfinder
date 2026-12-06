#!/usr/bin/env node
/* EveryFinder 的 npx 入口：
   npx -y github:hailuo1122/everyfinder mcp     -> 作为 MCP server 启动
   npx -y github:hailuo1122/everyfinder install -> 安装 GUI + 写入各 harness 的 MCP 配置
   npx -y github:hailuo1122/everyfinder doctor  -> 检查安装状态
*/
const fs = require('fs');
const os = require('os');
const path = require('path');
const { spawn, execFileSync } = require('child_process');

const REPO = 'hailuo1122/everyfinder';
const INSTALL_PS = `irm https://raw.githubusercontent.com/${REPO}/main/install.ps1 | iex`;

function exePath() {
  const candidates = [
    path.join(process.env.LOCALAPPDATA || '', 'EveryFinder', 'everyfinder.exe'),
    path.join(process.env.ProgramFiles || '', 'EveryFinder', 'everyfinder.exe'),
  ].filter(Boolean);
  for (const p of candidates) if (fs.existsSync(p)) return p;
  if (process.platform === 'win32') {
    try {
      const out = execFileSync('where', ['everyfinder.exe'], {
        encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'],
      });
      return out.split(/\r?\n/).find((l) => l.trim())?.trim() || null;
    } catch {}
  }
  return null;
}

function bridgeInfo() {
  const p = path.join(process.env.APPDATA || '', 'EveryFinder', 'bridge.json');
  try { return JSON.parse(fs.readFileSync(p, 'utf8')); } catch { return null; }
}

function runMcp() {
  const exe = exePath();
  if (!exe) {
    console.error('找不到 EveryFinder.exe。先运行：npx -y github:' + REPO + ' install');
    process.exit(1);
  }
  const child = spawn(exe, ['--mcp'], { stdio: 'inherit' });
  child.on('exit', (code) => process.exit(code == null ? 1 : code));
}

function readJson(file) {
  try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch { return null; }
}

function writeConfig(file, make) {
  const dir = path.dirname(file);
  if (!fs.existsSync(dir)) return false;
  let data = readJson(file) || {};
  if (fs.existsSync(file)) fs.copyFileSync(file, file + '.bak');
  data = make(data);
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(file, JSON.stringify(data, null, 2) + '\n');
  return true;
}

function installHarnessConfigs(exe) {
  const home = os.homedir();
  const appdata = process.env.APPDATA || path.join(home, 'AppData', 'Roaming');
  const entry = { command: exe, args: ['--mcp'] };
  const set = (data) => {
    data.mcpServers = data.mcpServers || {};
    data.mcpServers.everyfinder = entry;
    return data;
  };
  const targets = [
    ['Claude Code（当前项目 .mcp.json）', path.join(process.cwd(), '.mcp.json'), set],
    ['Claude Code（全局 ~/.claude.json）', path.join(home, '.claude.json'), set],
    ['Cursor', path.join(home, '.cursor', 'mcp.json'), set],
    ['Windsurf', path.join(home, '.codeium', 'windsurf', 'mcp_config.json'), set],
    ['Gemini CLI', path.join(home, '.gemini', 'settings.json'), set],
    ['Cline', path.join(appdata, 'Code', 'User', 'globalStorage', 'saoudrizwan.claude-dev', 'settings', 'cline_mcp_settings.json'), set],
    ['Continue', path.join(home, '.continue', 'config.json'), (data) => {
      data.mcpServers = Array.isArray(data.mcpServers) ? data.mcpServers : [];
      const i = data.mcpServers.findIndex((s) => s && (s.name === 'everyfinder' || s.command === exe));
      const item = { name: 'everyfinder', ...entry };
      if (i >= 0) data.mcpServers[i] = item; else data.mcpServers.push(item);
      return data;
    }],
  ];
  for (const [name, file, make] of targets) {
    const isProject = file === path.join(process.cwd(), '.mcp.json');
    if (!isProject && !fs.existsSync(path.dirname(file))) {
      console.log(`- ${name}: 未检测到，跳过`);
      continue;
    }
    try {
      if (writeConfig(file, make)) console.log(`✓ ${name}: ${file}`);
    } catch (e) {
      console.log(`✗ ${name}: ${e.message}`);
    }
  }
}

function runInstall() {
  if (process.platform !== 'win32') {
    console.error('EveryFinder 目前只支持 Windows 10/11 x64。');
    process.exit(1);
  }
  let exe = exePath();
  if (!exe) {
    console.log('安装 EveryFinder（portable）…');
    try {
      execFileSync('powershell', [
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', INSTALL_PS,
      ], { stdio: 'inherit' });
    } catch (e) {
      console.error('安装失败：' + e.message);
      process.exit(1);
    }
    exe = exePath();
  } else {
    console.log(`已安装：${exe}`);
  }
  if (!exe) {
    console.error('安装后仍找不到 everyfinder.exe');
    process.exit(1);
  }
  console.log('\n写入各 harness 的 MCP 配置（原文件会备份为 .bak）…');
  installHarnessConfigs(exe);
  console.log('\n完成。请确保 EveryFinder GUI 正在运行，且设置里「AI / MCP 接口」开启。');
}

function runDoctor() {
  const exe = exePath();
  console.log(`可执行文件: ${exe || '未找到'}`);
  const bridge = bridgeInfo();
  console.log(`本地 API: ${bridge ? bridge.port + ' (token ' + String(bridge.token).slice(0, 8) + '…)' : '未就绪（GUI 未运行或接口关闭）'}`);
  console.log(`MCP 启动命令: npx -y github:${REPO} mcp`);
}

const cmd = (process.argv[2] || 'doctor').toLowerCase();
if (cmd === 'mcp') runMcp();
else if (cmd === 'install') runInstall();
else if (cmd === 'doctor') runDoctor();
else {
  console.log(`EveryFinder for AI

用法：
  npx -y github:${REPO} install   安装 GUI 并配置各 harness 的 MCP
  npx -y github:${REPO} mcp      以 MCP server 启动（供 harness 调用）
  npx -y github:${REPO} doctor   检查安装状态
`);
}
