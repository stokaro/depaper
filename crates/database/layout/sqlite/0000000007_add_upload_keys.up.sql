CREATE TABLE "depaper_upload_keys" (
  "user_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_upload_keys_user_id" REFERENCES "depaper_users" ("id") ON DELETE CASCADE,
  "idempotency_key" TEXT NOT NULL,
  "checksum" TEXT NOT NULL,
  "task_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_upload_keys_task_id" REFERENCES "depaper_tasks" ("id") ON DELETE CASCADE,
  PRIMARY KEY ("user_id", "idempotency_key")
);
CREATE INDEX "depaper_upload_keys_task" ON "depaper_upload_keys" ("task_id");
