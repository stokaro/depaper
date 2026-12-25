CREATE TABLE IF NOT EXISTS `depaper_folder_files` (
  `id` BIGINT PRIMARY KEY AUTO_INCREMENT,
  `path_key` VARCHAR(64) NOT NULL,
  `folder` LONGTEXT NOT NULL,
  `path` LONGTEXT NOT NULL,
  `identity` VARCHAR(255) NOT NULL,
  `checksum` VARCHAR(64),
  `state` VARCHAR(20) NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE UNIQUE INDEX IF NOT EXISTS `depaper_folder_files_path_key` ON `depaper_folder_files` (`path_key`);
