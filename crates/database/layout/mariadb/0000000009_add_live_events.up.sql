CREATE TABLE IF NOT EXISTS `depaper_live_events` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `created_at` BIGINT NOT NULL,
  `event` LONGTEXT NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE INDEX IF NOT EXISTS `depaper_live_events_created` ON `depaper_live_events` (`created_at`);
