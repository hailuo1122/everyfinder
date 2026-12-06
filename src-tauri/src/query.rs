//! EveryFinder 查询引擎（P2）
//!
//! 语法：
//! - 普通词：不区分大小写的子串匹配，多词为 AND
//! - "完整短语"：含空格的子串匹配
//! - ext:pdf / ext:.pdf：扩展名过滤
//! - size:>10mb、size:<1gb、size:500kb：大小过滤（> < 缺省为 ≥）
//!
//! 排序：命中位置越靠前分越高；词首命中（前面是分隔符或串首）加分；
//! 文件夹轻微加分；同分按修改时间倒序。

use crate::index::{Rec, SearchIndex};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: i64,
}

enum Term {
    Word(String),
    Ext(String),
    SizeGt(u64),
    SizeLt(u64),
}

pub fn search(ix: &SearchIndex, q: &str, limit: usize) -> Vec<Hit> {
    let terms = parse_query(q);
    if terms.is_empty() {
        return Vec::new();
    }

    // 候选集：文本的每个字符都有一条倒排桶，取交集即得「包含全部字符」的记录，
    // 再叠加拼音桶；最后统一由 score() 验证是否真的连续命中。
    let mut candidates: Vec<u32> = Vec::new();
    let mut has_word = false;
    for t in &terms {
        if let Term::Word(w) = t {
            has_word = true;
            candidates.extend(bucket_ids(&ix.buckets, w));
            if w.is_ascii() {
                candidates.extend(bucket_ids(&ix.py_buckets, w));
            }
        }
    }
    let ids: Vec<u32> = if has_word {
        candidates.sort_unstable();
        candidates.dedup();
        candidates
    } else {
        (0..ix.records.len() as u32).collect()
    };

    let mut scored: Vec<(i64, i64, u32)> = Vec::new();
    for id in ids {
        let r = &ix.records[id as usize];
        match score(ix, r, &terms) {
            Some(s) => scored.push((s, r.mtime, id)),
            None => {}
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, _, id)| {
            let r = &ix.records[id as usize];
            Hit {
                name: r.name.clone(),
                path: ix.path_of(r),
                is_dir: r.is_dir,
                size: r.size,
                modified: r.mtime,
            }
        })
        .collect()
}

fn score(ix: &SearchIndex, r: &Rec, terms: &[Term]) -> Option<i64> {
    let mut total: i64 = 0;
    for t in terms {
        match t {
            Term::Word(w) => {
                let lw = w.as_str();
                let mut best: Option<i64> = None;
                // 1) 原名子串（汉字直接搜）
                if let Some(pos) = r.lname.find(&lw) {
                    let mut s = 1000i64 - (pos as i64).min(900);
                    if word_start(&r.lname, pos) {
                        s += 150;
                    }
                    best = Some(s);
                }
                // 2) 拼音全拼 / 首字母串（只接受 ASCII 查询词）
                if lw.is_ascii() {
                    if let Some(pos) = r.py_full.find(&lw) {
                        let s = 860i64 - (pos as i64).min(600) / 2 + if pos == 0 { 100 } else { 0 };
                        if best.map(|b| s > b).unwrap_or(true) { best = Some(s); }
                    }
                    if let Some(pos) = r.py_head.find(&lw) {
                        let s = 820i64 - (pos as i64).min(40) * 8 + if pos == 0 { 100 } else { 0 };
                        if best.map(|b| s > b).unwrap_or(true) { best = Some(s); }
                    }
                }
                match best {
                    Some(s) => total += s,
                    None => return None,
                }
            }
            Term::Ext(e) => {
                let name_lower = r.name.to_lowercase();
                let matched = name_lower.rsplit_once('.').map(|(_, ext)| ext == *e).unwrap_or(false);
                if !matched {
                    return None;
                }
            }
            Term::SizeGt(n) => {
                if r.size < *n {
                    return None;
                }
            }
            Term::SizeLt(n) => {
                if r.size >= *n {
                    return None;
                }
            }
        }
    }
    let _ = ix;
    if r.is_dir {
        total += 60;
    }
    Some(total)
}

/// 取「文本中每个字符的倒排桶」的交集。
/// 选最短的桶做基础、其余桶二分查找，避免把几十万个 id 倒进 HashSet 再 retain。
/// 桶内 id 按加入顺序递增。
fn bucket_ids(buckets: &HashMap<u32, Vec<u32>>, text: &str) -> Vec<u32> {
    let mut chars: Vec<char> = text.chars().collect();
    chars.sort_unstable();
    chars.dedup();
    let mut shortest: Option<&Vec<u32>> = None;
    for c in &chars {
        let Some(v) = buckets.get(&(*c as u32)) else { return Vec::new() };
        if shortest.map(|b| v.len() < b.len()).unwrap_or(true) {
            shortest = Some(v);
        }
    }
    let Some(base) = shortest else { return Vec::new() };
    base.iter()
        .copied()
        .filter(|id| {
            chars.iter().all(|c| {
                buckets
                    .get(&(*c as u32))
                    .unwrap()
                    .binary_search(id)
                    .is_ok()
            })
        })
        .collect()
}

/// 命中位置前面是串首或分隔符 → 词首命中
fn word_start(s: &str, pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    s[..pos]
        .chars()
        .next_back()
        .map(|c| matches!(c, ' ' | '_' | '-' | '.' | '(' | '[' | '\\' | '/'))
        .unwrap_or(true)
}

fn parse_query(q: &str) -> Vec<Term> {
    let mut terms = Vec::new();
    for tok in tokenize(q) {
        let lower = tok.to_lowercase();
        if let Some(e) = lower.strip_prefix("ext:") {
            let e = e.trim_matches('"').trim_start_matches('.').to_string();
            if !e.is_empty() {
                terms.push(Term::Ext(e));
            }
        } else if let Some(s) = lower.strip_prefix("size:") {
            let s = s.trim();
            if let Some(n) = s.strip_prefix('>') {
                terms.push(Term::SizeGt(parse_size(n)));
            } else if let Some(n) = s.strip_prefix('<') {
                terms.push(Term::SizeLt(parse_size(n)));
            } else {
                terms.push(Term::SizeGt(parse_size(s)));
            }
        } else {
            // 引号包裹的是短语，去掉引号后作为整体子串；小写化只做一次
            let w = tok.trim_matches('"').to_lowercase();
            if !w.trim().is_empty() {
                terms.push(Term::Word(w));
            }
        }
    }
    terms
}

/// 按空白分词，引号内的内容视为一个词
fn tokenize(q: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for c in q.chars() {
        if c == '"' {
            in_quotes = !in_quotes;
            cur.push(c);
        } else if c.is_whitespace() && !in_quotes {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{Rec, SearchIndex};

    fn fixture() -> SearchIndex {
        let mut ix = SearchIndex::new();
        ix.dir_paths.push("C:\\".into());
        for name in ["年度报告.pdf", "备忘录.txt"] {
            let (py_full, py_head) = crate::pinyin::romanize(name);
            ix.add_rec(Rec {
                parent: 0,
                lname: name.to_lowercase(),
                py_full,
                py_head,
                name: name.into(),
                is_dir: false,
                size: 1024,
                mtime: 0,
            });
        }
        ix
    }

    #[test]
    fn pinyin_and_direct() {
        let ix = fixture();
        for q in ["报告", "baogao", "bg", "ndbg"] {
            let hits = search(&ix, q, 10);
            assert_eq!(hits.first().map(|h| h.name.as_str()), Some("年度报告.pdf"), "query={q}");
        }
        assert!(search(&ix, "不存在的词", 10).is_empty());
    }
}

/// "10mb" / "1.5gb" / "500kb" / "2t" → 字节数
fn parse_size(s: &str) -> u64 {
    let s = s.trim().to_lowercase();
    let num_end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (num_s, unit) = s.split_at(num_end);
    let n: f64 = num_s.parse().unwrap_or(0.0);
    let mult: f64 = match unit.trim() {
        "" | "b" => 1.0,
        "k" | "kb" => 1024.0,
        "m" | "mb" => 1024.0f64.powi(2),
        "g" | "gb" => 1024.0f64.powi(3),
        "t" | "tb" => 1024.0f64.powi(4),
        _ => 1.0,
    };
    (n * mult) as u64
}