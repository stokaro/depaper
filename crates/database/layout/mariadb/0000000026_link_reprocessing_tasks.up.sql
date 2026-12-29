ALTER TABLE `depaper_tasks` ADD COLUMN IF NOT EXISTS `parent_task_id` VARCHAR(72);
CREATE INDEX IF NOT EXISTS `depaper_tasks_parent` ON `depaper_tasks` (`parent_task_id`);
