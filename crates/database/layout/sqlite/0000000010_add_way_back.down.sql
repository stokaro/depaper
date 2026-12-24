PRAGMA foreign_keys = off;
CREATE TABLE "new_depaper_document_files" (
  "id" INTEGER PRIMARY KEY,
  "document_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_document_files_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE ON UPDATE NO ACTION,
  "version_number" INTEGER NOT NULL,
  "version_label" TEXT,
  "added_at" BIGINT NOT NULL,
  "deleted_at" BIGINT,
  "mime_type" TEXT NOT NULL,
  "checksum" TEXT NOT NULL,
  "page_count" INTEGER,
  "original_name" TEXT,
  "original_name_fold" TEXT,
  "original_path" TEXT,
  "archive_path" TEXT,
  "archive_checksum" TEXT
);
INSERT INTO "new_depaper_document_files" ("id", "document_id", "version_number", "version_label", "added_at", "deleted_at", "mime_type", "checksum", "page_count", "original_name", "original_name_fold", "original_path", "archive_path", "archive_checksum") SELECT "id", "document_id", "version_number", "version_label", "added_at", "deleted_at", "mime_type", "checksum", "page_count", "original_name", "original_name_fold", "original_path", "archive_path", "archive_checksum" FROM "depaper_document_files";
DROP TABLE "depaper_document_files";
ALTER TABLE "new_depaper_document_files" RENAME TO "depaper_document_files";
CREATE UNIQUE INDEX "depaper_document_files_version" ON "depaper_document_files" ("document_id", "version_number");
CREATE UNIQUE INDEX "depaper_document_files_original_path" ON "depaper_document_files" ("original_path");
CREATE INDEX "depaper_document_files_deleted" ON "depaper_document_files" ("deleted_at");
CREATE INDEX "depaper_document_files_checksum" ON "depaper_document_files" ("checksum");
CREATE UNIQUE INDEX "depaper_document_files_archive_path" ON "depaper_document_files" ("archive_path");
CREATE INDEX "depaper_document_files_archive_checksum" ON "depaper_document_files" ("archive_checksum");
CREATE TABLE "new_depaper_installation" (
  "id" BIGINT PRIMARY KEY,
  "uuid" TEXT NOT NULL,
  "created_at" BIGINT NOT NULL,
  "created_by_version" TEXT NOT NULL,
  "takeover" TEXT,
  "takeover_attempt" TEXT,
  "takeover_started_at" BIGINT,
  "takeover_finished_at" BIGINT,
  "last_document_id" BIGINT NOT NULL DEFAULT 0,
  "takeover_last_document_id" BIGINT,
  CONSTRAINT "depaper_installation_id_check" CHECK (id = 1)
);
INSERT INTO "new_depaper_installation" ("id", "uuid", "created_at", "created_by_version", "takeover", "takeover_attempt", "takeover_started_at", "takeover_finished_at", "last_document_id", "takeover_last_document_id") SELECT "id", "uuid", "created_at", "created_by_version", "takeover", "takeover_attempt", "takeover_started_at", "takeover_finished_at", IFNULL("last_document_id", 0) AS "last_document_id", "takeover_last_document_id" FROM "depaper_installation";
DROP TABLE "depaper_installation";
ALTER TABLE "new_depaper_installation" RENAME TO "depaper_installation";
DROP TABLE "depaper_file_identities";
PRAGMA foreign_keys = on;
