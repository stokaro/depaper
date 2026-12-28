CREATE TABLE IF NOT EXISTS `depaper_unfinished_bundle_files` (
  `path` VARCHAR(512) PRIMARY KEY,
  `file_checksum` VARCHAR(64) NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
ALTER TABLE `depaper_share_link_bundles` ADD COLUMN IF NOT EXISTS `packing` BIGINT NOT NULL DEFAULT 0;
ALTER TABLE `depaper_share_link_bundles` ADD COLUMN IF NOT EXISTS `file_checksum` VARCHAR(64);
ALTER TABLE `depaper_share_link_bundles` ADD COLUMN IF NOT EXISTS `packed_files` LONGTEXT;
