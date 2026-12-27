ALTER TABLE "depaper_mails_in_work" ADD COLUMN "choice" VARCHAR(64);
ALTER TABLE "depaper_mails_in_work" ADD COLUMN "stored_files" TEXT;
ALTER TABLE "depaper_mails_in_work" ADD COLUMN "failing_since" BIGINT;
