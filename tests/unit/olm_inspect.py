"""Read-only positive SQLite evidence for the opt-in real Olm fixture."""
import json
from pathlib import Path
import sqlite3
import sys

path = Path(sys.argv[1])
assert path.is_file(), "fixture database is missing"
needles = [value.encode() for value in json.load(sys.stdin)]
db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
db.row_factory = sqlite3.Row
tables = {row[0] for row in db.execute("SELECT name FROM sqlite_master WHERE type='table'")}
assert {"lnex_to_device", "lnex_receipts", "dm_messages"} <= tables
for table in tables:
    # Inspect real row values, including WAL-visible values and legacy DM tables.
    escaped = table.replace('"', '""')
    for row in db.execute(f'SELECT * FROM "{escaped}"'):
        for value in row:
            data = value.encode() if isinstance(value, str) else value
            if isinstance(data, bytes):
                assert all(needle not in data for needle in needles), "plaintext in database row"

def rows(table):
    return [{key: value.hex() if isinstance(value, bytes) else value
             for key, value in dict(row).items()}
            for row in db.execute(f"SELECT * FROM {table}")]

print(json.dumps({"queue": rows("lnex_to_device"), "receipts": rows("lnex_receipts")}))
