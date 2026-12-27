CREATE TABLE "depaper_workflow_events" (
  "document_id" BIGINT PRIMARY KEY CONSTRAINT "fk_depaper_workflow_events_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "stamp" BIGINT NOT NULL
);
CREATE INDEX "depaper_workflow_events_stamp" ON "depaper_workflow_events" ("stamp");
