PRAGMA foreign_keys = off;
CREATE TABLE "new_depaper_tasks" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "task_id" TEXT NOT NULL,
  "kind" TEXT NOT NULL,
  "trigger_source" TEXT NOT NULL,
  "status" TEXT NOT NULL,
  "created_at" BIGINT NOT NULL,
  "started_at" BIGINT,
  "finished_at" BIGINT,
  "duration_seconds" REAL,
  "wait_seconds" REAL,
  "input" TEXT NOT NULL,
  "result" TEXT,
  "private_input" TEXT,
  "attempt" INTEGER NOT NULL,
  "claimed_by" TEXT,
  "file_name_fold" TEXT,
  "message_fold" TEXT,
  "document_id" BIGINT,
  "duplicate_of_id" BIGINT,
  "is_acknowledged" INTEGER NOT NULL,
  "owner_id" BIGINT CONSTRAINT "fk_depaper_tasks_owner_id" REFERENCES "depaper_users" ("id") ON DELETE SET NULL ON UPDATE NO ACTION,
  "duplicate_file_id" BIGINT
);
INSERT INTO sqlite_sequence (name, seq) SELECT 'new_depaper_tasks', seq FROM sqlite_sequence WHERE name = 'depaper_tasks';
INSERT INTO "new_depaper_tasks" ("id", "task_id", "kind", "trigger_source", "status", "created_at", "started_at", "finished_at", "duration_seconds", "wait_seconds", "input", "result", "private_input", "attempt", "claimed_by", "file_name_fold", "message_fold", "document_id", "duplicate_of_id", "is_acknowledged", "owner_id", "duplicate_file_id") SELECT "id", "task_id", "kind", "trigger_source", "status", "created_at", "started_at", "finished_at", "duration_seconds", "wait_seconds", "input", "result", "private_input", "attempt", "claimed_by", "file_name_fold", "message_fold", "document_id", "duplicate_of_id", "is_acknowledged", "owner_id", "duplicate_file_id" FROM "depaper_tasks";
DROP TABLE "depaper_tasks";
ALTER TABLE "new_depaper_tasks" RENAME TO "depaper_tasks";
CREATE UNIQUE INDEX "depaper_tasks_task" ON "depaper_tasks" ("task_id");
CREATE INDEX "depaper_tasks_status" ON "depaper_tasks" ("status", "created_at");
CREATE INDEX "depaper_tasks_owner" ON "depaper_tasks" ("owner_id");
CREATE INDEX "depaper_tasks_kind" ON "depaper_tasks" ("kind", "created_at");
CREATE INDEX "depaper_tasks_document" ON "depaper_tasks" ("document_id");
CREATE INDEX "depaper_tasks_created" ON "depaper_tasks" ("created_at", "id");
PRAGMA foreign_keys = on;
