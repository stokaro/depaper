CREATE TABLE IF NOT EXISTS `depaper_sessions` (
  `key_hash` VARCHAR(64) PRIMARY KEY,
  `user_id` BIGINT NOT NULL,
  `created_at` BIGINT NOT NULL,
  `expires_at` BIGINT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE INDEX IF NOT EXISTS `depaper_sessions_expiry` ON `depaper_sessions` (`expires_at`);
CREATE INDEX IF NOT EXISTS `depaper_sessions_user` ON `depaper_sessions` (`user_id`);
ALTER TABLE `depaper_sessions` ADD CONSTRAINT `fk_depaper_sessions_user_id` FOREIGN KEY IF NOT EXISTS (`user_id`) REFERENCES `depaper_users`(`id`) ON DELETE CASCADE;
