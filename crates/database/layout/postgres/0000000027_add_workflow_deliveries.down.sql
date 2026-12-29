ALTER TABLE "depaper_workflow_deliveries" DROP CONSTRAINT "fk_depaper_workflow_deliveries_document_id";
ALTER TABLE "depaper_workflow_deliveries" DROP CONSTRAINT "fk_depaper_workflow_deliveries_workflow_id";
DROP INDEX "depaper_workflow_deliveries_age";
DROP INDEX "depaper_workflow_deliveries_document";
DROP INDEX "depaper_workflow_deliveries_due";
DROP INDEX "depaper_workflow_deliveries_rate";
ALTER TABLE "depaper_workflows" DROP COLUMN "mail_revision";
DROP TABLE "depaper_workflow_deliveries";
