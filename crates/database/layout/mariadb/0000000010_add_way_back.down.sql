ALTER TABLE IF EXISTS `depaper_file_identities` DROP FOREIGN KEY IF EXISTS `fk_depaper_file_identities_file_id`;
DROP INDEX IF EXISTS `depaper_document_files_lost_files` ON `depaper_document_files`;
ALTER TABLE IF EXISTS `depaper_document_files` DROP COLUMN IF EXISTS `has_own_thumbnail`;
ALTER TABLE IF EXISTS `depaper_document_files` DROP COLUMN IF EXISTS `has_followed_path`;
ALTER TABLE IF EXISTS `depaper_document_files` DROP COLUMN IF EXISTS `lost_files`;
ALTER TABLE IF EXISTS `depaper_document_files` DROP COLUMN IF EXISTS `loss_is_known`;
ALTER TABLE IF EXISTS `depaper_installation` DROP COLUMN IF EXISTS `ignored_old_added_at`;
ALTER TABLE IF EXISTS `depaper_installation` DROP COLUMN IF EXISTS `old_installation_seen`;
DROP TABLE IF EXISTS `depaper_file_identities`;
