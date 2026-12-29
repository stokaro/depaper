CREATE TABLE "depaper_scan_sources" (
  "task_id" BIGINT PRIMARY KEY NOT NULL,
  "sender_id" BIGINT,
  "storage_id" VARCHAR(36) NOT NULL,
  "checksum" VARCHAR(64) NOT NULL,
  "parts" INTEGER NOT NULL
);
CREATE TABLE "depaper_scan_parts" (
  "task_id" BIGINT PRIMARY KEY NOT NULL,
  "source_id" BIGINT NOT NULL
);
CREATE INDEX "depaper_scan_parts_source" ON "depaper_scan_parts" ("source_id");
CREATE UNIQUE INDEX "depaper_scan_sources_storage" ON "depaper_scan_sources" ("storage_id");
ALTER TABLE "depaper_scan_parts" ADD CONSTRAINT "fk_depaper_scan_parts_source_id" FOREIGN KEY ("source_id") REFERENCES "depaper_scan_sources"("task_id") ON DELETE CASCADE;
ALTER TABLE "depaper_scan_parts" ADD CONSTRAINT "fk_depaper_scan_parts_task_id" FOREIGN KEY ("task_id") REFERENCES "depaper_tasks"("id") ON DELETE CASCADE;
ALTER TABLE "depaper_scan_sources" ADD CONSTRAINT "fk_depaper_scan_sources_sender_id" FOREIGN KEY ("sender_id") REFERENCES "depaper_users"("id") ON DELETE SET NULL;
ALTER TABLE "depaper_scan_sources" ADD CONSTRAINT "fk_depaper_scan_sources_task_id" FOREIGN KEY ("task_id") REFERENCES "depaper_tasks"("id");
