CREATE TABLE IF NOT EXISTS `depaper_scan_sides` (
  `arrival` BIGINT PRIMARY KEY,
  `arrived_at` BIGINT NOT NULL,
  `task_id` BIGINT NOT NULL,
  `folder_key` VARCHAR(64) NOT NULL,
  `marker` TEXT NOT NULL,
  `tiff` BOOLEAN NOT NULL,
  `waits_until` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE INDEX IF NOT EXISTS `depaper_scan_sides_folder` ON `depaper_scan_sides` (`folder_key`, `waits_until`);
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_scan_sides_task` ON `depaper_scan_sides` (`task_id`);
ALTER TABLE `depaper_scan_sides` ADD CONSTRAINT `fk_depaper_scan_sides_task_id` FOREIGN KEY IF NOT EXISTS (`task_id`) REFERENCES `depaper_tasks`(`id`) ON DELETE CASCADE;
