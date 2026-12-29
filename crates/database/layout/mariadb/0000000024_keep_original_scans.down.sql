ALTER TABLE IF EXISTS `depaper_scan_parts` DROP FOREIGN KEY IF EXISTS `fk_depaper_scan_parts_source_id`;
ALTER TABLE IF EXISTS `depaper_scan_parts` DROP FOREIGN KEY IF EXISTS `fk_depaper_scan_parts_task_id`;
ALTER TABLE IF EXISTS `depaper_scan_sources` DROP FOREIGN KEY IF EXISTS `fk_depaper_scan_sources_sender_id`;
ALTER TABLE IF EXISTS `depaper_scan_sources` DROP FOREIGN KEY IF EXISTS `fk_depaper_scan_sources_task_id`;
DROP TABLE IF EXISTS `depaper_scan_parts`;
DROP TABLE IF EXISTS `depaper_scan_sources`;
