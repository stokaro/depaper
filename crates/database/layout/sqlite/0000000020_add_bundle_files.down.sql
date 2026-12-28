PRAGMA foreign_keys = off;
CREATE TABLE "new_depaper_share_link_bundles" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "slug" TEXT NOT NULL,
  "file_version" TEXT NOT NULL,
  "created_at" BIGINT NOT NULL,
  "expires_at" BIGINT,
  "status" TEXT NOT NULL,
  "size_bytes" BIGINT,
  "last_error" TEXT,
  "file_path" TEXT,
  "built_at" BIGINT,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_share_link_bundles_owner_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL ON UPDATE NO ACTION
);
INSERT INTO sqlite_sequence (name, seq) SELECT 'new_depaper_share_link_bundles', seq FROM sqlite_sequence WHERE name = 'depaper_share_link_bundles';
INSERT INTO "new_depaper_share_link_bundles" ("id", "slug", "file_version", "created_at", "expires_at", "status", "size_bytes", "last_error", "file_path", "built_at", "owner_id") SELECT "id", "slug", "file_version", "created_at", "expires_at", "status", "size_bytes", "last_error", "file_path", "built_at", "owner_id" FROM "depaper_share_link_bundles";
DROP TABLE "depaper_share_link_bundles";
ALTER TABLE "new_depaper_share_link_bundles" RENAME TO "depaper_share_link_bundles";
CREATE UNIQUE INDEX "depaper_share_link_bundles_slug" ON "depaper_share_link_bundles" ("slug");
CREATE INDEX "depaper_share_link_bundles_owner" ON "depaper_share_link_bundles" ("owner_id");
CREATE INDEX "depaper_share_link_bundles_expires" ON "depaper_share_link_bundles" ("expires_at");
DROP TABLE "depaper_unfinished_bundle_files";
PRAGMA foreign_keys = on;
