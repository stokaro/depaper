ALTER TABLE `depaper_document_files` ADD COLUMN IF NOT EXISTS `original_path_key` BIGINT;
ALTER TABLE `depaper_document_files` ADD COLUMN IF NOT EXISTS `archive_path_key` BIGINT;
CREATE INDEX IF NOT EXISTS `depaper_document_files_archive_path_key` ON `depaper_document_files` (`archive_path_key`);
CREATE INDEX IF NOT EXISTS `depaper_document_files_original_path_key` ON `depaper_document_files` (`original_path_key`);
