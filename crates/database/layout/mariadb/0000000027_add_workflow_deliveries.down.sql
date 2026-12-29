ALTER TABLE IF EXISTS `depaper_workflow_deliveries` DROP FOREIGN KEY IF EXISTS `fk_depaper_workflow_deliveries_workflow_id`;
ALTER TABLE IF EXISTS `depaper_workflows` DROP COLUMN IF EXISTS `mail_revision`;
ALTER TABLE IF EXISTS `depaper_workflow_deliveries` DROP FOREIGN KEY IF EXISTS `fk_depaper_workflow_deliveries_document_id`;
DROP TABLE IF EXISTS `depaper_workflow_deliveries`;
