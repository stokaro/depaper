ALTER TABLE "depaper_workflow_events" DROP CONSTRAINT "fk_depaper_workflow_events_document_id";
DROP INDEX "depaper_workflow_events_stamp";
DROP TABLE "depaper_workflow_events";
