ALTER TABLE IF EXISTS `depaper_upload_keys` DROP FOREIGN KEY IF EXISTS `fk_depaper_upload_keys_task_id`;
ALTER TABLE IF EXISTS `depaper_upload_keys` DROP FOREIGN KEY IF EXISTS `fk_depaper_upload_keys_user_id`;
DROP TABLE IF EXISTS `depaper_upload_keys`;
