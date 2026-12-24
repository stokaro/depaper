ALTER TABLE "depaper_file_identities" DROP CONSTRAINT "fk_depaper_file_identities_file_id";
DROP INDEX "depaper_document_files_lost_files";
ALTER TABLE "depaper_document_files" DROP COLUMN "has_own_thumbnail";
ALTER TABLE "depaper_document_files" DROP COLUMN "has_followed_path";
ALTER TABLE "depaper_document_files" DROP COLUMN "lost_files";
ALTER TABLE "depaper_document_files" DROP COLUMN "loss_is_known";
ALTER TABLE "depaper_installation" DROP COLUMN "ignored_old_added_at";
ALTER TABLE "depaper_installation" DROP COLUMN "old_installation_seen";
DROP TABLE "depaper_file_identities";
