#!/usr/bin/env python3
"""Create a small local SQLite database to test QueryForge end-to-end."""
import sqlite3
import sys
from pathlib import Path

path = Path(sys.argv[1] if len(sys.argv) > 1 else "demo.sqlite").resolve()
con = sqlite3.connect(path)
cur = con.cursor()
cur.executescript("""
CREATE TABLE IF NOT EXISTS users (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  email TEXT UNIQUE NOT NULL,
  active INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS orders (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id INTEGER NOT NULL,
  total REAL NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending',
  FOREIGN KEY (user_id) REFERENCES users(id)
);
CREATE VIEW IF NOT EXISTS active_users AS SELECT id, name, email FROM users WHERE active = 1;
""")
cur.executemany(
    "INSERT OR IGNORE INTO users (name, email, active) VALUES (?, ?, ?)",
    [
        ("Ada Lovelace", "ada@example.com", 1),
        ("Grace Hopper", "grace@example.com", 1),
        ("Linus Torvalds", "linus@example.com", 0),
        ("Barbara Liskov", "barbara@example.com", 1),
    ],
)
cur.executemany(
    "INSERT OR IGNORE INTO orders (user_id, total, status) VALUES (?, ?, ?)",
    [(1, 125.50, "paid"), (2, 89.99, "paid"), (3, 45.00, "cancelled"), (4, 210.75, "pending")],
)
con.commit()
con.close()
print(f"Created demo database at {path}")
