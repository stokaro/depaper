DROP INDEX IF EXISTS `depaper_document_files_archive_path_key` ON `depaper_document_files`;
DROP INDEX IF EXISTS `depaper_document_files_original_path_key` ON `depaper_document_files`;
ALTER TABLE IF EXISTS `depaper_document_files` DROP COLUMN IF EXISTS `original_path_key`;
ALTER TABLE IF EXISTS `depaper_document_files` DROP COLUMN IF EXISTS `archive_path_key`;
