//! 拼音匹配用的轻量码表：开发期由 pinyin-data 生成，编译期以字节嵌入，
//! 不依赖任何需要联网拉取的 crate。覆盖 CJK 基本区 U+4E00..U+9FA5。
//! 每个码位固定 8 字节，前若干字节是无声调全拼（ü 记作 u），其余补 0。

const START: u32 = 0x4E00;
const END: u32 = 0x9FA5;
const WIDTH: usize = 8;
static TABLE: &[u8] = include_bytes!("pinyin_table.bin");

/// 单个汉字的无声调全拼；不认识的字符返回 None
pub fn syllable(c: char) -> Option<&'static str> {
    let u = c as u32;
    if u < START || u > END {
        return None;
    }
    let off = ((u - START) as usize) * WIDTH;
    let bytes = &TABLE[off..off + WIDTH];
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(WIDTH);
    if len == 0 {
        return None;
    }
    std::str::from_utf8(&bytes[..len]).ok()
}

/// 把混合文件名转成 (全拼, 首字母)。例：「2024年度报告.pdf」→ ("2024niandubaogao.pdf", "2024ndbgpdf")
/// 纯 ASCII / 纯拉丁名字返回空串，省掉索引期的分配。
pub fn romanize(name: &str) -> (String, String) {
    // 绝大多数文件名是纯 ASCII / 拉丁：先扫一遍，避免两次无用的 String 分配
    if !name.chars().any(|c| syllable(c).is_some()) {
        return (String::new(), String::new());
    }
    let mut full = String::with_capacity(name.len() * 2);
    let mut head = String::with_capacity(name.len());
    let mut has_han = false;
    for c in name.chars() {
        if let Some(p) = syllable(c) {
            full.push_str(p);
            head.push(p.as_bytes()[0] as char);
            has_han = true;
        } else if c.is_ascii_alphanumeric() {
            full.push(c.to_ascii_lowercase());
            head.push(c.to_ascii_lowercase());
        }
    }
    if !has_han {
        return (String::new(), String::new());
    }
    (full, head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        assert_eq!(syllable('报'), Some("bao"));
        assert_eq!(syllable('告'), Some("gao"));
        assert_eq!(romanize("报告"), ("baogao".into(), "bg".into()));
        assert_eq!(romanize("README"), (String::new(), String::new()));
    }
}
