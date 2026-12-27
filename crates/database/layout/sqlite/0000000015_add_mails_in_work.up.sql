CREATE TABLE "depaper_mails_in_work" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "rule_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_mails_in_work_rule_id" REFERENCES "depaper_mail_rules" ("id") ON DELETE CASCADE,
  "folder" TEXT NOT NULL,
  "uid" BIGINT NOT NULL,
  "uid_validity" BIGINT NOT NULL,
  "letter_key" TEXT NOT NULL,
  "subject" TEXT NOT NULL,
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
