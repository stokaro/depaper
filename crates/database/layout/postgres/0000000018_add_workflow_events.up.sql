CREATE TABLE "depaper_workflow_events" (
  "document_id" BIGINT PRIMARY KEY NOT NULL,
  "stamp" BIGINT NOT NULL
);
CREATE INDEX "depaper_workflow_events_stamp" ON "depaper_workflow_events" ("stamp");
ALTER TABLE "depaper_workflow_events" ADD CONSTRAINT "fk_depaper_workflow_events_document_id" FOREIGN KEY ("document_id") REFERENCES "depaper_documents"("id") ON DELETE CASCADE;
