ALTER TABLE IF EXISTS `depaper_share_link_bundles` DROP COLUMN IF EXISTS `packing`;
ALTER TABLE IF EXISTS `depaper_share_link_bundles` DROP COLUMN IF EXISTS `file_checksum`;
ALTER TABLE IF EXISTS `depaper_share_link_bundles` DROP COLUMN IF EXISTS `packed_files`;
DROP TABLE IF EXISTS `depaper_unfinished_bundle_files`;
