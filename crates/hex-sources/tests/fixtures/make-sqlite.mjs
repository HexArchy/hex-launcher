// Makes the SQLite fixtures of this folder (made-up data only): node make-sqlite.mjs  (node 22+, built-in node:sqlite).
import { DatabaseSync } from 'node:sqlite';
import { copyFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const out = dirname(fileURLToPath(import.meta.url));
const tmp = mkdtempSync(join(tmpdir(), 'hex-fx-'));

// 512-byte pages: inner pages and overflow chains
{
  const db = new DatabaseSync(join(tmp, 'p.db'));
  db.exec('PRAGMA page_size=512; CREATE TABLE t (id INTEGER PRIMARY KEY, txt TEXT, num)');
  const ins = db.prepare('INSERT INTO t VALUES (?, ?, ?)');
  const nums = [-1n, 2.5, 2n ** 40n];   // a BigInt is stored as an integer
  for (let i = 1; i <= 300; i++) ins.run(i, i % 50 === 7 ? `${i}-${'ж'.repeat(2000)}` : `row ${i}`, nums[i - 1] ?? null);
  db.close();
  copyFileSync(join(tmp, 'p.db'), join(out, 'sqlite-pages.db'));
}

// itch: table shapes as butler makes them; copied while open, so the last changes are only in the -wal file
{
  const f = join(tmp, 'butler.db');
  const db = new DatabaseSync(f);
  db.exec(`PRAGMA page_size=1024; PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
    CREATE TABLE "games" ("id" INTEGER NOT NULL, "url" TEXT, "title" TEXT, "short_text" TEXT, "type" TEXT, "classification" TEXT, "cover_url" TEXT, "still_cover_url" TEXT, PRIMARY KEY ("id"));
    CREATE TABLE "install_locations" ("id" TEXT NOT NULL, "path" TEXT, PRIMARY KEY ("id"));
    CREATE TABLE "caves" ("id" TEXT NOT NULL, "game_id" INTEGER, "upload_id" INTEGER, "installed_at" DATETIME, "last_touched_at" DATETIME, "seconds_run" INTEGER, "installed_size" INTEGER,
      "install_location_id" TEXT, "install_folder_name" TEXT, "custom_install_folder" TEXT, "local_seconds_run" INTEGER, "local_last_run_at" DATETIME, PRIMARY KEY ("id"));
    INSERT INTO install_locations VALUES ('loc-1', 'D:/Games/itch');
    INSERT INTO games VALUES
      (1001, 'https://example.itch.io/moss', 'Moss Garden', '', 'default', 'game', 'https://img.itch.zone/anim.gif', 'https://img.itch.zone/still.png'),
      (1002, 'https://example.itch.io/tiles', 'Tile Pack', '', 'default', 'assets', '', ''),
      (1003, 'https://example.itch.io/gone', 'Deleted Folder', '', 'default', 'game', '', ''),
      (1004, 'https://example.itch.io/late', 'Late Install', '', 'default', 'game', 'https://img.itch.zone/late.png', ''),
      (1005, 'https://example.itch.io/seen', 'Only Browsed', '', 'default', 'game', 'https://img.itch.zone/seen.png', '');
    INSERT INTO caves VALUES
      ('aaaaaaaa-0000-4000-8000-000000000001', 1001, 1, '2026-11-01T10:00:00Z', '2026-12-01T12:00:00.5Z', 3600, 52428800, 'loc-1', 'moss-garden', '', 60, NULL),
      ('aaaaaaaa-0000-4000-8000-000000000002', 1001, 2, '2026-10-01T10:00:00Z', '2026-10-02T10:00:00Z', 120, 1048576, 'loc-1', 'moss-garden-demo', '', 0, NULL),
      ('aaaaaaaa-0000-4000-8000-000000000003', 1002, 3, '2026-10-01T10:00:00Z', NULL, 0, 1000, 'loc-1', 'tiles', '', 0, NULL),
      ('aaaaaaaa-0000-4000-8000-000000000004', 1003, 4, '2026-10-01T10:00:00Z', NULL, 0, 1000, 'loc-1', 'gone', '', 0, NULL);
    PRAGMA wal_checkpoint(TRUNCATE);
    UPDATE games SET title = 'Moss Garden (renamed)' WHERE id = 1001;
    INSERT INTO caves VALUES ('aaaaaaaa-0000-4000-8000-000000000005', 1004, 5, '2026-12-02T10:00:00Z', '2026-12-02T10:00:00Z', 0, 2048, '', 'late', 'E:/Elsewhere/late', 0, NULL);`);
  for (const x of ['', '-wal']) copyFileSync(f + x, join(out, 'itch-butler.db' + x));
  db.close();
}

// Amazon Games: only the columns other programs are known to read
{
  const db = new DatabaseSync(join(tmp, 'a.sqlite'));
  db.exec(`PRAGMA page_size=512; CREATE TABLE DbSet (Id TEXT PRIMARY KEY, InstallDirectory TEXT, Installed INTEGER, ProductTitle TEXT);
    INSERT INTO DbSet VALUES
      ('amzn1.adg.product.11111111-aaaa-4000-8000-000000000001', 'D:\\Amazon Games\\Library\\Stone Keep', 1, 'Stone Keep™'),
      ('amzn1.adg.product.11111111-aaaa-4000-8000-000000000002', 'D:\\Amazon Games\\Library\\Removed', 0, 'Removed'),
      ('amzn1.adg.product.11111111-aaaa-4000-8000-000000000003', 'Z:\\gone', 1, 'Other Drive');`);
  db.close();
  copyFileSync(join(tmp, 'a.sqlite'), join(out, 'amazon-GameInstallInfo.sqlite'));
}
rmSync(tmp, { recursive: true });
