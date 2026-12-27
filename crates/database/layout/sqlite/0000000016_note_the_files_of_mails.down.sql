PRAGMA foreign_keys = off;
CREATE TABLE "new_depaper_mails_in_work" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "rule_id" BIGINT NOT NULL CONSTRAINT "fk_depaper_mails_in_work_rule_id" REFERENCES "depaper_mail_rules" ("id") ON DELETE CASCADE ON UPDATE NO ACTION,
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
INSERT INTO sqlite_sequence (name, seq) SELECT 'new_depaper_mails_in_work', seq FROM sqlite_sequence WHERE name = 'depaper_mails_in_work';
INSERT INTO "new_depaper_mails_in_work" ("id", "rule_id", "folder", "uid", "uid_validity", "letter_key", "subject", "received_at", "size", "imports_left", "lost_files", "error", "due_since", "created_at") SELECT "id", "rule_id", "folder", "uid", "uid_validity", "letter_key", "subject", "received_at", "size", "imports_left", "lost_files", "error", "due_since", "created_at" FROM "depaper_mails_in_work";
DROP TABLE "depaper_mails_in_work";
ALTER TABLE "new_depaper_mails_in_work" RENAME TO "depaper_mails_in_work";
CREATE UNIQUE INDEX "depaper_mails_in_work_mail" ON "depaper_mails_in_work" ("rule_id", "folder", "uid", "uid_validity");
CREATE INDEX "depaper_mails_in_work_due" ON "depaper_mails_in_work" ("due_since");
PRAGMA foreign_keys = on;
