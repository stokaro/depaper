CREATE TABLE IF NOT EXISTS `depaper_search_updates` (
  `id` bigint(20) PRIMARY KEY AUTO_INCREMENT,
  `document_id` bigint(20) NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
DROP TABLE IF EXISTS `depaper_search_stamps`;
