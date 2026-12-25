DROP INDEX "depaper_document_files_archive_path_key";
DROP INDEX "depaper_document_files_original_path_key";
ALTER TABLE "depaper_document_files" DROP COLUMN "original_path_key";
ALTER TABLE "depaper_document_files" DROP COLUMN "archive_path_key";
