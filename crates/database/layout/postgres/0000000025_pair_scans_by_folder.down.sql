ALTER TABLE "depaper_scan_sides" DROP CONSTRAINT "fk_depaper_scan_sides_task_id";
DROP INDEX "depaper_scan_sides_folder";
DROP INDEX "depaper_scan_sides_task";
DROP TABLE "depaper_scan_sides";
