//! 项目级洞察：代码结构、项目概览、重复文件、空间占用。
//! 这是「给 AI 的上下文层」，不是另一套文件 CRUD；纯标准库，无联网依赖。

use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::hash::Hasher;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    pub kind: String,
    pub name: String,
    pub line: usize,
    pub signature: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Outline {
    pub path: String,
    pub language: String,
    pub total_lines: usize,
    pub symbols: Vec<Symbol>,
    pub imports: Vec<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LangStat {
    pub language: String,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProjectScan {
    pub dir: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub languages: Vec<LangStat>,
    pub top_dirs: Vec<String>,
    pub key_files: Vec<String>,
    pub readme_preview: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub hash: String,
    pub size: u64,
    pub files: Vec<String>,
    pub wasted_bytes: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DirUsage {
    pub path: String,
    pub files: usize,
    pub bytes: u64,
}

#[tauri::command]
pub fn outline_command(path: String) -> Result<Outline, String> {
    outline(Path::new(&path))
}

#[tauri::command]
pub fn project_scan_command(dir: String, max_files: Option<usize>) -> ProjectScan {
    project_scan(Path::new(&dir), max_files.unwrap_or(3000))
}

#[tauri::command]
pub fn dedupe_command(dir: String, min_size: Option<u64>) -> Vec<DuplicateGroup> {
    dedupe(Path::new(&dir), 3000, min_size.unwrap_or(64 * 1024))
}

#[tauri::command]
pub fn space_command(dir: String) -> Vec<DirUsage> {
    space(Path::new(&dir), 3000)
}

fn language_of(ext: &str) -> &'static str {
    match ext {
        "rs" => "Rust",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "ts" | "tsx" => "TypeScript",
        "py" => "Python",
        "go" => "Go",
        "c" => "C",
        "cpp" | "cc" | "cxx" | "hpp" => "C++",
        "h" => "C/C++ Header",
        "java" => "Java",
        "cs" => "C#",
        "php" => "PHP",
        "rb" => "Ruby",
        "swift" => "Swift",
        "kt" | "kts" => "Kotlin",
        "sql" => "SQL",
        "css" | "scss" => "CSS",
        "html" | "htm" => "HTML",
        "json" | "toml" | "yaml" | "yml" | "ini" => "Config",
        "md" | "txt" => "Docs",
        "" => "Other",
        _ => "Other",
    }
}

fn skip_dir(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "target" | "node_modules" | ".git" | "dist" | "build" | "debug" | "release" | ".vs" | "__pycache__" | "venv"
    )
}

fn ext_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn ident_after(s: &str) -> String {
    let s = s.trim_start();
    let mut end = 0;
    for (i, c) in s.char_indices() {
        if c.is_ascii_alphanumeric() || c == '_' {
            end = i + c.len_utf8();
        } else {
            break;
        }
    }
    s[..end].to_string()
}

fn trim_modifiers(s: &str) -> &str {
    let mut out = s.trim();
    loop {
        let next = [
            "pub(crate) ", "pub(super) ", "pub ", "export ", "default ", "async ", "public ",
            "private ", "protected ", "static ", "abstract ", "final ", "virtual ", "override ",
        ]
        .iter()
        .find_map(|p| out.strip_prefix(p).map(str::trim_start));
        match next {
            Some(n) => out = n,
            None => return out,
        }
    }
}

/// 提取函数/类/结构体/导入等结构，给 AI 一张「地图」而不是整坨源码
pub fn outline(path: &Path) -> Result<Outline, String> {
    let bytes = fs::read(path).map_err(|e| format!("读不了文件：{e}"))?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("文件太大，不适合做结构分析".into());
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let ext = ext_of(path);
    let mut symbols = Vec::new();
    let mut imports = Vec::new();

    const PATTERNS: &[(&str, &str)] = &[
        ("fn ", "function"),
        ("func ", "function"),
        ("def ", "function"),
        ("function ", "function"),
        ("struct ", "struct"),
        ("enum ", "enum"),
        ("trait ", "trait"),
        ("impl ", "impl"),
        ("mod ", "module"),
        ("class ", "class"),
        ("interface ", "interface"),
        ("type ", "type"),
        ("const ", "const"),
    ];

    for (i, raw) in lines.iter().enumerate() {
        let trimmed = raw.trim();
        let is_import = trimmed.starts_with("use ")
            || trimmed.starts_with("import ")
            || trimmed.starts_with("from ")
            || trimmed.starts_with("#include")
            || trimmed.starts_with("require(")
            || trimmed.starts_with("pub use ");
        if is_import {
            imports.push(trimmed.chars().take(200).collect());
            continue;
        }
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
            continue;
        }
        let body = trim_modifiers(trimmed);
        for (prefix, kind) in PATTERNS {
            if let Some(rest) = body.strip_prefix(prefix) {
                let name = ident_after(rest);
                if name.is_empty() { continue; }
                // 只认真正的声明行：后面通常跟 ( { < : 或空白结束
                let after = rest[ident_after(rest).len()..].trim_start();
                if !after.is_empty() && !after.starts_with(['(', '<', '{', ':', '=']) { continue; }
                symbols.push(Symbol {
                    kind: (*kind).to_string(),
                    name,
                    line: i + 1,
                    signature: trimmed.chars().take(200).collect(),
                });
                break;
            }
        }
    }

    Ok(Outline {
        path: path.to_string_lossy().into_owned(),
        language: language_of(&ext).to_string(),
        total_lines: lines.len(),
        symbols,
        imports,
    })
}

fn walk_files<F: FnMut(&Path)>(root: &Path, max_files: usize, visit: &mut F) -> usize {
    let mut stack = vec![root.to_path_buf()];
    let mut count = 0;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for item in rd.flatten() {
            let p = item.path();
            if p.is_dir() {
                let name = item.file_name().to_string_lossy().to_lowercase();
                if !skip_dir(&name) { stack.push(p); }
            } else if p.is_file() {
                if count >= max_files { return count; }
                count += 1;
                visit(&p);
            }
        }
    }
    count
}

/// 一页式项目概览：文件数、语言分布、顶层目录、关键文件、README 摘要
pub fn project_scan(dir: &Path, max_files: usize) -> ProjectScan {
    let mut languages: HashMap<String, (usize, u64)> = HashMap::new();
    let mut top_dirs: HashMap<String, (usize, u64)> = HashMap::new();
    let mut key_files: Vec<String> = Vec::new();
    let mut readme: Option<String> = None;
    let mut total_bytes = 0u64;

    let scanned = walk_files(dir, max_files, &mut |p| {
        let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        total_bytes += size;
        let lang = language_of(&ext_of(p));
        let e = languages.entry(lang.to_string()).or_default();
        e.0 += 1;
        e.1 += size;

        if let Ok(rel) = p.strip_prefix(dir) {
            let first = rel.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned());
            if let Some(f) = first {
                let e = top_dirs.entry(f).or_default();
                e.0 += 1;
                e.1 += size;
            }
        }
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if matches!(
            name.as_str(),
            "readme" | "readme.md" | "readme.txt" | "cargo.toml" | "package.json"
            | "pyproject.toml" | "go.mod" | "pom.xml" | "build.gradle" | "makefile"
            | "cmakelists.txt" | "requirements.txt" | "dockerfile"
        ) || name.ends_with(".sln") {
            let content = fs::read_to_string(p).ok();
            if let Some(ref s) = content {
                key_files.push(format!("{} ({})", p.display(), s.lines().count()));
            }
            if readme.is_none() && name.starts_with("readme") {
                if let Some(s) = content {
                    readme = Some(s.lines().take(60).collect::<Vec<_>>().join("\n"));
                }
            }
        }
    });

    let mut langs: Vec<LangStat> = languages
        .into_iter()
        .map(|(language, (files, bytes))| LangStat { language, files, bytes })
        .collect();
    langs.sort_by(|a, b| b.files.cmp(&a.files));

    let mut dirs: Vec<String> = top_dirs
        .into_iter()
        .map(|(name, (files, bytes))| format!("{name} — {files} 个文件 / {bytes} B"))
        .collect();
    dirs.sort_by(|a, b| b.cmp(a));

    ProjectScan {
        dir: dir.to_string_lossy().into_owned(),
        file_count: scanned,
        total_bytes,
        languages: langs,
        top_dirs: dirs.into_iter().take(30).collect(),
        key_files,
        readme_preview: readme,
    }
}

fn file_hash(path: &Path) -> Option<u64> {
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut buf = [0u8; 128 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 { break; }
        hasher.write(&buf[..n]);
    }
    Some(hasher.finish())
}

/// 按大小分组再算哈希，找重复文件；默认忽略小于 64KB 的零碎文件
pub fn dedupe(dir: &Path, max_files: usize, min_size: u64) -> Vec<DuplicateGroup> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    walk_files(dir, max_files, &mut |p| {
        if let Ok(meta) = fs::metadata(p) {
            if meta.len() >= min_size && meta.len() > 0 {
                by_size.entry(meta.len()).or_default().push(p.to_path_buf());
            }
        }
    });
    let mut groups = Vec::new();
    for (size, paths) in by_size {
        if paths.len() < 2 { continue; }
        let mut by_hash: HashMap<u64, Vec<String>> = HashMap::new();
        for p in paths {
            if let Some(h) = file_hash(&p) {
                by_hash.entry(h).or_default().push(p.to_string_lossy().into_owned());
            }
        }
        for (hash, files) in by_hash {
            if files.len() > 1 {
                groups.push(DuplicateGroup {
                    hash: format!("{hash:016x}"),
                    wasted_bytes: size * (files.len() as u64 - 1),
                    size,
                    files,
                });
            }
        }
    }
    groups.sort_by(|a, b| b.wasted_bytes.cmp(&a.wasted_bytes));
    groups.truncate(20);
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crate_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn outline_own_source() {
        let file = crate_dir().join("src").join("insight.rs");
        let o = outline(&file).unwrap();
        assert_eq!(o.language, "Rust");
        assert!(o.symbols.iter().any(|s| s.name == "outline"));
        assert!(o.imports.iter().any(|i| i.contains("use ")));
    }

    #[test]
    fn project_and_space() {
        let dir = crate_dir().join("src");
        let p = project_scan(&dir, 200);
        assert!(p.file_count > 0);
        assert!(p.languages.iter().any(|l| l.language == "Rust"));
        let usage = space(&dir, 200);
        assert!(!usage.is_empty());
    }
}

/// 按顶层子目录统计占用，给「帮我清理空间」任务用
pub fn space(dir: &Path, max_files: usize) -> Vec<DirUsage> {
    let mut map: HashMap<String, (usize, u64)> = HashMap::new();
    walk_files(dir, max_files, &mut |p| {
        let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let key = p
            .strip_prefix(dir)
            .ok()
            .and_then(|rel| rel.components().next())
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_else(|| ".".into());
        let e = map.entry(key).or_default();
        e.0 += 1;
        e.1 += size;
    });
    let mut out: Vec<DirUsage> = map
        .into_iter()
        .map(|(path, (files, bytes))| DirUsage { path, files, bytes })
        .collect();
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    out.truncate(30);
    out
}
