CREATE TABLE IF NOT EXISTS `depaper_file_identities` (
  `file_id` BIGINT PRIMARY KEY,
  `original` VARCHAR(80),
  `archive` VARCHAR(80),
  `thumbnail` VARCHAR(80),
  `thumbnail_checksum` VARCHAR(64),
  `old_original_path` VARCHAR(1024),
  `old_archive_path` VARCHAR(1024)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
ALTER TABLE `depaper_document_files` ADD COLUMN IF NOT EXISTS `has_own_thumbnail` BOOLEAN NOT NULL DEFAULT 0;
ALTER TABLE `depaper_document_files` ADD COLUMN IF NOT EXISTS `has_followed_path` BOOLEAN NOT NULL DEFAULT 0;
ALTER TABLE `depaper_document_files` ADD COLUMN IF NOT EXISTS `lost_files` VARCHAR(32);
ALTER TABLE `depaper_document_files` ADD COLUMN IF NOT EXISTS `loss_is_known` BOOLEAN NOT NULL DEFAULT 0;
ALTER TABLE `depaper_installation` ADD COLUMN IF NOT EXISTS `ignored_old_added_at` BIGINT;
ALTER TABLE `depaper_installation` ADD COLUMN IF NOT EXISTS `old_installation_seen` VARCHAR(255);
CREATE INDEX IF NOT EXISTS `depaper_document_files_lost_files` ON `depaper_document_files` (`lost_files`);
ALTER TABLE `depaper_file_identities` ADD CONSTRAINT `fk_depaper_file_identities_file_id` FOREIGN KEY IF NOT EXISTS (`file_id`) REFERENCES `depaper_document_files`(`id`) ON DELETE CASCADE;
