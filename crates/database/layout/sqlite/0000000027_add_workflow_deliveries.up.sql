CREATE TABLE "depaper_workflow_deliveries" (
  "id" TEXT NOT NULL PRIMARY KEY,
  "workflow_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_workflow_deliveries_workflow_id" REFERENCES "depaper_workflows" ("id") ON DELETE CASCADE,
  "document_id" BIGINT CONSTRAINT "fk_depaper_workflow_deliveries_document_id" REFERENCES "depaper_documents" ("id") ON DELETE CASCADE,
  "payload" TEXT,
  "recipients" INTEGER NOT NULL,
  "created_at" BIGINT NOT NULL,
  "try_at" BIGINT NOT NULL,
  "attempts" INTEGER NOT NULL,
  "claim" TEXT,
  "charged_at" BIGINT,
  "warned_at" BIGINT
);
ALTER TABLE "depaper_workflows" ADD COLUMN "mail_revision" TEXT;
CREATE INDEX "depaper_workflow_deliveries_age" ON "depaper_workflow_deliveries" ("created_at");
CREATE INDEX "depaper_workflow_deliveries_document" ON "depaper_workflow_deliveries" ("document_id");
CREATE INDEX "depaper_workflow_deliveries_due" ON "depaper_workflow_deliveries" ("try_at", "id");
CREATE INDEX "depaper_workflow_deliveries_rate" ON "depaper_workflow_deliveries" ("workflow_id", "charged_at");
