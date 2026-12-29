CREATE TABLE "depaper_scan_sides" (
  "arrival" BIGINT PRIMARY KEY,
  "arrived_at" BIGINT NOT NULL,
  "task_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_scan_sides_task_id" REFERENCES "depaper_tasks" ("id") ON DELETE CASCADE,
  "folder_key" TEXT NOT NULL,
  "marker" TEXT NOT NULL,
  "tiff" INTEGER NOT NULL,
  "waits_until" BIGINT
);
CREATE INDEX "depaper_scan_sides_folder" ON "depaper_scan_sides" ("folder_key", "waits_until");
CREATE UNIQUE INDEX "depaper_scan_sides_task" ON "depaper_scan_sides" ("task_id");
