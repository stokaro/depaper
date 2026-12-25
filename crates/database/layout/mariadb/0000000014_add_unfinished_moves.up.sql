CREATE TABLE IF NOT EXISTS `depaper_unfinished_moves` (
  `document_id` BIGINT PRIMARY KEY,
  `mark` BIGINT,
  `waits` BOOLEAN NOT NULL DEFAULT 0,
  `note` LONGTEXT,
  `old_names` LONGTEXT
) CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
ALTER TABLE `depaper_documents` ADD COLUMN IF NOT EXISTS `moved_at` BIGINT;
ALTER TABLE `depaper_documents` ADD COLUMN IF NOT EXISTS `modified_before_move` BIGINT;
