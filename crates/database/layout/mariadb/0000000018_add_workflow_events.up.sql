CREATE TABLE IF NOT EXISTS `depaper_workflow_events` (
  `document_id` BIGINT PRIMARY KEY,
  `stamp` BIGINT NOT NULL
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
CREATE INDEX IF NOT EXISTS `depaper_workflow_events_stamp` ON `depaper_workflow_events` (`stamp`);
ALTER TABLE `depaper_workflow_events` ADD CONSTRAINT `fk_depaper_workflow_events_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
