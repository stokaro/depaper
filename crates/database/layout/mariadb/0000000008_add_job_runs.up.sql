CREATE TABLE IF NOT EXISTS `depaper_job_runs` (
  `job` VARCHAR(50) PRIMARY KEY,
  `due_at` BIGINT NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
