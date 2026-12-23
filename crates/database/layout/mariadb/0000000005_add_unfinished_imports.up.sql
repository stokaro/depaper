CREATE TABLE IF NOT EXISTS `depaper_unfinished_imports` (
  `task_id` BIGINT PRIMARY KEY,
  `note` LONGTEXT NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
