ALTER TABLE "depaper_scan_parts" DROP CONSTRAINT "fk_depaper_scan_parts_source_id";
ALTER TABLE "depaper_scan_parts" DROP CONSTRAINT "fk_depaper_scan_parts_task_id";
ALTER TABLE "depaper_scan_sources" DROP CONSTRAINT "fk_depaper_scan_sources_sender_id";
ALTER TABLE "depaper_scan_sources" DROP CONSTRAINT "fk_depaper_scan_sources_task_id";
DROP INDEX "depaper_scan_parts_source";
DROP INDEX "depaper_scan_sources_storage";
DROP TABLE "depaper_scan_parts";
DROP TABLE "depaper_scan_sources";
