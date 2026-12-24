CREATE TABLE "depaper_file_identities" (
  "file_id" INTEGER PRIMARY KEY CONSTRAINT "fk_depaper_file_identities_file_id" REFERENCES "depaper_document_files" ("id") ON DELETE CASCADE,
  "original" TEXT,
  "archive" TEXT,
  "thumbnail" TEXT,
  "thumbnail_checksum" TEXT,
  "old_original_path" TEXT,
  "old_archive_path" TEXT
);
ALTER TABLE "depaper_document_files" ADD COLUMN "has_own_thumbnail" INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "depaper_document_files" ADD COLUMN "has_followed_path" INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "depaper_document_files" ADD COLUMN "lost_files" TEXT;
ALTER TABLE "depaper_document_files" ADD COLUMN "loss_is_known" INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "depaper_installation" ADD COLUMN "ignored_old_added_at" BIGINT;
ALTER TABLE "depaper_installation" ADD COLUMN "old_installation_seen" TEXT;
CREATE INDEX "depaper_document_files_lost_files" ON "depaper_document_files" ("lost_files");
