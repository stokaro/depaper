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
  "archive_checksum" TEXT,
  "has_own_thumbnail" INTEGER NOT NULL DEFAULT 0,
  "has_followed_path" INTEGER NOT NULL DEFAULT 0,
  "lost_files" TEXT,
  "loss_is_known" INTEGER NOT NULL DEFAULT 0,
  "original_path_key" BIGINT,
  "archive_path_key" BIGINT
);
INSERT INTO "new_depaper_document_files" ("id", "document_id", "version_number", "version_label", "added_at", "deleted_at", "mime_type", "checksum", "page_count", "original_name", "original_name_fold", "original_path", "archive_path", "archive_checksum", "has_own_thumbnail", "has_followed_path", "lost_files", "loss_is_known", "original_path_key", "archive_path_key") SELECT "id", "document_id", "version_number", "version_label", "added_at", "deleted_at", "mime_type", "checksum", "page_count", "original_name", "original_name_fold", "original_path", "archive_path", "archive_checksum", IFNULL("has_own_thumbnail", 0) AS "has_own_thumbnail", IFNULL("has_followed_path", 0) AS "has_followed_path", "lost_files", IFNULL("loss_is_known", 0) AS "loss_is_known", "original_path_key", "archive_path_key" FROM "depaper_document_files";
DROP TABLE "depaper_document_files";
ALTER TABLE "new_depaper_document_files" RENAME TO "depaper_document_files";
CREATE INDEX "depaper_document_files_original_path_key" ON "depaper_document_files" ("original_path_key");
CREATE INDEX "depaper_document_files_archive_path_key" ON "depaper_document_files" ("archive_path_key");
CREATE INDEX "depaper_document_files_lost_files" ON "depaper_document_files" ("lost_files");
CREATE UNIQUE INDEX "depaper_document_files_version" ON "depaper_document_files" ("document_id", "version_number");
CREATE UNIQUE INDEX "depaper_document_files_original_path" ON "depaper_document_files" ("original_path");
CREATE INDEX "depaper_document_files_deleted" ON "depaper_document_files" ("deleted_at");
CREATE INDEX "depaper_document_files_checksum" ON "depaper_document_files" ("checksum");
CREATE UNIQUE INDEX "depaper_document_files_archive_path" ON "depaper_document_files" ("archive_path");
CREATE INDEX "depaper_document_files_archive_checksum" ON "depaper_document_files" ("archive_checksum");
DROP INDEX "depaper_mails_in_work_due";
DROP INDEX "depaper_mails_in_work_mail";
DROP TABLE "depaper_mails_in_work";
PRAGMA foreign_keys = on;
