CREATE TABLE IF NOT EXISTS `depaper_job_runs` (
  `job` VARCHAR(50) NOT NULL,
  `due_at` BIGINT NOT NULL,
  PRIMARY KEY (`job`, `due_at`)
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
