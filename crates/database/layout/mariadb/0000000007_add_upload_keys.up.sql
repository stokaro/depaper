CREATE TABLE IF NOT EXISTS `depaper_upload_keys` (
  `user_id` BIGINT NOT NULL,
  `idempotency_key` VARCHAR(255) NOT NULL,
  `checksum` VARCHAR(64) NOT NULL,
  `task_id` BIGINT NOT NULL,
  PRIMARY KEY (`user_id`, `idempotency_key`)
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE INDEX IF NOT EXISTS `depaper_upload_keys_task` ON `depaper_upload_keys` (`task_id`);
ALTER TABLE `depaper_upload_keys` ADD CONSTRAINT `fk_depaper_upload_keys_task_id` FOREIGN KEY IF NOT EXISTS (`task_id`) REFERENCES `depaper_tasks`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_upload_keys` ADD CONSTRAINT `fk_depaper_upload_keys_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
