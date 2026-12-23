CREATE TABLE IF NOT EXISTS `depaper_search_stamps` (
  `document_id` BIGINT PRIMARY KEY,
  `stamp` BIGINT NOT NULL
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE INDEX IF NOT EXISTS `depaper_search_stamps_stamp` ON `depaper_search_stamps` (`stamp`);
DROP TABLE IF EXISTS `depaper_search_updates`;
