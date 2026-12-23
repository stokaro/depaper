ALTER TABLE "depaper_upload_keys" DROP CONSTRAINT "fk_depaper_upload_keys_task_id";
ALTER TABLE "depaper_upload_keys" DROP CONSTRAINT "fk_depaper_upload_keys_user_id";
DROP INDEX "depaper_upload_keys_task";
DROP TABLE "depaper_upload_keys";
