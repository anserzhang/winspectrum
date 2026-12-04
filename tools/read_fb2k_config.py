"""读 foobar2000 配置库，列出与输出设备相关的配置项。"""

import sqlite3
from pathlib import Path

db = Path(r"C:\Users\Anser\AppData\Roaming\foobar2000-v2\config.sqlite")
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
tables = [r[0] for r in con.execute("select name from sqlite_master where type='table'")]
print("tables:", tables)
for t in tables:
    try:
        cols = [c[1] for c in con.execute(f"PRAGMA table_info({t})")]
        rows = con.execute(f"select * from {t}").fetchall()
    except Exception as e:
        print(t, "ERR", e)
        continue
    print(f"--- {t} ({cols}) rows={len(rows)}")
    for r in rows:
        s = " | ".join(str(v)[:160] for v in r)
        low = s.lower()
        if any(k in low for k in ("device", "output", "dsp", "wasapi", "asio", "endpoint")):
            print("   *", s)
