CREATE TABLE "depaper_scan_sides" (
  "arrival" BIGINT PRIMARY KEY NOT NULL,
  "arrived_at" BIGINT NOT NULL,
  "task_id" BIGINT NOT NULL,
  "folder_key" VARCHAR(64) NOT NULL,
  "marker" TEXT NOT NULL,
  "tiff" BOOLEAN NOT NULL,
  "waits_until" BIGINT
);
CREATE INDEX "depaper_scan_sides_folder" ON "depaper_scan_sides" ("folder_key", "waits_until");
CREATE UNIQUE INDEX "depaper_scan_sides_task" ON "depaper_scan_sides" ("task_id");
ALTER TABLE "depaper_scan_sides" ADD CONSTRAINT "fk_depaper_scan_sides_task_id" FOREIGN KEY ("task_id") REFERENCES "depaper_tasks"("id") ON DELETE CASCADE;
