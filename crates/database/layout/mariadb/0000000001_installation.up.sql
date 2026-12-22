CREATE TABLE IF NOT EXISTS `depaper_installation` (
  `id` BIGINT PRIMARY KEY CHECK (id = 1),
  `uuid` VARCHAR(36) NOT NULL,
  `created_at` BIGINT NOT NULL,
  `created_by_version` VARCHAR(32) NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
