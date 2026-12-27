ALTER TABLE "depaper_mails_in_work" DROP CONSTRAINT "fk_depaper_mails_in_work_rule_id";
DROP INDEX "depaper_mails_in_work_due";
DROP INDEX "depaper_mails_in_work_mail";
ALTER TABLE "depaper_document_files" DROP COLUMN "mail_layout";
DROP TABLE "depaper_mails_in_work";
