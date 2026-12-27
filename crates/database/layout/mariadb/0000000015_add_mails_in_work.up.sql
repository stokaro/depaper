CREATE TABLE IF NOT EXISTS `depaper_mails_in_work` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `rule_id` BIGINT NOT NULL,
  `folder` VARCHAR(256) NOT NULL,
  `uid` BIGINT NOT NULL,
  `uid_validity` BIGINT NOT NULL,
  `letter_key` VARCHAR(64) NOT NULL,
  `subject` VARCHAR(256) NOT NULL,
  `received_at` BIGINT NOT NULL,
  `size` BIGINT NOT NULL,
  `imports_left` LONGTEXT NOT NULL,
  `lost_files` LONGTEXT,
  `error` LONGTEXT,
  `due_since` BIGINT,
  `created_at` BIGINT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
ALTER TABLE `depaper_document_files` ADD COLUMN IF NOT EXISTS `mail_layout` INTEGER;
CREATE INDEX IF NOT EXISTS `depaper_mails_in_work_due` ON `depaper_mails_in_work` (`due_since`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_mails_in_work_mail` ON `depaper_mails_in_work` (`rule_id`, `folder`, `uid`, `uid_validity`);
ALTER TABLE `depaper_mails_in_work` ADD CONSTRAINT `fk_depaper_mails_in_work_rule_id` FOREIGN KEY IF NOT EXISTS (`rule_id`) REFERENCES `depaper_mail_rules`(`id`) ON DELETE CASCADE;
