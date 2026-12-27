CREATE TABLE "depaper_mails_in_work" (
  "id" BIGSERIAL PRIMARY KEY NOT NULL,
  "rule_id" BIGINT NOT NULL,
  "folder" VARCHAR(256) NOT NULL,
  "uid" BIGINT NOT NULL,
  "uid_validity" BIGINT NOT NULL,
  "letter_key" VARCHAR(64) NOT NULL,
  "subject" VARCHAR(256) NOT NULL,
  "received_at" BIGINT NOT NULL,
  "size" BIGINT NOT NULL,
  "imports_left" TEXT NOT NULL,
  "lost_files" TEXT,
  "error" TEXT,
  "due_since" BIGINT,
  "created_at" BIGINT NOT NULL
);
ALTER TABLE "depaper_document_files" ADD COLUMN "mail_layout" INTEGER;
CREATE INDEX "depaper_mails_in_work_due" ON "depaper_mails_in_work" ("due_since");
CREATE UNIQUE INDEX "depaper_mails_in_work_mail" ON "depaper_mails_in_work" ("rule_id", "folder", "uid", "uid_validity");
ALTER TABLE "depaper_mails_in_work" ADD CONSTRAINT "fk_depaper_mails_in_work_rule_id" FOREIGN KEY ("rule_id") REFERENCES "depaper_mail_rules"("id") ON DELETE CASCADE;
