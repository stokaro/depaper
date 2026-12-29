ALTER TABLE "depaper_tasks" ADD COLUMN "parent_task_id" VARCHAR(72);
CREATE INDEX "depaper_tasks_parent" ON "depaper_tasks" ("parent_task_id");
