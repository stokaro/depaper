DROP INDEX IF EXISTS `depaper_tasks_parent` ON `depaper_tasks`;
ALTER TABLE IF EXISTS `depaper_tasks` DROP COLUMN IF EXISTS `parent_task_id`;
