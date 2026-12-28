ALTER TABLE `depaper_workflows` ADD COLUMN IF NOT EXISTS `schedule_needs_review` BOOLEAN NOT NULL DEFAULT 0;
UPDATE depaper_workflows
SET is_enabled = FALSE, schedule_needs_review = TRUE
WHERE id IN (SELECT workflow_id FROM depaper_workflow_triggers WHERE kind = 4)
  AND NOT EXISTS (SELECT 1 FROM depaper_installation WHERE takeover = 'finished')
  AND NOT EXISTS (SELECT 1 FROM depaper_workflow_runs
                  WHERE workflow_id = depaper_workflows.id AND trigger_kind = 4);
