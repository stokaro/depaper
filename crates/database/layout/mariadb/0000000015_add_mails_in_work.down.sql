ALTER TABLE IF EXISTS `depaper_document_files` DROP COLUMN IF EXISTS `mail_layout`;
ALTER TABLE IF EXISTS `depaper_mails_in_work` DROP FOREIGN KEY IF EXISTS `fk_depaper_mails_in_work_rule_id`;
DROP TABLE IF EXISTS `depaper_mails_in_work`;
