"""重新生成 src/pinyin_table.bin（仅开发时需要，构建不跑）。

数据源：mozillazg/pinyin-data（pinyin.txt，CC BY-SA 3.0）。
把常用汉字的首个读音转成无声调 ASCII，按码位 U+4E00..U+9FA5
每 8 字节一格写入二进制表，编译期由 include_bytes! 嵌入。

用法：python tools/gen_pinyin.py pinyin.txt
"""
import re
import sys
import unicodedata
from pathlib import Path

START, END, WIDTH = 0x4E00, 0x9FA5, 8
src = Path(sys.argv[1] if len(sys.argv) > 1 else "pinyin.txt")
out = Path(__file__).resolve().parent.parent / "src" / "pinyin_table.bin"


def ascii_pinyin(s: str) -> str:
    s = unicodedata.normalize("NFD", s.strip().lower())
    s = "".join(c for c in s if not unicodedata.combining(c))
    return re.sub(r"[^a-z0-9]", "", s)


table = bytearray((END - START + 1) * WIDTH)
for line in src.open(encoding="utf-8"):
    m = re.match(r"U\+([0-9A-Fa-f]+):\s*([^#]+)", line)
    if not m:
        continue
    cp = int(m.group(1), 16)
    if START <= cp <= END:
        p = ascii_pinyin(m.group(2).split(",")[0])[: WIDTH - 1]
        if p:
            off = (cp - START) * WIDTH
            table[off : off + len(p)] = p.encode("ascii")

out.write_bytes(table)
print(f"wrote {out} ({len(table)} bytes)")
