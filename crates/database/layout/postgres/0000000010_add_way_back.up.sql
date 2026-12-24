CREATE TABLE "depaper_file_identities" (
  "file_id" BIGINT PRIMARY KEY NOT NULL,
  "original" VARCHAR(80),
  "archive" VARCHAR(80),
  "thumbnail" VARCHAR(80),
  "thumbnail_checksum" VARCHAR(64),
  "old_original_path" VARCHAR(1024),
  "old_archive_path" VARCHAR(1024)
);
ALTER TABLE "depaper_document_files" ADD COLUMN "has_own_thumbnail" BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE "depaper_document_files" ADD COLUMN "has_followed_path" BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE "depaper_document_files" ADD COLUMN "lost_files" VARCHAR(32);
ALTER TABLE "depaper_document_files" ADD COLUMN "loss_is_known" BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE "depaper_installation" ADD COLUMN "ignored_old_added_at" BIGINT;
ALTER TABLE "depaper_installation" ADD COLUMN "old_installation_seen" VARCHAR(255);
CREATE INDEX "depaper_document_files_lost_files" ON "depaper_document_files" ("lost_files");
ALTER TABLE "depaper_file_identities" ADD CONSTRAINT "fk_depaper_file_identities_file_id" FOREIGN KEY ("file_id") REFERENCES "depaper_document_files"("id") ON DELETE CASCADE;
