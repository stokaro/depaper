CREATE TABLE "depaper_scan_sources" (
  "task_id" BIGINT PRIMARY KEY CONSTRAINT "fk_depaper_scan_sources_task_id" REFERENCES "depaper_tasks" ("id"),
  "sender_id" BIGINT CONSTRAINT "fk_depaper_scan_sources_sender_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL,
  "storage_id" TEXT NOT NULL,
  "checksum" TEXT NOT NULL,
  "parts" INTEGER NOT NULL
);
CREATE TABLE "depaper_scan_parts" (
  "task_id" BIGINT PRIMARY KEY CONSTRAINT "fk_depaper_scan_parts_task_id" REFERENCES "depaper_tasks" ("id") ON DELETE CASCADE,
  "source_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_scan_parts_source_id" REFERENCES "depaper_scan_sources" ("task_id") ON DELETE CASCADE
);
CREATE INDEX "depaper_scan_parts_source" ON "depaper_scan_parts" ("source_id");
CREATE UNIQUE INDEX "depaper_scan_sources_storage" ON "depaper_scan_sources" ("storage_id");
