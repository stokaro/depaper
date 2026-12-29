CREATE TABLE IF NOT EXISTS `depaper_workflow_deliveries` (
  `id` VARCHAR(120) PRIMARY KEY,
  `workflow_id` BIGINT NOT NULL,
  `document_id` BIGINT,
  `payload` LONGTEXT,
  `recipients` INTEGER NOT NULL,
  `created_at` BIGINT NOT NULL,
  `try_at` BIGINT NOT NULL,
  `attempts` INTEGER NOT NULL,
  `claim` VARCHAR(36),
  `charged_at` BIGINT,
  `warned_at` BIGINT
) ENGINE=InnoDB CHARSET=utf8mb4 COLLATE=utf8mb4_nopad_bin;
ALTER TABLE `depaper_workflows` ADD COLUMN IF NOT EXISTS `mail_revision` VARCHAR(36);
CREATE INDEX IF NOT EXISTS `depaper_workflow_deliveries_age` ON `depaper_workflow_deliveries` (`created_at`);
CREATE INDEX IF NOT EXISTS `depaper_workflow_deliveries_document` ON `depaper_workflow_deliveries` (`document_id`);
CREATE INDEX IF NOT EXISTS `depaper_workflow_deliveries_due` ON `depaper_workflow_deliveries` (`try_at`, `id`);
CREATE INDEX IF NOT EXISTS `depaper_workflow_deliveries_rate` ON `depaper_workflow_deliveries` (`workflow_id`, `charged_at`);
ALTER TABLE `depaper_workflow_deliveries` ADD CONSTRAINT `fk_depaper_workflow_deliveries_document_id` FOREIGN KEY IF NOT EXISTS (`document_id`) REFERENCES `depaper_documents`(`id`) ON DELETE CASCADE;
ALTER TABLE `depaper_workflow_deliveries` ADD CONSTRAINT `fk_depaper_workflow_deliveries_workflow_id` FOREIGN KEY IF NOT EXISTS (`workflow_id`) REFERENCES `depaper_workflows`(`id`) ON DELETE CASCADE;
