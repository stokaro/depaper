CREATE TABLE IF NOT EXISTS `depaper_scan_sources` (
  `task_id` BIGINT PRIMARY KEY,
  `sender_id` BIGINT,
  `storage_id` VARCHAR(36) NOT NULL,
  `checksum` VARCHAR(64) NOT NULL,
  `parts` INTEGER NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE TABLE IF NOT EXISTS `depaper_scan_parts` (
  `task_id` BIGINT PRIMARY KEY,
  `source_id` BIGINT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE INDEX IF NOT EXISTS `depaper_scan_parts_source` ON `depaper_scan_parts` (`source_id`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_scan_sources_storage` ON `depaper_scan_sources` (`storage_id`);
ALTER TABLE `depaper_scan_parts` ADD CONSTRAINT `fk_depaper_scan_parts_source_id` FOREIGN KEY IF NOT EXISTS (`source_id`) REFERENCES `depaper_scan_sources`(`task_id`) ON DELETE CASCADE;
ALTER TABLE `depaper_scan_parts` ADD CONSTRAINT `fk_depaper_scan_parts_task_id` FOREIGN KEY IF NOT EXISTS (`task_id`) REFERENCES `depaper_tasks`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_scan_sources` ADD CONSTRAINT `fk_depaper_scan_sources_sender_id` FOREIGN KEY IF NOT EXISTS (`sender_id`) REFERENCES `depaper_users`(`id`) ON DELETE SET NULL;
ALTER TABLE `depaper_scan_sources` ADD CONSTRAINT `fk_depaper_scan_sources_task_id` FOREIGN KEY IF NOT EXISTS (`task_id`) REFERENCES `depaper_tasks`(`id`);
