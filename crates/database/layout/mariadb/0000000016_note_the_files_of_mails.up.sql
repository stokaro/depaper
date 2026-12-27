ALTER TABLE `depaper_mails_in_work` ADD COLUMN IF NOT EXISTS `choice` VARCHAR(64);
ALTER TABLE `depaper_mails_in_work` ADD COLUMN IF NOT EXISTS `stored_files` LONGTEXT;
ALTER TABLE `depaper_mails_in_work` ADD COLUMN IF NOT EXISTS `failing_since` BIGINT;
