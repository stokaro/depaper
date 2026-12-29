PRAGMA foreign_keys = off;
CREATE TABLE "new_depaper_workflows" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "position" INTEGER NOT NULL,
  "is_enabled" INTEGER NOT NULL,
  "schedule_needs_review" INTEGER NOT NULL DEFAULT 0
);
INSERT INTO sqlite_sequence (name, seq) SELECT 'new_depaper_workflows', seq FROM sqlite_sequence WHERE name = 'depaper_workflows';
INSERT INTO "new_depaper_workflows" ("id", "name", "position", "is_enabled", "schedule_needs_review") SELECT "id", "name", "position", "is_enabled", IFNULL("schedule_needs_review", 0) AS "schedule_needs_review" FROM "depaper_workflows";
DROP TABLE "depaper_workflows";
ALTER TABLE "new_depaper_workflows" RENAME TO "depaper_workflows";
CREATE INDEX "depaper_workflows_position" ON "depaper_workflows" ("position", "id");
CREATE UNIQUE INDEX "depaper_workflows_name" ON "depaper_workflows" ("name");
DROP INDEX "depaper_workflow_deliveries_age";
DROP INDEX "depaper_workflow_deliveries_document";
DROP INDEX "depaper_workflow_deliveries_due";
DROP INDEX "depaper_workflow_deliveries_rate";
DROP TABLE "depaper_workflow_deliveries";
PRAGMA foreign_keys = on;
