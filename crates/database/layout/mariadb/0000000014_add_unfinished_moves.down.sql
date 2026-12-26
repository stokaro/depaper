ALTER TABLE IF EXISTS `depaper_documents` DROP COLUMN IF EXISTS `moved_at`;
ALTER TABLE IF EXISTS `depaper_documents` DROP COLUMN IF EXISTS `modified_before_move`;
DROP TABLE IF EXISTS `depaper_unfinished_moves`;
