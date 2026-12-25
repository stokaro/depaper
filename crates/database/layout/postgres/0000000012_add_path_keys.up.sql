ALTER TABLE "depaper_document_files" ADD COLUMN "original_path_key" BIGINT;
ALTER TABLE "depaper_document_files" ADD COLUMN "archive_path_key" BIGINT;
CREATE INDEX "depaper_document_files_archive_path_key" ON "depaper_document_files" ("archive_path_key");
CREATE INDEX "depaper_document_files_original_path_key" ON "depaper_document_files" ("original_path_key");
